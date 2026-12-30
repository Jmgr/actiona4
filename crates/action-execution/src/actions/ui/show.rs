use action_definition::{actions::Show, post_run::PostRun};
use actiona_core::api::ui;

use crate::{
    ExecutionContext, PreparedWait, ResolveParam, ResolveParamError, RunError, RunErrorKind,
    Runnable, Waitable, run_prepared_wait,
};

impl Waitable for Show {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let source = self.value.inner();
        if source.trim().is_empty() {
            return Err(eyre::eyre!("Show requires a value expression").into());
        }
        let snapshot = context
            .script_engine
            .eval_async_with(source, |ctx, value| ui::snapshot(&ctx, value))
            .await
            .map_err(|error| ResolveParamError::new(self.value.name(), &error))?;
        let title = self.title.resolve(context).await?;
        let ui = context.runtime.extensions().ui();

        Ok(PreparedWait::new(move |token| async move {
            let ui = ui?;
            tokio::select! {
                () = token.cancelled() => Err(RunError::new(RunErrorKind::Canceled)),
                result = ui.show(snapshot, title) => result.map_err(RunError::from),
            }
        }))
    }
}

impl Runnable for Show {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

#[cfg(test)]
mod tests {
    use action_definition::{actions::ActionInstance, parameters::source_code::SourceCode};
    use actiona_core::runtime::{
        ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup,
    };
    use tokio_util::sync::CancellationToken;

    use super::*;

    #[tokio::test]
    async fn prepares_once_and_defers_opening_until_started() {
        Runtime::run(
            RuntimePlatformSetup::new(false).unwrap(),
            |runtime, engine| async move {
                let context =
                    ExecutionContext::new(CancellationToken::new(), runtime, engine.clone());
                context.set_variable("calls", 0).await?;
                let action = ActionInstance::Show(
                    Show {
                        value: SourceCode::new("++vars.calls").into(),
                        ..Show::default()
                    }
                    .into(),
                );
                let wait = action.prepare(&context).await?;
                assert_eq!(engine.eval_async::<i32>("vars.calls").await?, 1);
                let error = wait.start(CancellationToken::new()).await.err().unwrap();
                assert!(error.to_string().contains("UI extension is not available"));
                assert_eq!(engine.eval_async::<i32>("vars.calls").await?, 1);
                assert!(Show::default().prepare(&context).await.is_err());
                let invalid = Show {
                    value: SourceCode::new("missingVariable").into(),
                    ..Show::default()
                };
                let error = invalid.prepare(&context).await.err().unwrap();
                assert!(
                    matches!(&error.kind, RunErrorKind::ResolveParam(e) if e.parameter() == "value")
                );
                Ok(())
            },
            RuntimeOptions {
                install_ctrl_c_handler: false,
                show_tray_icon: false,
                discover_extensions: ExtensionDiscovery::None,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
}

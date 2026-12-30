use std::collections::BTreeMap;

use action_definition::{
    actions::ui::message_box::{MessageBox, MessageBoxButtons, MessageBoxFormat, MessageBoxIcon},
    parameters::ParameterKind,
    post_run::PostRun,
    scriptable::Scriptable,
    tree::BranchKind,
};
use actiona_core::api::{
    dialogs::js::{JsMessageBoxFormat, JsMessageBoxIcon},
    ui::{message_body, message_text},
};
use ui_types::{ButtonLabels, MessageBoxOptions, MessageBoxResult};

use crate::{
    ExecutionContext, ResolveParam, ResolveParamError, Runnable,
    error::{RunError, RunErrorKind},
    resolve_param::{ScriptableParamValue, ValidateParamValue, ValidationError},
};

const fn to_ui_buttons(buttons: MessageBoxButtons) -> ui_types::MessageBoxButtons {
    match buttons {
        MessageBoxButtons::Ok => ui_types::MessageBoxButtons::Ok,
        MessageBoxButtons::OkCancel => ui_types::MessageBoxButtons::OkCancel,
        MessageBoxButtons::YesNo => ui_types::MessageBoxButtons::YesNo,
        MessageBoxButtons::YesNoCancel => ui_types::MessageBoxButtons::YesNoCancel,
    }
}

const fn to_core_icon(icon: MessageBoxIcon) -> JsMessageBoxIcon {
    match icon {
        MessageBoxIcon::Info => JsMessageBoxIcon::Info,
        MessageBoxIcon::Warning => JsMessageBoxIcon::Warning,
        MessageBoxIcon::Error => JsMessageBoxIcon::Error,
    }
}

const fn from_core_icon(icon: JsMessageBoxIcon) -> MessageBoxIcon {
    match icon {
        JsMessageBoxIcon::Info => MessageBoxIcon::Info,
        JsMessageBoxIcon::Warning => MessageBoxIcon::Warning,
        JsMessageBoxIcon::Error => MessageBoxIcon::Error,
    }
}

impl ScriptableParamValue for MessageBoxIcon {
    type ScriptValue = JsMessageBoxIcon;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        from_core_icon(value)
    }
}

impl ValidateParamValue for MessageBoxIcon {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl Runnable for MessageBox {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        let title = self.title.resolve(context).await?;
        let format = match *self.format {
            MessageBoxFormat::Automatic => JsMessageBoxFormat::Automatic,
            MessageBoxFormat::PlainText => JsMessageBoxFormat::PlainText,
            MessageBoxFormat::Html => JsMessageBoxFormat::Html,
            MessageBoxFormat::Markdown => JsMessageBoxFormat::Markdown,
        };
        let text = match self.text.value() {
            Scriptable::Static { .. } => {
                let source = self.text.resolve(context).await?;
                context
                    .script_engine
                    .with(move |ctx| message_text(&ctx, source, format, BTreeMap::new()))
                    .await
            }
            Scriptable::Script { source } => {
                context
                    .script_engine
                    .eval_async_with(source, move |_, value| {
                        message_body(&value, format, BTreeMap::new())
                    })
                    .await
            }
        }
        .map_err(|error| ResolveParamError::new(self.text.name(), &error))?;
        let icon = self.icon.resolve(context).await?;
        let labels = ButtonLabels {
            ok: self.ok_label.resolve(context).await?,
            cancel: self.cancel_label.resolve(context).await?,
            yes: self.yes_label.resolve(context).await?,
            no: self.no_label.resolve(context).await?,
        };

        let options = MessageBoxOptions {
            title: title.unwrap_or_default(),
            text,
            icon: to_core_icon(icon.unwrap_or_default()).into(),
            buttons: to_ui_buttons(*self.buttons),
            labels,
        };

        let ui = context.runtime.extensions().ui()?;
        let result = tokio::select! {
            () = context.cancellation_token.cancelled() => {
                return Err(RunError::new(RunErrorKind::Canceled));
            }
            result = ui.message_box(options) => result?,
        };

        Ok(match result {
            MessageBoxResult::Yes => PostRun::Branch(BranchKind::Yes),
            MessageBoxResult::No => PostRun::Branch(BranchKind::No),
            MessageBoxResult::Ok => PostRun::Branch(BranchKind::Ok),
            MessageBoxResult::Cancel => PostRun::Branch(BranchKind::Cancel),
        })
    }
}

#[cfg(test)]
mod tests {
    use actiona_core::runtime::{
        ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup,
    };
    use tokio_util::sync::CancellationToken;

    use super::*;

    #[tokio::test]
    async fn resolves_value_and_script_image_references_before_opening() {
        Runtime::run(
            RuntimePlatformSetup::new(false).unwrap(),
            |runtime, engine| async move {
                let mut context =
                    ExecutionContext::new(CancellationToken::new(), runtime, engine.clone());
                context.set_variable("calls", 0).await?;
                engine
                    .eval_async::<()>("vars.pic = new Image(1,1);")
                    .await?;
                for (format, text) in [
                    (
                        MessageBoxFormat::Html,
                        Scriptable::new_static("<img src='vars.pic'>"),
                    ),
                    (
                        MessageBoxFormat::Markdown,
                        Scriptable::new_script("++vars.calls; '![Preview](pic)'"),
                    ),
                ] {
                    let action = MessageBox {
                        format: format.into(),
                        text: text.into(),
                        ..MessageBox::default()
                    };
                    let error = action.run(&mut context).await.unwrap_err();
                    assert!(
                        error.to_string().contains("UI extension is not available"),
                        "{error}"
                    );
                }
                assert_eq!(engine.eval_async::<i32>("vars.calls").await?, 1);
                let missing = MessageBox {
                    text: Scriptable::new_static("<img src='missing'>").into(),
                    ..MessageBox::default()
                };
                let error = missing.run(&mut context).await.unwrap_err();
                assert!(
                    matches!(&error.kind, RunErrorKind::ResolveParam(e) if e.parameter() == "text")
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

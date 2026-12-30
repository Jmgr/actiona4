use std::{collections::BTreeSet, fmt, future::Future, pin::Pin};

use action_definition::actions::{
    ActionInstance, WithCommon, WithCommonParameters, WithDefinition,
};
use futures_util::{StreamExt, stream::FuturesUnordered};
use rquickjs::{IntoJs, Object};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use crate::{ExecutionContext, RunError, RunErrorKind, context::variables};

type Assignment = Box<dyn FnOnce(&Object<'_>) -> rquickjs::Result<()> + Send>;

/// Keep writes local to the wait until every enclosing group has succeeded.
#[derive(Default)]
pub struct WaitOutput(Vec<Assignment>);

impl fmt::Debug for WaitOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WaitOutput")
            .field("assignments", &self.0.len())
            .finish()
    }
}

impl WaitOutput {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with_variable<V>(mut self, name: String, value: V) -> Self
    where
        V: for<'js> IntoJs<'js> + Send + 'static,
    {
        self.0.push(Box::new(move |vars| vars.set(name, value)));
        self
    }

    pub(crate) async fn commit(self, context: &ExecutionContext) -> Result<(), RunError> {
        if context.cancellation_token.is_cancelled() {
            return Err(RunError::new(RunErrorKind::Canceled));
        }
        if self.0.is_empty() {
            return Ok(());
        }
        context
            .script_engine
            .with(move |ctx| {
                let vars = variables(&ctx.globals())?;
                self.0.into_iter().try_for_each(|assign| assign(&vars))
            })
            .await?;
        Ok(())
    }
}

pub type WaitFuture = Pin<Box<dyn Future<Output = Result<WaitOutput, RunError>> + Send + 'static>>;

/// An action input whose parameters have been resolved and which can be
/// started later with a caller-provided cancellation token.
pub struct PreparedWait {
    pub(crate) destinations: BTreeSet<String>,
    start: Box<dyn FnOnce(CancellationToken) -> WaitFuture + Send>,
}

impl PreparedWait {
    pub fn new<F, Fut>(start: F) -> Self
    where
        F: FnOnce(CancellationToken) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), RunError>> + Send + 'static,
    {
        Self::with_output(BTreeSet::new(), move |token| async move {
            start(token).await?;
            Ok(WaitOutput::new())
        })
    }

    pub(crate) fn with_output<F, Fut>(destinations: BTreeSet<String>, start: F) -> Self
    where
        F: FnOnce(CancellationToken) -> Fut + Send + 'static,
        Fut: Future<Output = Result<WaitOutput, RunError>> + Send + 'static,
    {
        Self {
            destinations,
            start: Box::new(move |token| Box::pin(start(token))),
        }
    }

    pub fn start(self, token: CancellationToken) -> WaitFuture {
        (self.start)(token)
    }
}

/// Prepares an action for use as an `And` or `Or` input.
///
/// Preparation may resolve scripts, but the returned wait does not borrow the
/// execution context and can therefore run concurrently with other waits.
#[allow(async_fn_in_trait)]
pub trait Waitable {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError>;
}

impl<T: Waitable> Waitable for WithCommon<T> {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let prepared = self.action.prepare(context).await?;
        let Some(timeout) = *self.timeout() else {
            return Ok(prepared);
        };
        // Start input deadlines together, after every sibling has been prepared.
        Ok(PreparedWait::with_output(
            prepared.destinations.clone(),
            move |token| async move {
                tokio::select! {
                    biased;
                    () = token.cancelled() => Err(RunError::new(RunErrorKind::Canceled)),
                    result = prepared.start(token.clone()) => result,
                    () = sleep(timeout.into()) => {
                        token.cancel();
                        Err(RunError::new(RunErrorKind::InputTimeout))
                    }
                }
            },
        ))
    }
}

impl Waitable for ActionInstance {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        if !self.definition().is_waitable {
            return Err(RunError::new(RunErrorKind::NonWaitableInput {
                action: self.definition().id,
            }));
        }

        match self {
            Self::And(action) => Box::pin(action.prepare(context)).await,
            Self::Or(action) => Box::pin(action.prepare(context)).await,
            Self::GenerateText(action) => action.prepare(context).await,
            Self::GenerateImage(action) => action.prepare(context).await,
            Self::GenerateJson(action) => action.prepare(context).await,
            Self::GenerateNumber(action) => action.prepare(context).await,
            Self::Show(action) => action.prepare(context).await,
            Self::Wait(action) => action.prepare(context).await,
            Self::WaitUntil(action) => action.prepare(context).await,
            Self::WaitWhile(action) => action.prepare(context).await,
            Self::WaitForClipboardChanged(action) => action.prepare(context).await,
            Self::WaitForMovement(action) => action.prepare(context).await,
            Self::WaitForScroll(action) => action.prepare(context).await,
            Self::WaitForButton(action) => action.prepare(context).await,
            _ => Err(RunError::new(RunErrorKind::NonWaitableInput {
                action: self.definition().id,
            })),
        }
    }
}

pub async fn run_prepared_wait(
    waitable: &impl Waitable,
    context: &ExecutionContext,
) -> Result<(), RunError> {
    waitable
        .prepare(context)
        .await?
        .start(context.cancellation_token.clone())
        .await?
        .commit(context)
        .await
}

pub async fn prepare_inputs(
    inputs: &[ActionInstance],
    context: &ExecutionContext,
    action: &'static str,
) -> Result<Vec<PreparedWait>, RunError> {
    if inputs.is_empty() {
        return Err(RunError::new(RunErrorKind::EmptyWaitInputs { action }));
    }

    let mut prepared = Vec::with_capacity(inputs.len());
    for input in inputs {
        prepared.push(input.prepare(context).await?);
    }
    Ok(prepared)
}

pub async fn join_waits(
    prepared: Vec<PreparedWait>,
    parent_token: &CancellationToken,
) -> Result<WaitOutput, RunError> {
    let conditions_token = parent_token.child_token();
    let mut waits = FuturesUnordered::new();
    for wait in prepared {
        waits.push(wait.start(conditions_token.child_token()));
    }

    let mut output = WaitOutput::new();
    while let Some(result) = waits.next().await {
        output
            .0
            .extend(result.inspect_err(|_| conditions_token.cancel())?.0);
    }
    Ok(output)
}

pub async fn race_waits(
    prepared: Vec<PreparedWait>,
    parent_token: &CancellationToken,
) -> Result<(usize, WaitOutput), RunError> {
    let conditions_token = parent_token.child_token();
    let mut waits = FuturesUnordered::new();
    for (index, wait) in prepared.into_iter().enumerate() {
        let token = conditions_token.child_token();
        waits.push(async move { (index, wait.start(token).await) });
    }

    let mut first_error = None;
    while let Some((index, result)) = waits.next().await {
        match result {
            Ok(output) => {
                conditions_token.cancel();
                return Ok((index, output));
            }
            Err(error) => {
                // An expired alternative cannot mask an actual execution error.
                if first_error
                    .as_ref()
                    .is_none_or(|e: &RunError| matches!(e.kind, RunErrorKind::InputTimeout))
                {
                    first_error = Some(error);
                }
            }
        }
    }

    Err(first_error.expect("non-empty wait set should produce a result"))
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, sync::Arc, time::Duration};

    use actiona_core::runtime::{
        ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup,
    };
    use tokio::{sync::Notify, time::sleep};
    use tokio_util::sync::CancellationToken;

    use super::{PreparedWait, WaitOutput, join_waits, race_waits};
    use crate::{ExecutionContext, RunError, RunErrorKind};

    #[tokio::test]
    async fn mixed_outputs_are_published_only_on_commit() {
        Runtime::run(
            RuntimePlatformSetup::new(false).unwrap(),
            |runtime, engine| async move {
                let token = CancellationToken::new();
                let context = ExecutionContext::new(token.clone(), runtime, engine.clone());
                context.set_variable("ready", false).await?;
                let output = WaitOutput::new()
                    .with_variable("ready".into(), true)
                    .with_variable("items".into(), vec![1, 2, 3]);
                assert!(
                    engine
                        .eval_async::<bool>("!vars.ready && !('items' in vars)")
                        .await?
                );
                output.commit(&context).await?;
                assert!(
                    engine
                        .eval_async::<bool>("vars.ready && vars.items.join(',') === '1,2,3'")
                        .await?
                );

                let cancelled = WaitOutput::new().with_variable("ready".into(), false);
                token.cancel();
                assert!(matches!(
                    cancelled.commit(&context).await.unwrap_err().kind,
                    RunErrorKind::Canceled
                ));
                assert!(engine.eval_async::<bool>("vars.ready").await?);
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

    fn succeeds_after(duration: Duration) -> PreparedWait {
        PreparedWait::new(move |token| async move {
            tokio::select! {
                () = token.cancelled() => Err(RunError::new(RunErrorKind::Canceled)),
                () = sleep(duration) => Ok(()),
            }
        })
    }

    fn fails() -> PreparedWait {
        PreparedWait::new(|_| async { Err(RunError::new(RunErrorKind::Canceled)) })
    }

    #[tokio::test]
    async fn starts_with_the_token_provided_by_the_caller() {
        let started = Arc::new(Notify::new());
        let observed = started.clone();
        let token = CancellationToken::new();
        token.cancel();

        let wait = PreparedWait::new(move |token| async move {
            assert!(token.is_cancelled());
            observed.notify_one();
            Ok(())
        });

        wait.start(token).await.unwrap();
        started.notified().await;
    }

    #[tokio::test]
    async fn join_waits_until_every_input_completes() {
        let token = CancellationToken::new();
        join_waits(
            vec![
                succeeds_after(Duration::from_millis(1)),
                succeeds_after(Duration::from_millis(5)),
            ],
            &token,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn join_waits_propagates_an_input_error() {
        let token = CancellationToken::new();
        let error = join_waits(
            vec![succeeds_after(Duration::from_secs(1)), fails()],
            &token,
        )
        .await
        .unwrap_err();

        assert!(matches!(error.kind, RunErrorKind::Canceled));
    }

    #[tokio::test]
    async fn race_waits_uses_the_first_success() {
        let token = CancellationToken::new();
        let winner = race_waits(
            vec![
                succeeds_after(Duration::from_millis(5)),
                succeeds_after(Duration::from_millis(1)),
            ],
            &token,
        )
        .await
        .unwrap();

        assert_eq!(winner.0, 1);
    }

    #[tokio::test]
    async fn input_timeout_does_not_hide_a_script_error() {
        let expired =
            PreparedWait::new(|_| async { Err(RunError::new(RunErrorKind::InputTimeout)) });
        let error = PreparedWait::new(|_| async {
            sleep(Duration::from_millis(1)).await;
            Err(RunError::new(RunErrorKind::Run(eyre::eyre!("failure"))))
        });
        let result = race_waits(vec![expired, error], &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(result.kind, RunErrorKind::Run(_)));
    }

    #[tokio::test]
    async fn canceling_parent_cancels_nested_waits() {
        let token = CancellationToken::new();
        let nested = PreparedWait::with_output(BTreeSet::new(), |child| async move {
            join_waits(vec![succeeds_after(Duration::from_secs(60))], &child).await
        });
        token.cancel();
        let result = race_waits(vec![nested], &token).await.unwrap_err();
        assert!(matches!(result.kind, RunErrorKind::Canceled));
    }

    #[tokio::test]
    async fn race_waits_ignores_errors_when_another_input_succeeds() {
        let token = CancellationToken::new();
        let winner = race_waits(
            vec![fails(), succeeds_after(Duration::from_millis(1))],
            &token,
        )
        .await
        .unwrap();

        assert_eq!(winner.0, 1);
    }
}

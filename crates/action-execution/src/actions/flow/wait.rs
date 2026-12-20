use action_definition::{actions::Wait, post_run::PostRun};
use tokio::{select, time::sleep};

use crate::{
    ExecutionContext, PreparedWait, ResolveParam, RunError, RunErrorKind, Runnable, Waitable,
    run_prepared_wait,
};

impl Waitable for Wait {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let duration = self.duration.resolve(context).await?.into();

        Ok(PreparedWait::new(move |token| async move {
            select! {
                () = token.cancelled() => Err(RunError::new(RunErrorKind::Canceled)),
                () = sleep(duration) => Ok(()),
            }
        }))
    }
}

impl Runnable for Wait {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

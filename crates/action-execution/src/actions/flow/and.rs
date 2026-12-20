use action_definition::{actions::And, post_run::PostRun};

use crate::{
    ExecutionContext, PreparedWait, RunError, Runnable, Waitable, join_waits, prepare_inputs,
    run_prepared_wait,
};

impl Waitable for And {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let prepared = prepare_inputs(&self.inputs, context, "And").await?;
        Ok(PreparedWait::new(move |token| async move {
            join_waits(prepared, &token).await
        }))
    }
}

impl Runnable for And {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

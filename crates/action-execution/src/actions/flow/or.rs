use action_definition::{actions::Or, post_run::PostRun, tree::BranchKind};

use crate::{
    ExecutionContext, PreparedWait, RunError, Runnable, Waitable, prepare_inputs, race_waits,
};

impl Waitable for Or {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let prepared = prepare_inputs(&self.inputs, context, "Or").await?;
        let destinations = prepared
            .iter()
            .flat_map(|wait| wait.destinations.iter().cloned())
            .collect();
        Ok(PreparedWait::with_output(
            destinations,
            move |token| async move { race_waits(prepared, &token).await.map(|(_, output)| output) },
        ))
    }
}

impl Runnable for Or {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        let prepared = prepare_inputs(&self.inputs, context, "Or").await?;
        let (winner, output) = race_waits(prepared, &context.cancellation_token).await?;
        output.commit(context).await?;
        Ok(PostRun::Branch(BranchKind::Named(winner.to_string())))
    }
}

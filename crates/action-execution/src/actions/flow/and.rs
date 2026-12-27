use std::collections::BTreeSet;

use action_definition::{actions::And, post_run::PostRun};

use crate::{
    ExecutionContext, PreparedWait, RunError, Runnable, Waitable, join_waits, prepare_inputs,
    run_prepared_wait,
};

impl Waitable for And {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let prepared = prepare_inputs(&self.inputs, context, "And").await?;
        // Alternatives within one Or may share a destination. Across And
        // inputs their possible writes must be disjoint before starting any request.
        let mut destinations = BTreeSet::new();
        for name in prepared.iter().flat_map(|wait| &wait.destinations) {
            if !destinations.insert(name.clone()) {
                return Err(RunError::new(crate::RunErrorKind::DuplicateWaitResult(
                    name.clone(),
                )));
            }
        }
        Ok(PreparedWait::with_output(
            destinations,
            move |token| async move { join_waits(prepared, &token).await },
        ))
    }
}

impl Runnable for And {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

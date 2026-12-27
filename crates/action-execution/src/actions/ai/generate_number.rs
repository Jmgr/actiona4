use action_definition::{actions::GenerateNumber, post_run::PostRun};

use super::{Outputs, failure, resolve_request};
use crate::{ExecutionContext, PreparedWait, RunError, Runnable, Waitable, run_prepared_wait};

impl Waitable for GenerateNumber {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let outputs = Outputs::new(&self.result, &self.metadata)?;
        let request = resolve_request(
            context,
            &self.model,
            &self.prompt,
            &self.system_instructions,
            &self.temperature,
            &self.max_output_tokens,
        )
        .await?;
        let target = self.connection.value().clone();
        Ok(PreparedWait::with_output(
            outputs.destinations(),
            move |token| async move {
                let generated = ai::generate_number(&target, request, &token)
                    .await
                    .map_err(failure)?;
                outputs.into_output(generated)
            },
        ))
    }
}

impl Runnable for GenerateNumber {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

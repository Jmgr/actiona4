use action_definition::{actions::GenerateJson, post_run::PostRun};
use actiona_core::api::ai::js::JsJsonValue;

use super::{Outputs, failure, resolve_request};
use crate::{
    ExecutionContext, PreparedWait, ResolveParam as _, RunError, Runnable, Waitable,
    run_prepared_wait,
};

impl Waitable for GenerateJson {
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
        let options = ai::JsonOptions {
            schema: self.schema.resolve(context).await?,
            native_schema: *self.native_schema,
        };
        let target = self.connection.value().clone();
        Ok(PreparedWait::with_output(
            outputs.destinations(),
            move |token| async move {
                let generated = ai::generate_json(&target, request, options, &token)
                    .await
                    .map_err(failure)?;
                outputs.into_output(generated.map(JsJsonValue))
            },
        ))
    }
}

impl Runnable for GenerateJson {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

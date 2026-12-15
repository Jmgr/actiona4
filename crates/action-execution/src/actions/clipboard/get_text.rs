use action_definition::{actions::GetClipboardText, post_run::PostRun};

use super::to_core_mode;
use crate::{ExecutionContext, ResolveParam, RunError, Runnable};

impl Runnable for GetClipboardText {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        let result = self.result.resolve(context).await?;
        let mode = to_core_mode(self.mode.resolve(context).await?);

        let value = context.runtime.clipboard().get_text(Some(mode))?;

        context.set_variable(result.inner(), value).await?;

        Ok(PostRun::default())
    }
}

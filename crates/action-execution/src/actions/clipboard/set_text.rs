use action_definition::{actions::SetClipboardText, post_run::PostRun};

use super::to_core_mode;
use crate::{ExecutionContext, ResolveParam, RunError, Runnable};

impl Runnable for SetClipboardText {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        let text = self.text.resolve(context).await?;
        let mode = to_core_mode(self.mode.resolve(context).await?);

        context.runtime.clipboard().set_text(text, Some(mode))?;

        Ok(PostRun::default())
    }
}

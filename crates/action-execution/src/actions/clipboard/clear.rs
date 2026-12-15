use action_definition::{actions::ClearClipboard, post_run::PostRun};

use super::to_core_mode;
use crate::{ExecutionContext, ResolveParam, RunError, Runnable};

impl Runnable for ClearClipboard {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        let mode = to_core_mode(self.mode.resolve(context).await?);

        context.runtime.clipboard().clear(Some(mode))?;

        Ok(PostRun::default())
    }
}

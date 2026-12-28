use action_definition::{actions::Open, post_run::PostRun};
use actiona_core::api::system::System;
use eyre::WrapErr as _;

use crate::{ExecutionContext, ResolveParam, RunError, Runnable};

impl Runnable for Open {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        let path = self.path.resolve(context).await?;
        if path.is_empty() {
            return Err(eyre::eyre!("a path or URL is required").into());
        }
        let app = self.with_app.resolve(context).await?;
        System::open(
            path.as_ref(),
            app.as_deref().filter(|s| !s.trim().is_empty()),
        )
        .wrap_err_with(|| format!("failed to open `{path}`"))?;
        Ok(PostRun::default())
    }
}

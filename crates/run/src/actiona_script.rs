use std::{path::Path, sync::Arc};

use action_execution::{RunError, RunTree};
use actiona_core::{runtime::Runtime, scripting::Engine};
use color_eyre::{
    Result,
    eyre::{Context, eyre},
};
use file_format::{Script, script::ScriptContent};

use crate::ScriptCancelled;

pub async fn load(path: &Path) -> Result<ScriptContent> {
    Script::load(path, None)
        .await
        .map(Script::into_content)
        .wrap_err_with(|| format!("loading Actiona script {}", path.display()))
}

pub async fn execute(script: &ScriptContent, runtime: Arc<Runtime>, engine: Engine) -> Result<()> {
    let root = runtime.cancellation_token();
    // Scripted Exit cancels the tree. External stops cancel the runtime itself.
    let result = script
        .actions
        .run(root.child_token(), runtime, engine)
        .await;
    if root.is_cancelled() || result.as_ref().is_err_and(RunError::is_cancelled) {
        return Err(ScriptCancelled.into());
    }
    result.map_err(|error| {
        if let Some(id) = error.node_id {
            eyre!("action {id:?}: {error}")
        } else {
            eyre!("{error}")
        }
    })
}

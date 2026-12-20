use std::time::Duration;

use action_definition::parameters::source_code::SourceCode;
use actiona_core::scripting::Engine as ScriptEngine;
use tokio::{select, time::sleep};

use crate::{PreparedWait, ResolveParamError, RunError, RunErrorKind};

pub fn prepare_wait_condition(
    condition: SourceCode,
    condition_parameter: &'static str,
    poll_interval: Duration,
    script_engine: ScriptEngine,
    completion_value: bool,
) -> PreparedWait {
    PreparedWait::new(move |token| async move {
        loop {
            let condition_value = select! {
                biased;
                () = token.cancelled() => return Err(RunError::new(RunErrorKind::Canceled)),
                result = script_engine.eval_async::<bool>(condition.inner()) => {
                    result.map_err(|source| ResolveParamError::new(condition_parameter, &source))?
                }
            };

            if condition_value == completion_value {
                return Ok(());
            }

            select! {
                biased;
                () = token.cancelled() => return Err(RunError::new(RunErrorKind::Canceled)),
                () = sleep(poll_interval) => {}
            }
        }
    })
}

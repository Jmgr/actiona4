use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, ParameterSummary, duration::DurationValue},
    scriptable::Scriptable,
};

/// Waits while a condition remains true.
#[action(
    icon = TimerReset,
    effect = ControlFlow,
    category = Flow,
    timeout = true,
    waitable = true
)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WaitWhile {
    #[parameter]
    pub condition: Scriptable<bool>,

    #[parameter]
    pub poll_interval: Scriptable<DurationValue>,
}

impl Default for WaitWhile {
    fn default() -> Self {
        Self {
            condition: Param::default(),
            poll_interval: Scriptable::new_static(Duration::from_millis(200)).into(),
        }
    }
}

impl ActionSummary for WaitWhile {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.condition.parameter_summary(format)
    }
}

impl ActionBranches for WaitWhile {}

impl ParameterAvailability for WaitWhile {}

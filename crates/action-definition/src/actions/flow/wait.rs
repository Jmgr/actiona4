use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, duration::DurationValue},
    scriptable::Scriptable,
};

/// Waits for a fixed duration.
#[action(
    icon = Timer,
    effect = ControlFlow,
    category = Flow,
    waitable = true
)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Wait {
    #[parameter]
    pub duration: Scriptable<DurationValue>,
}

impl Default for Wait {
    fn default() -> Self {
        Self {
            duration: Scriptable::new_static(Duration::from_millis(500)).into(),
        }
    }
}

impl ActionSummary for Wait {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.duration.parameter_summary(format)
    }
}

impl ActionBranches for Wait {}

impl ParameterAvailability for Wait {}

use macros::action;
use serde::{Deserialize, Serialize};

use crate::{
    actions::{
        ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, scroll::Axis,
    },
    parameters::ParameterSummary,
    scriptable::Scriptable,
};

/// Waits for mouse wheel input.
#[action(
    icon = ChevronsUpDown,
    effect = ReadState,
    category = Mouse,
    timeout = true,
    waitable = true
)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct WaitForScroll {
    #[parameter]
    pub axis: Scriptable<Option<Axis>>,
}

impl ActionSummary for WaitForScroll {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.axis.parameter_summary(format)
    }
}

impl ActionBranches for WaitForScroll {}

impl ParameterAvailability for WaitForScroll {}

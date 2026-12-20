use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, action_list::ActionList},
};

/// Waits until every input action has completed.
#[action(icon = ListChecks, effect = ControlFlow, category = Flow, timeout = true, waitable = true)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct And {
    #[parameter]
    pub inputs: ActionList,
}

impl ActionSummary for And {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.inputs.parameter_summary(format)
    }
}

impl ActionBranches for And {
    fn has_input_timeout(&self) -> bool {
        self.inputs.has_timeout()
    }
}

impl ParameterAvailability for And {}

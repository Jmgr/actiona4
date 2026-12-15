use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::ParameterSummary,
    scriptable::Scriptable,
    tree::BranchKind,
};

/// Repeats its body while a condition remains true.
#[action(
    icon = RefreshCw,
    effect = ControlFlow,
    category = Flow,
    looping = true
)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct While {
    #[parameter]
    pub condition: Scriptable<bool>,
}

impl ActionSummary for While {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.condition.parameter_summary(format)
    }
}

impl ActionBranches for While {
    fn action_branches(&self) -> Vec<BranchKind> {
        vec![BranchKind::Body]
    }
}

impl ParameterAvailability for While {}

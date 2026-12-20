use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, ParameterSummary, array::Array, variable::Variable},
    scriptable::Scriptable,
    tree::BranchKind,
};

/// Repeats its body once for every item in an array.
#[action(
    icon = ListRestart,
    effect = ControlFlow,
    category = Flow,
    looping = true
)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ForEach {
    #[parameter]
    pub array: Scriptable<Array>,

    #[parameter]
    pub item_variable: Variable,
}

impl Default for ForEach {
    fn default() -> Self {
        Self {
            array: Param::default(),
            item_variable: Variable::new("item").into(),
        }
    }
}

impl ActionSummary for ForEach {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.array.parameter_summary(format)
    }
}

impl ActionBranches for ForEach {
    fn action_branches(&self) -> Vec<BranchKind> {
        vec![BranchKind::Body]
    }
}

impl ParameterAvailability for ForEach {}

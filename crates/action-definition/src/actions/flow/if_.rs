use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, source_code::SourceCode},
    tree::BranchKind,
};

/// Chooses a branch based on a value's truthiness.
#[action(icon = Split, effect = ControlFlow, category = Flow)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct If {
    #[parameter]
    pub value: SourceCode,
}

impl ActionSummary for If {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.value.parameter_summary(format)
    }
}

impl ActionBranches for If {
    fn action_branches(&self) -> Vec<BranchKind> {
        vec![BranchKind::True, BranchKind::False]
    }
}

impl ParameterAvailability for If {}

use macros::ActionEnum;
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, ParameterSummary, label::Label, source_code::SourceCode},
    scriptable::Scriptable,
    tree::BranchKind,
};

/// Continues execution at a labeled action.
#[action(icon = ArrowRightToLine, effect = ControlFlow, category = Flow)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Goto {
    #[parameter]
    pub target: Scriptable<Label>,
}

impl ActionSummary for Goto {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.target.parameter_summary(format)
    }
}

impl ActionBranches for Goto {}

impl ParameterAvailability for Goto {}

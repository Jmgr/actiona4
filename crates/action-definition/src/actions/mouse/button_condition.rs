use serde::{Deserialize, Serialize};

use crate::{
    actions::{
        ActionBranches, ActionSummary, MouseButton, ParameterAvailability, SummaryFormatter, action,
    },
    parameters::ParameterSummary,
    scriptable::Scriptable,
    tree::BranchKind,
};

/// Chooses a branch based on whether a mouse button is pressed.
#[action(icon = ToggleLeft, effect = ControlFlow, category = Flow)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ButtonCondition {
    #[parameter(translation = "action-click-button")]
    pub button: Scriptable<MouseButton>,
}

impl ActionSummary for ButtonCondition {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.button.parameter_summary(format)
    }
}

impl ActionBranches for ButtonCondition {
    fn action_branches(&self) -> Vec<BranchKind> {
        vec![BranchKind::Pressed, BranchKind::Released]
    }
}

impl ParameterAvailability for ButtonCondition {}

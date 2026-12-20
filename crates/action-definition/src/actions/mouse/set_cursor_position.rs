use macros::action;
use serde::{Deserialize, Serialize};
use types::Point;

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter},
    scriptable::Scriptable,
};

/// Sets the cursor position immediately.
#[action(icon = Crosshair, effect = ChangeState, category = Mouse)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct SetCursorPosition {
    #[parameter]
    pub position: Scriptable<Point>,

    #[parameter(section = Advanced, translation = "action-click-relative-position")]
    pub relative_position: Scriptable<bool>,
}

impl ActionSummary for SetCursorPosition {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summarize_position(format, &self.position, Some(&self.relative_position))
    }
}

impl ActionBranches for SetCursorPosition {}

impl ParameterAvailability for SetCursorPosition {}

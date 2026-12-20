use macros::ActionEnum;
use serde::{Deserialize, Serialize};
use types::Point;

use crate::{
    actions::{
        ActionBranches, ActionSummary, MouseButton, ParameterAvailability, SummaryFormatter, action,
    },
    parameters::{ParameterSummary, duration::DurationValue},
    scriptable::Scriptable,
};

/// Moves to an optional position and presses a mouse button.
#[action(icon = ArrowDownToLine, effect = ChangeState, category = Mouse)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Press {
    #[parameter]
    pub position: Scriptable<Option<Point>>,

    #[parameter]
    pub button: Scriptable<MouseButton>,

    #[parameter(section = Advanced, translation = "action-click-relative-position")]
    pub relative_position: Scriptable<bool>,
}

impl ActionSummary for Press {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.button.parameter_summary(format),
            super::summarize_position(format, &self.position, Some(&self.relative_position)),
        ])
    }
}

impl ActionBranches for Press {}

impl ParameterAvailability for Press {}

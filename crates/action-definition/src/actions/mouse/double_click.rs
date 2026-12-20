use defaults::mouse as mouse_defaults;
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

/// Double-clicks a mouse button at an optional position.
#[action(icon = SquareMousePointer, effect = ChangeState, category = Mouse, timeout = true)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct DoubleClick {
    #[parameter(translation = "action-click-position")]
    pub position: Scriptable<Option<Point>>,

    #[parameter(translation = "action-click-button")]
    pub button: Scriptable<MouseButton>,

    #[parameter(section = Advanced, translation = "action-click-relative-position")]
    pub relative_position: Scriptable<bool>,

    #[parameter(section = Advanced, default_value = DurationValue::new(mouse_defaults::DOUBLE_CLICK_DELAY))]
    pub delay: Scriptable<Option<DurationValue>>,
}

impl ActionSummary for DoubleClick {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.button.parameter_summary(format),
            super::summarize_position(format, &self.position, Some(&self.relative_position)),
        ])
    }
}

impl ActionBranches for DoubleClick {}

impl ParameterAvailability for DoubleClick {}

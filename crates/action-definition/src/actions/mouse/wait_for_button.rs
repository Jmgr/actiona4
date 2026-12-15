use macros::{ActionEnum, action};
use serde::{Deserialize, Serialize};

use crate::{
    actions::{
        ActionBranches, ActionSummary, MouseButton, ParameterAvailability, SummaryFormatter,
    },
    parameters::ParameterSummary,
    scriptable::Scriptable,
};

#[derive(ActionEnum, Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ButtonDirection {
    #[default]
    Press,
    Release,
}

/// Waits for a mouse button press or release.
#[action(
    icon = MousePointerClick,
    effect = ReadState,
    category = Mouse,
    timeout = true,
    waitable = true
)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct WaitForButton {
    #[parameter]
    pub button: Scriptable<Option<MouseButton>>,

    #[parameter]
    pub direction: Scriptable<Option<ButtonDirection>>,
}

impl ActionSummary for WaitForButton {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.button.parameter_summary(format),
            self.direction.parameter_summary(format),
        ])
    }
}

impl ActionBranches for WaitForButton {}

impl ParameterAvailability for WaitForButton {}

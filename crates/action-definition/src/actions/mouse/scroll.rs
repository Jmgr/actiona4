use macros::ActionEnum;
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::ParameterSummary,
    scriptable::Scriptable,
};

#[derive(ActionEnum, Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Axis {
    Horizontal,
    #[default]
    Vertical,
}

/// Scrolls the mouse wheel along an axis.
#[action(icon = ArrowUpDown, effect = ChangeState, category = Mouse)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Scroll {
    #[parameter]
    pub amount: Scriptable<i64>,

    #[parameter]
    pub axis: Scriptable<Axis>,
}

impl ActionSummary for Scroll {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.amount.parameter_summary(format),
            self.axis.parameter_summary(format),
        ])
    }
}

impl ActionBranches for Scroll {}

impl ParameterAvailability for Scroll {}

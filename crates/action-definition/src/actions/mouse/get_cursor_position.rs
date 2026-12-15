use macros::action;
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter},
    parameters::{ParameterSummary, variable::Variable},
};

/// Stores the current cursor position in a script variable.
#[action(icon = LocateFixed, effect = ReadState, category = Mouse)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct GetCursorPosition {
    #[parameter]
    pub result: Variable,
}

impl ActionSummary for GetCursorPosition {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.label("summary-destination", self.result.parameter_summary(format))
    }
}

impl ActionBranches for GetCursorPosition {}

impl ParameterAvailability for GetCursorPosition {}

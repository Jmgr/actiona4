use serde::{Deserialize, Serialize};

use super::ClipboardMode;
use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, variable::Variable},
    scriptable::Scriptable,
};

/// Stores clipboard text in a script variable.
#[action(icon = ClipboardType, effect = ReadState, category = Clipboard)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct GetClipboardText {
    #[parameter]
    pub result: Variable,

    #[parameter(only = Linux)]
    pub mode: Scriptable<ClipboardMode>,
}

impl ActionSummary for GetClipboardText {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            format.label("summary-destination", self.result.parameter_summary(format)),
            super::summarize_mode(format, &self.mode),
        ])
    }
}

impl ActionBranches for GetClipboardText {}

impl ParameterAvailability for GetClipboardText {}

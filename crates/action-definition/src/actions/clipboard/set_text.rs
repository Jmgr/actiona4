use serde::{Deserialize, Serialize};

use super::ClipboardMode;
use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::ParameterSummary,
    scriptable::Scriptable,
};

/// Replaces the clipboard contents with text.
#[action(icon = ClipboardPenLine, effect = ChangeState, category = Clipboard)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct SetClipboardText {
    #[parameter]
    pub text: Scriptable<String>,

    #[parameter(only = Linux)]
    pub mode: Scriptable<ClipboardMode>,
}

impl ActionSummary for SetClipboardText {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.text.parameter_summary(format),
            super::summarize_mode(format, &self.mode),
        ])
    }
}

impl ActionBranches for SetClipboardText {}

impl ParameterAvailability for SetClipboardText {}

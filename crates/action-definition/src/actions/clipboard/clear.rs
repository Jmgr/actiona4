use serde::{Deserialize, Serialize};

use super::ClipboardMode;
use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    scriptable::Scriptable,
};

/// Clears the system clipboard or Linux selection clipboard.
#[action(icon = ClipboardX, effect = ChangeState, category = Clipboard)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ClearClipboard {
    #[parameter(only = Linux)]
    pub mode: Scriptable<ClipboardMode>,
}

impl ActionSummary for ClearClipboard {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summarize_mode(format, &self.mode)
    }
}

impl ActionBranches for ClearClipboard {}

impl ParameterAvailability for ClearClipboard {}

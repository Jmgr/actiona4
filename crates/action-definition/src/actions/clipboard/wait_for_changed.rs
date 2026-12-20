use std::time::Duration;

use macros::action;
use serde::{Deserialize, Serialize};

use super::ClipboardMode;
use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter},
    parameters::{Param, duration::DurationValue},
    scriptable::Scriptable,
};

/// Waits until the clipboard contents change.
#[action(
    icon = ClipboardClock,
    effect = ReadState,
    category = Clipboard,
    timeout = true,
    waitable = true
)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WaitForClipboardChanged {
    #[parameter(section = Advanced)]
    pub check_interval: Scriptable<DurationValue>,

    #[parameter(only = Linux)]
    pub mode: Scriptable<ClipboardMode>,
}

impl Default for WaitForClipboardChanged {
    fn default() -> Self {
        Self {
            check_interval: Scriptable::Static {
                value: Duration::from_millis(200).into(),
            }
            .into(),
            mode: Param::default(),
        }
    }
}

impl ActionSummary for WaitForClipboardChanged {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summarize_mode(format, &self.mode)
    }
}

impl ActionBranches for WaitForClipboardChanged {}

impl ParameterAvailability for WaitForClipboardChanged {}

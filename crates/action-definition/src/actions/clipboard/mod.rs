use macros::ActionEnum;
use serde::{Deserialize, Serialize};

use crate::{actions::SummaryFormatter, parameters::ParameterSummary, scriptable::Scriptable};

pub mod clear;
pub mod get_text;
pub mod set_text;
pub mod wait_for_changed;

pub use clear::ClearClipboard;
pub use get_text::GetClipboardText;
pub use set_text::SetClipboardText;
pub use wait_for_changed::WaitForClipboardChanged;

#[derive(ActionEnum, Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClipboardMode {
    #[default]
    Clipboard,
    #[action_enum(only = Linux)]
    Selection,
}

fn summarize_mode(
    format: &SummaryFormatter<'_>,
    mode: &Scriptable<ClipboardMode>,
) -> Option<String> {
    match mode {
        Scriptable::Static {
            value: ClipboardMode::Clipboard,
        } => None,
        Scriptable::Static { .. } => mode.parameter_summary(format),
        Scriptable::Script { .. } => {
            format.label("summary-clipboard", mode.parameter_summary(format))
        }
    }
}

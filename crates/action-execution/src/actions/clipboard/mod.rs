mod clear;
mod get_text;
mod set_text;
mod wait_for_changed;

use action_definition::{actions::clipboard::ClipboardMode, parameters::ParameterKind};
use actiona_core::api::clipboard::ClipboardMode as CoreClipboardMode;

use crate::resolve_param::{ScriptableParamValue, ValidateParamValue, ValidationError};

const fn to_core_mode(mode: ClipboardMode) -> CoreClipboardMode {
    match mode {
        ClipboardMode::Clipboard => CoreClipboardMode::Clipboard,
        ClipboardMode::Selection => CoreClipboardMode::Selection,
    }
}

impl ScriptableParamValue for ClipboardMode {
    type ScriptValue = CoreClipboardMode;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        match value {
            CoreClipboardMode::Clipboard => Self::Clipboard,
            CoreClipboardMode::Selection => Self::Selection,
        }
    }
}

impl ValidateParamValue for ClipboardMode {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

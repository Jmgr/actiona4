use action_definition::parameters::ParameterKind;
use serde_json::Value;

use super::{
    codec::Invalid,
    editor::{LineEditor, LineInput},
};

pub(super) struct VariableEditor {
    pub input: LineInput,
}

impl LineEditor for VariableEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    const HINT: Option<&'static str> = Some("editor-param-variable-hint");

    fn parse(_: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        Ok(input.trim().into())
    }
}

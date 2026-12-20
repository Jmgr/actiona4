use action_definition::parameters::ParameterKind;
use serde_json::Value;

use super::{
    codec::Invalid,
    editor::{LineEditor, LineInput},
};

pub(super) struct IntegerEditor {
    pub input: LineInput,
}

impl LineEditor for IntegerEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    fn parse(kind: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        let value = input
            .trim()
            .parse::<i64>()
            .map_err(|_| Invalid::Format("editor-param-integer"))?;
        kind.validate_integer(value)?;
        Ok(value.into())
    }
}

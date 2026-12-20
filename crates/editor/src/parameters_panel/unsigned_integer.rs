use action_definition::parameters::ParameterKind;
use serde_json::Value;

use super::{
    codec::Invalid,
    editor::{LineEditor, LineInput},
};

pub(super) struct UnsignedIntegerEditor {
    pub input: LineInput,
}

impl LineEditor for UnsignedIntegerEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    fn parse(kind: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        let value = input
            .trim()
            .parse::<u32>()
            .map_err(|_| Invalid::Format("editor-param-unsigned-integer"))?;
        kind.validate_unsigned_integer(value)?;
        Ok(value.into())
    }
}

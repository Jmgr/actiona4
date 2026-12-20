use action_definition::parameters::ParameterKind;
use serde_json::Value;

use super::{
    codec::Invalid,
    editor::{LineEditor, LineInput},
};

pub(super) struct DecimalEditor {
    pub input: LineInput,
}

impl LineEditor for DecimalEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    fn display(value: &Value) -> String {
        value
            .as_f64()
            .map_or_else(|| value.to_string(), |n| n.to_string())
    }

    fn parse(kind: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        let value = input
            .trim()
            .parse::<f64>()
            .map_err(|_| Invalid::Format("editor-param-decimal"))?;
        kind.validate_decimal(value)?;
        Ok(value.into())
    }
}

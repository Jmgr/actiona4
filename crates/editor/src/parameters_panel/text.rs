use action_definition::parameters::ParameterKind;
use gpui_kit::{
    Context,
    component::input::{Input, InputGroup},
};
use serde_json::Value;

use super::{
    Field,
    codec::Invalid,
    editor::{LineEditor, LineInput},
};

pub(super) struct TextEditor {
    pub input: LineInput,
}

impl LineEditor for TextEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    fn parse(kind: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        kind.validate_text(input)?;
        Ok(input.into())
    }

    const MULTILINE: bool = true;
    const HINT: Option<&'static str> = Some("editor-param-text-hint");

    fn render_input(
        &self,
        group: InputGroup,
        input: Input,
        field: &Field,
        cx: &Context<Field>,
    ) -> InputGroup {
        let multiline = field
            .literal
            .as_ref()
            .and_then(Value::as_str)
            .is_some_and(|s| s.contains(['\n', '\r', '\t']));
        group.input(input.readonly(multiline).on_paste(Field::paste_handler(cx)))
    }
}

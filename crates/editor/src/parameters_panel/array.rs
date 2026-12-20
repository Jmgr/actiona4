use action_definition::parameters::array::Array;
use gpui_kit::{Context, Window, component::input};

use super::{
    Field,
    editor::ParameterEditor,
    list::{ListEditor, ListKind},
};

pub(super) struct ArrayEditor;

impl ParameterEditor for ArrayEditor {
    fn control(
        &self,
        group: input::InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> input::InputGroup {
        let preview = field.literal.as_ref().map(|value| {
            let items = value.as_array().expect("stored array");
            let shown = Array(
                items
                    .iter()
                    .take(4)
                    .map(|item| serde_json::from_value(item.clone()).expect("stored array item"))
                    .collect(),
            );
            let mut preview = shown.expression();
            if items.len() > shown.0.len() {
                preview.pop();
                preview.push_str(", …]");
            }
            preview.replace(['\n', '\r'], " ")
        });
        ListEditor::control(ListKind::Array, preview, group, cx)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum ItemType {
    Text,
    Number,
    Boolean,
    Null,
    Expression,
}

impl ItemType {
    pub const ALL: [Self; 5] = [
        Self::Text,
        Self::Number,
        Self::Boolean,
        Self::Null,
        Self::Expression,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Text => "editor-array-text",
            Self::Number => "editor-array-number",
            Self::Boolean => "editor-array-boolean",
            Self::Null => "editor-array-null",
            Self::Expression => "editor-array-expression",
        }
    }
}

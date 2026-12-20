use action_definition::parameters::branches::Branches;
use gpui_kit::{Context, Window, component::input};
use serde_json::{Value, json};

use super::{
    Field,
    editor::ParameterEditor,
    list::{ListEditor, ListError, ListKind},
};

pub(super) struct BranchesEditor;

impl BranchesEditor {
    pub fn names<'a>(names: impl Iterator<Item = &'a str>) -> Result<Value, ListError> {
        let names = names.map(|s| s.trim().to_owned()).collect::<Vec<_>>();
        Branches::validate(names.iter().map(String::as_str)).map_err(ListError::Name)?;
        Ok(json!(names))
    }
}

impl ParameterEditor for BranchesEditor {
    fn control(
        &self,
        group: input::InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> input::InputGroup {
        let preview = field
            .literal
            .as_ref()
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            });
        ListEditor::control(ListKind::Branches, preview, group, cx)
    }
}

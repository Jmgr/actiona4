use action_definition::parameters::labelled_branches::{
    CaseError, LabelledBranch, LabelledBranches,
};
use gpui_kit::{Context, Window, component::input};
use serde_json::{Value, json};

use super::{
    Field,
    editor::ParameterEditor,
    list::{ListEditor, ListError, ListKind},
};

pub(super) struct LabelledBranchesEditor;

impl LabelledBranchesEditor {
    pub fn value(cases: &[LabelledBranch]) -> Result<Value, ListError> {
        LabelledBranches::validate(cases).map_err(|error| match error {
            CaseError::Name(error) => ListError::Name(error),
            CaseError::EmptyExpression(index) => ListError::Value(index, "editor-cases-required"),
        })?;
        Ok(json!(cases))
    }
}

impl ParameterEditor for LabelledBranchesEditor {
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
            .map(|cases| {
                cases
                    .iter()
                    .map(|case| {
                        let name = case["name"].as_str().expect("stored case name");
                        let source = case["value"].as_str().expect("stored case expression");
                        format!("{name} ({})", source.trim().replace(['\n', '\r'], " "))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            });
        ListEditor::control(ListKind::Cases, preview, group, cx)
    }
}

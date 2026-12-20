use std::rc::Rc;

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

pub(super) struct LabelEditor {
    pub input: LineInput,
    pub labels: Rc<[String]>,
}

impl LineEditor for LabelEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    const HINT: Option<&'static str> = Some("editor-param-label-hint");

    fn parse(_: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        Ok(input.trim().into())
    }

    fn set_labels(&mut self, labels: Rc<[String]>) {
        self.labels = labels;
    }

    fn render_input(
        &self,
        group: InputGroup,
        input: Input,
        field: &Field,
        cx: &Context<Field>,
    ) -> InputGroup {
        let group = group.input(input);
        if self.labels.is_empty() || field.data.disabled {
            return group;
        }
        let labels = self.labels.clone();
        let picker = Field::suggestions("labels", "editor-param-labels", cx, move |_| {
            labels
                .iter()
                .map(|label| (label.clone().into(), label.clone().into()))
                .collect()
        });
        group.addon(picker)
    }
}

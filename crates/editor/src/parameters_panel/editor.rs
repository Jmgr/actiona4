use std::rc::Rc;

use action_definition::parameters::ParameterKind;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, SharedString, Window,
    base::input::{EditorState, InputEvent, InputState},
    component::input::{Input, InputGroup},
};
use serde_json::Value;

use super::{
    Field, action_list::ActionListEditor, array::ArrayEditor, boolean::BooleanEditor,
    branches::BranchesEditor, codec::Invalid, decimal::DecimalEditor, duration::DurationEditor,
    enumeration::EnumEditor, integer::IntegerEditor, label::LabelEditor,
    labelled_branches::LabelledBranchesEditor, position::PositionEditor,
    source_code::SourceCodeEditor, text::TextEditor, unsigned_integer::UnsignedIntegerEditor,
    variable::VariableEditor,
};
use crate::{script_panel::FieldValue, settings::ai_enabled};

/// The literal control for a field. The field owns script mode and the edit transaction.
pub(super) trait ParameterEditor {
    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup;

    fn reset(
        &mut self,
        _value: Option<&Value>,
        _placeholder: SharedString,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn refresh(
        &mut self,
        _labels: Rc<[String]>,
        _locale_changed: bool,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn focus_handle(&self, _cx: &App) -> Option<FocusHandle> {
        None
    }

    fn draft(&self, literal: &Value, _kind: &ParameterKind, _cx: &App) -> Result<Value, Invalid> {
        Ok(literal.clone())
    }

    fn code_input(&self) -> Option<&Entity<EditorState>> {
        None
    }

    fn multiline_input(&self) -> Option<&LineInput> {
        None
    }

    fn hint(&self) -> Option<&'static str> {
        None
    }

    fn mode_label(&self) -> (&'static str, Option<&'static str>) {
        ("editor-param-value", None)
    }
}

impl dyn ParameterEditor {
    pub fn new(
        data: &FieldValue,
        labels: Rc<[String]>,
        window: &mut Window,
        cx: &mut Context<Field>,
    ) -> Box<Self> {
        let model_connection = data.model_connection.as_ref().filter(|_| ai_enabled(cx));
        let mut input = || {
            let input = cx.new(|cx| InputState::new(window, cx));
            cx.subscribe_in(
                &input,
                window,
                |field, input, event: &InputEvent, window, cx| {
                    if !field.scripting {
                        if matches!(event, InputEvent::Change) {
                            let text = input.read(cx).value();
                            // GPUI can emit Change after PressEnter with the same text.
                            // Preserve validation errors until the draft actually changes.
                            if field.literal.as_ref().and_then(Value::as_str) == Some(text.as_str())
                            {
                                return;
                            }
                            field.literal = Some(text.to_string().into());
                        }
                        field.on_input(event, window, cx);
                    }
                },
            )
            .detach();
            input
        };
        if let Some(target) = model_connection {
            if matches!(data.parameter.id, "size" | "quality") {
                return Box::new(super::image_option::ImageOptionEditor::new(
                    input(),
                    target,
                    data.parameter.id,
                ));
            }
            return Box::new(super::ai_model::ModelEditor::new(
                target.clone(),
                data.generation_kind,
                input(),
                window,
                cx,
            ));
        }
        match &data.parameter.kind {
            ParameterKind::AiConnection(_) => Box::new(
                super::ai_connection::ConnectionEditor::new(data.generation_kind, window, cx),
            ),
            ParameterKind::Boolean(_) => Box::new(BooleanEditor::default()),
            ParameterKind::Enum(settings) => Box::new(EnumEditor::new(settings, window, cx)),
            ParameterKind::Integer(_) => Box::new(IntegerEditor { input: input() }),
            ParameterKind::UnsignedInteger(_) => Box::new(UnsignedIntegerEditor { input: input() }),
            ParameterKind::Decimal(_) => Box::new(DecimalEditor { input: input() }),
            ParameterKind::Duration(_) => Box::new(DurationEditor { input: input() }),
            ParameterKind::Position(_) => Box::new(PositionEditor::new(window, cx)),
            ParameterKind::Text(settings) => match settings.picker {
                Some(picker) => Box::new(super::path::PathEditor {
                    input: input(),
                    picker,
                }),
                None => Box::new(TextEditor { input: input() }),
            },
            ParameterKind::Label(_) => Box::new(LabelEditor {
                input: input(),
                labels,
            }),
            ParameterKind::Variable(_) => Box::new(VariableEditor { input: input() }),
            ParameterKind::SourceCode(_) => Box::new(SourceCodeEditor::new(window, cx)),
            ParameterKind::Array(_) => Box::new(ArrayEditor),
            ParameterKind::Branches(_) => Box::new(BranchesEditor),
            ParameterKind::LabelledBranches(_) => Box::new(LabelledBranchesEditor),
            ParameterKind::ActionList(_) => Box::new(ActionListEditor),
        }
    }
}

pub(super) type LineInput = Entity<InputState>;

/// Single-line controls share GPUI input events, focus, and placeholder handling.
pub(super) trait LineEditor {
    fn input(&self) -> &LineInput;
    fn parse(kind: &ParameterKind, input: &str) -> Result<Value, Invalid>;
    fn display(value: &Value) -> String {
        value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned)
    }

    fn render_input(
        &self,
        group: InputGroup,
        input: Input,
        _field: &Field,
        _cx: &Context<Field>,
    ) -> InputGroup {
        group.input(input)
    }

    fn set_labels(&mut self, _labels: Rc<[String]>) {}
    const HINT: Option<&'static str> = None;
    const MULTILINE: bool = false;
    const MODE_LABEL: (&'static str, Option<&'static str>) = ("editor-param-value", None);
}

impl<T: LineEditor> ParameterEditor for T {
    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let input = Input::new(self.input()).aria_label(field.name(cx));
        self.render_input(group, input, field, cx)
    }

    fn reset(
        &mut self,
        literal: Option<&Value>,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let text = literal
            .filter(|v| !v.is_null())
            .map_or_else(String::new, T::display);
        self.input().update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(
                text.lines().next().unwrap_or_default().to_owned(),
                window,
                cx,
            );
        });
    }

    fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.input().focus_handle(cx))
    }

    fn draft(&self, literal: &Value, kind: &ParameterKind, cx: &App) -> Result<Value, Invalid> {
        if T::MULTILINE
            && let Some(text) = literal.as_str()
        {
            return T::parse(kind, text);
        }
        T::parse(kind, &self.input().read(cx).value())
    }

    fn multiline_input(&self) -> Option<&LineInput> {
        T::MULTILINE.then(|| self.input())
    }

    fn mode_label(&self) -> (&'static str, Option<&'static str>) {
        T::MODE_LABEL
    }

    fn hint(&self) -> Option<&'static str> {
        T::HINT
    }

    fn refresh(&mut self, labels: Rc<[String]>, _: bool, _: &mut Window, _: &mut App) {
        self.set_labels(labels);
    }
}

#[cfg(test)]
mod tests {
    use action_definition::{
        actions::Click,
        parameters::{
            ParameterStorage, duration::DurationValue, label::Label, text::TextParameter,
            variable::Variable,
        },
    };

    use super::*;

    #[test]
    fn scalar_formats_and_constraints_match_storage() {
        let amount = &Click::DEFINITION
            .parameters
            .iter()
            .find(|p| p.id == "amount")
            .unwrap()
            .kind;
        assert!(IntegerEditor::parse(amount, "-1").is_err());
        assert_eq!(IntegerEditor::parse(amount, " 12 ").unwrap(), 12);
        assert!(UnsignedIntegerEditor::parse(&u32::KIND, "-1").is_err());
        assert!(UnsignedIntegerEditor::parse(&u32::KIND, "4294967296").is_err());
        assert_eq!(UnsignedIntegerEditor::parse(&u32::KIND, "42").unwrap(), 42);
        assert_eq!(DecimalEditor::parse(&f64::KIND, "-1.25").unwrap(), -1.25);
        assert!(DecimalEditor::parse(&f64::KIND, "NaN").is_err());
        assert_eq!(DecimalEditor::display(&Value::from(500.0)), "500");
        assert_eq!(DecimalEditor::display(&Value::from(0.25)), "0.25");
        assert_eq!(DurationEditor::display(&Value::from("500ms")), "500 ms");
        let text = ParameterKind::Text(TextParameter {
            max_length: Some(1),
            picker: None,
        });
        assert_eq!(TextEditor::parse(&text, "e\u{301}").unwrap(), "e\u{301}");
        assert!(TextEditor::parse(&text, "ab").is_err());
        assert_eq!(
            DurationEditor::parse(&DurationValue::KIND, "500").unwrap(),
            DurationEditor::parse(&DurationValue::KIND, "500ms").unwrap()
        );
        assert!(DurationEditor::parse(&DurationValue::KIND, "-1s").is_err());
        assert_eq!(
            LabelEditor::parse(&Label::KIND, " target ").unwrap(),
            "target"
        );
        assert_eq!(VariableEditor::parse(&Variable::KIND, " x ").unwrap(), "x");
    }
}

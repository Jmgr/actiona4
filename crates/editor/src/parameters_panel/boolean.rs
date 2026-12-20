use gpui_kit::{
    App, Context, ParentElement as _, SharedString, Styled as _, Window,
    component::{ActiveTheme as _, Disableable as _, checkbox::Checkbox, input::InputGroup},
};
use serde_json::Value;

use super::{Field, editor::ParameterEditor};

#[derive(Default)]
pub(super) struct BooleanEditor {
    checked: Option<bool>,
}

impl ParameterEditor for BooleanEditor {
    fn reset(&mut self, value: Option<&Value>, _: SharedString, _: &mut Window, _: &mut App) {
        self.checked = value.and_then(Value::as_bool);
    }

    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let checkbox = Checkbox::new("boolean")
            .accessibility_label(field.name(cx))
            .checked(self.checked.unwrap_or(false))
            .indeterminate(self.checked.is_none())
            .disabled(field.data.disabled)
            .on_change(cx.listener(|field, checked: &bool, window, cx| {
                field.choose((*checked).into(), window, cx);
            }));
        group.border_0().bg(cx.theme().transparent).addon(
            Field::value_addon()
                .justify_start()
                .cursor_default()
                .pl_2()
                .child(checkbox),
        )
    }
}

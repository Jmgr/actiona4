use action_definition::parameters::ParameterKind;
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, FocusHandle, Focusable as _,
    InteractiveElement as _, MouseButton, ParentElement as _, SharedString, Styled as _, Window,
    base::input::{Backspace, Copy, Cut, Delete, InputEvent, InputState, SelectAll},
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        input::{Input, InputGroup, InputGroupButton},
    },
    div,
    prelude::FluentBuilder as _,
};
use icons::common::IconType;
use serde_json::{Value, json};

use super::{
    Field,
    codec::Invalid,
    editor::{LineInput, ParameterEditor},
};
use crate::{action_icons::to_gpui_icon, editor::picker, translations::Translations};

#[derive(Clone)]
pub(super) struct PositionEditor {
    x: LineInput,
    y: LineInput,
}

impl PositionEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Field>) -> Self {
        let mut coordinate = |axis: &'static str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(axis.to_uppercase())
                    .validate(|s, _| {
                        s.strip_prefix('-')
                            .unwrap_or(s)
                            .bytes()
                            .all(|b| b.is_ascii_digit())
                    })
            })
        };
        let editor = Self {
            x: coordinate("x"),
            y: coordinate("y"),
        };
        for (axis, input, other) in [("x", &editor.x, &editor.y), ("y", &editor.y, &editor.x)] {
            // A normal click or a caret move ends the cross-coordinate selection.
            let sibling = other.downgrade();
            cx.observe_in(input, window, move |_, input, window, cx| {
                let state = input.read(cx);
                if state.focus_handle(cx).is_focused(window)
                    && !Self::fully_selected(state)
                    && let Some(other) = sibling.upgrade()
                    && other.read(cx).has_selection_focus(window, cx)
                {
                    Self::unlink(&other, window, cx);
                }
            })
            .detach();
            let sibling = other.downgrade();
            cx.subscribe_in(
                input,
                window,
                move |field, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Blur)
                        && let Some(other) = sibling.upgrade()
                    {
                        Self::unlink(&other, window, cx);
                    }
                    if field.scripting {
                        return;
                    }
                    if matches!(event, InputEvent::Change) {
                        let text = input.read(cx).value();
                        let point = field.literal.get_or_insert(Value::Null);
                        point[axis] = if text.is_empty() {
                            Value::Null
                        } else {
                            text.to_string().into()
                        };
                        if point["x"].is_null() && point["y"].is_null() {
                            *point = Value::Null;
                        }
                    }
                    field.on_input(event, window, cx);
                },
            )
            .detach();
        }
        editor
    }

    fn pick(
        field: &mut Field,
        event: &gpui_kit::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Field>,
    ) {
        if field.scripting || field.data.disabled {
            return;
        }
        let original = field.literal.clone();
        let field = cx.weak_entity();
        picker::pick(event, window, cx, move |point, window, cx| {
            let _ = field.update(cx, |field, cx| {
                if !field.scripting && field.literal == original {
                    field.choose(json!(point), window, cx);
                }
            });
        });
    }

    fn unlink(input: &LineInput, window: &mut Window, cx: &mut App) {
        input.update(cx, |state, cx| {
            state.set_selection_focus(None, cx);
            if !state.focus_handle(cx).is_focused(window) {
                state.unselect(window, cx);
            }
        });
    }

    fn fully_selected(input: &InputState) -> bool {
        let range = input.selected_range();
        !range.is_empty() && range == (0..input.text().len())
    }

    fn on_pair_selection<A>(
        &self,
        action: fn(&Self, &mut Window, &mut App),
    ) -> impl Fn(&A, &mut Window, &mut App) + use<A> {
        let pair = self.clone();
        move |_, window, cx| {
            if [&pair.x, &pair.y].into_iter().all(|input| {
                let state = input.read(cx);
                state.has_selection_focus(window, cx) && Self::fully_selected(state)
            }) {
                action(&pair, window, cx);
                cx.stop_propagation();
            }
        }
    }

    fn select_both(&self, window: &Window, cx: &mut App) {
        let Some(focus) = [self.x.focus_handle(cx), self.y.focus_handle(cx)]
            .into_iter()
            .find(|handle| handle.is_focused(window))
        else {
            return;
        };
        for (input, reversed) in [(&self.x, false), (&self.y, true)] {
            input.update(cx, |state, cx| {
                // Keep native highlighting on the other axis without moving the caret.
                if !state.focus_handle(cx).is_focused(window) {
                    state.set_selection_focus(Some(focus.clone()), cx);
                }
                state.set_selected_range_with_direction(0..state.text().len(), reversed, cx);
            });
        }
    }

    fn copy(&self, _: &mut Window, cx: &mut App) {
        let text = format!("{}:{}", self.x.read(cx).value(), self.y.read(cx).value());
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn clear(&self, window: &mut Window, cx: &mut App) {
        for input in [&self.x, &self.y] {
            input.update(cx, |state, cx| state.replace_all("", window, cx));
        }
        self.x.focus_handle(cx).focus(window, cx);
    }

    fn parse(x: &str, y: &str) -> Result<types::Point, Invalid> {
        let coordinate = |s: &str| {
            s.parse::<i32>()
                .map_err(|_| Invalid::Format("editor-param-position"))
        };
        Ok(types::point(coordinate(x)?, coordinate(y)?))
    }

    fn coordinate(
        &self,
        input: &LineInput,
        axis: &'static str,
        field: &Field,
        cx: &Context<Field>,
    ) -> Input {
        let x = self.x.clone();
        let y = self.y.clone();
        Input::new(input)
            .id(axis)
            .aria_label(format!("{} {axis}", field.name(cx)))
            .small()
            .appearance(false)
            .focus_bordered(false)
            .disabled(field.data.disabled)
            .flex_1()
            .min_w_0()
            .on_paste(move |clipboard, window, cx| {
                let Some(text) = clipboard.text() else {
                    return false;
                };
                let Some((left, right)) = text.split_once(':') else {
                    return false;
                };
                if let Ok(point) = Self::parse(left.trim(), right.trim()) {
                    x.update(cx, |input, cx| {
                        input.replace_all(point.x.to_string(), window, cx);
                    });
                    y.update(cx, |input, cx| {
                        input.replace_all(point.y.to_string(), window, cx);
                    });
                }
                true
            })
    }
}

impl ParameterEditor for PositionEditor {
    fn control(
        &self,
        mut group: InputGroup,
        field: &Field,
        window: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let focused = self.x.focus_handle(cx).is_focused(window)
            || self.y.focus_handle(cx).is_focused(window);
        if focused {
            group = group.border_color(cx.theme().ring);
        }
        let placeholder = (!focused && field.literal.as_ref().is_none_or(Value::is_null))
            .then(|| field.placeholder(cx))
            .filter(|s| !s.is_empty());
        let select = self.clone();
        let double_click = self.clone();
        let drag = self.clone();
        let pair = div()
            .flex()
            .items_center()
            .size_full()
            .capture_action(move |_: &SelectAll, window, cx| {
                select.select_both(window, cx);
                cx.stop_propagation();
            })
            .capture_action(self.on_pair_selection::<Copy>(Self::copy))
            .capture_action(self.on_pair_selection::<Cut>(|pair, window, cx| {
                pair.copy(window, cx);
                pair.clear(window, cx);
            }))
            .capture_action(self.on_pair_selection::<Backspace>(Self::clear))
            .capture_action(self.on_pair_selection::<Delete>(Self::clear))
            .on_mouse_up(MouseButton::Left, move |event, window, cx| {
                if event.click_count == 2 {
                    double_click.select_both(window, cx);
                }
            })
            .on_mouse_move(move |event, window, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    let x = drag.x.read(cx);
                    let y = drag.y.read(cx);
                    if (x.focus_handle(cx).is_focused(window)
                        && event.position.x >= y.input_bounds().left())
                        || (y.focus_handle(cx).is_focused(window)
                            && event.position.x <= x.input_bounds().right())
                    {
                        drag.select_both(window, cx);
                    }
                }
            })
            .when(placeholder.is_some(), |pair| {
                // The shared placeholder is one target until both coordinates are visible.
                let x = self.x.focus_handle(cx);
                pair.opacity(0.)
                    .capture_any_mouse_down(move |event, window, cx| {
                        if event.button == MouseButton::Left {
                            x.focus(window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    })
            })
            .child(self.coordinate(&self.x, "X", field, cx).text_right())
            .child(":")
            .child(self.coordinate(&self.y, "Y", field, cx));
        let wayland = picker::on_wayland(window);
        let enabled = !wayland && !field.data.disabled && picker::is_available(cx);
        let title = cx.global::<Translations>().text(if wayland {
            "editor-param-pick-position-wayland"
        } else {
            "editor-param-pick-position"
        });
        let target = div()
            .when(enabled, |button| {
                button.capture_any_mouse_down(cx.listener(Self::pick))
            })
            .child(
                InputGroupButton::new("pick-position")
                    .icon(to_gpui_icon(IconType::Crosshair))
                    .tooltip(title.clone())
                    .accessibility_label(title)
                    .disabled(!enabled),
            );
        group
            .addon(
                Field::value_addon()
                    .relative()
                    .when_some(placeholder, |addon, text| {
                        addon.child(div().absolute().w_full().px_2().truncate().child(text))
                    })
                    .child(pair),
            )
            .addon(Field::end_addon("pick-position-addon").child(target))
    }

    fn reset(&mut self, value: Option<&Value>, _: SharedString, window: &mut Window, cx: &mut App) {
        for (axis, input) in [("x", &self.x), ("y", &self.y)] {
            let text = value
                .and_then(|v| v[axis].as_i64())
                .map_or_else(String::new, |n| n.to_string());
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    fn draft(&self, _: &Value, _: &ParameterKind, cx: &App) -> Result<Value, Invalid> {
        let point = Self::parse(&self.x.read(cx).value(), &self.y.read(cx).value())?;
        Ok(json!(point))
    }

    fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        let input = if self.x.read(cx).value().parse::<i32>().is_ok()
            && self.y.read(cx).value().parse::<i32>().is_err()
        {
            &self.y
        } else {
            &self.x
        };
        Some(input.focus_handle(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinates_require_two_signed_32_bit_integers() {
        assert_eq!(
            PositionEditor::parse("-1", "27").unwrap(),
            types::point(-1, 27)
        );
        for (x, y) in [
            ("5", ""),
            ("", "4"),
            ("-", "2"),
            ("2147483648", "0"),
            ("0", "-2147483649"),
        ] {
            assert!(PositionEditor::parse(x, y).is_err());
        }
    }
}

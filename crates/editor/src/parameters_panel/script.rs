use action_definition::parameters::ParameterKind;
use gpui_kit::{
    Anchor, App, AvailableSpace, ClipboardItem, Context, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Point, ScrollEvent,
    SharedString, Styled as _, Window,
    base::{Align, POPUP_PRIORITY, Placement, Positioner},
    canvas,
    component::{
        ActiveTheme as _, ThemeStyled as _, WindowExt as _,
        input::InputGroupButton,
        menu::{DropdownMenu, PopupMenuItem},
    },
    div, px,
};

use super::{Field, diagnostics::Language, multiline::MultilineEditor};
use crate::translations::Translations;

impl Field {
    pub(super) fn mode_picker(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let tr = cx.global::<Translations>();
        let (key, short_label) = self.editor.mode_label();
        let literal = tr.text(key);
        let expression = tr.text("editor-param-script");
        let short = if self.scripting {
            tr.text("editor-param-expr")
        } else {
            short_label.map_or_else(|| literal.clone(), SharedString::from)
        };
        let owner = cx.weak_entity();
        let scripting = self.scripting;
        let button = InputGroupButton::new("mode")
            .w_full()
            .label(short)
            .accessibility_label(format!(
                "{} · {}",
                self.name(cx),
                if scripting { &expression } else { &literal }
            ))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                [(false, literal.clone()), (true, expression.clone())]
                    .into_iter()
                    .fold(menu.min_w(px(144.)), |menu, (mode, title)| {
                        let owner = owner.clone();
                        menu.item(
                            PopupMenuItem::new(title)
                                .checked(mode == scripting)
                                .on_click(move |_, window, cx| {
                                    let _ = owner.update(cx, |field, cx| {
                                        field.toggle_mode(mode, window, cx);
                                    });
                                }),
                        )
                    })
            })
            .on_open_change(cx.listener(|field, open: &bool, _, _| field.menu_open = *open));
        div()
            .w(px(84.))
            .track_focus(&self.mode_focus)
            .tab_group()
            .capture_any_mouse_down(cx.listener(|field, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left
                    && !field.menu_open
                    && !field.mode_focus.contains_focused(window, cx)
                {
                    field.mode_focus.focus(window, cx);
                    window.focus_next(cx);
                }
            }))
            .child(button)
            .on_key_down(cx.listener(|field, event: &KeyDownEvent, window, cx| {
                if field.menu_open
                    || !field.mode_focus.contains_focused(window, cx)
                    || event.keystroke.modifiers.modified()
                {
                    return;
                }
                let script = match event.keystroke.key.as_str() {
                    "down" => true,
                    "up" => false,
                    _ => return,
                };
                field.toggle_mode(script, window, cx);
                cx.stop_propagation();
            }))
            .on_scroll(cx.listener(|field, event: &ScrollEvent, window, cx| {
                if field.menu_open || !field.group.contains_focused(window, cx) {
                    return;
                }
                let dy = event.delta.pixel_delta(px(1.)).y;
                if dy != px(0.) && field.scripting != (dy < px(0.)) {
                    field.toggle_mode(dy < px(0.), window, cx);
                    cx.stop_propagation();
                }
            }))
    }

    pub(super) fn paste_handler(
        cx: &Context<Self>,
    ) -> impl Fn(&ClipboardItem, &mut Window, &mut App) -> bool + use<> {
        let owner = cx.weak_entity();
        move |clipboard, window, cx| {
            let Some(text) = MultilineEditor::pasted_text(clipboard) else {
                return false;
            };
            owner
                .update(cx, |field, cx| field.expand(Some(&text), window, cx))
                .is_ok()
        }
    }

    pub(super) fn expand(
        &mut self,
        paste: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.expanded
            || (window.has_active_dialog(cx)
                && !matches!(self.target, super::field::FieldTarget::Input(_)))
        {
            return;
        }
        let code = self.active_editor().code_input();
        let language = if code.is_some() {
            Some(Language::Script)
        } else {
            self.data
                .schema_requires_object
                .map(|native| Language::Schema { native })
        };
        let (mut text, range) = if let Some(input) = code {
            let input = input.read(cx);
            (input.value().to_string(), input.selected_range())
        } else {
            let Some(input) = self.editor.multiline_input() else {
                return;
            };
            let input = input.read(cx);
            (
                self.literal
                    .as_ref()
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                input.selected_range(),
            )
        };
        let paste_present = paste.is_some();
        if let Some(paste) = paste {
            text.replace_range(range, paste);
        }
        if !paste_present
            && text == "[]"
            && matches!(self.data.parameter.kind, ParameterKind::Array(_))
        {
            let tr = cx.global::<Translations>();
            text = format!(
                "[\n    // {}\n    // {}\n]",
                tr.text("editor-array-first"),
                tr.text("editor-array-second")
            );
        }
        self.expanded = true;
        MultilineEditor::Parameter {
            field: cx.entity(),
            language,
            paste_present,
        }
        .open(self.name(cx), text, window, cx);
    }

    pub(super) fn error_popup(message: SharedString) -> impl IntoElement {
        canvas(
            move |bounds, window, cx| {
                let bubble = div()
                    .id("parameter-error")
                    .popover_style(cx)
                    .w(px(220.))
                    .p_2()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(message);
                let popup = Positioner::side(bounds)
                    .placement(Placement::Left)
                    .align(Align::Start)
                    .offset(px(4.))
                    .margin(px(8.))
                    .occlude()
                    .child(bubble);
                let mut popup = popup.into_any_element();
                popup.layout_as_root(AvailableSpace::min_size(), window, cx);
                window.defer_draw(popup, Point::default(), POPUP_PRIORITY, None);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

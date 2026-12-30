use gpui_kit::{
    App, AppContext as _, ClipboardItem, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window,
    base::input,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        input::Editor,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use icons::common::IconType;

use super::{Field, codec, diagnostics::Language};
use crate::{action_icons::to_gpui_icon, editor::picker, translations::Translations};

/// The dialog owns a separate draft. A row writes back to its list editor,
/// which owns the eventual script edit and undo step.
#[derive(Clone)]
pub(super) enum MultilineEditor {
    Parameter {
        field: Entity<Field>,
        language: Option<Language>,
        paste_present: bool,
    },
    ListExpression(Entity<input::EditorState>),
}

impl MultilineEditor {
    pub fn pasted_text(clipboard: &ClipboardItem) -> Option<String> {
        clipboard
            .text()
            .filter(|s| s.contains(['\n', '\r', '\u{2028}', '\u{2029}']))
    }

    pub fn expand_expression(
        input: &Entity<input::EditorState>,
        title: SharedString,
        paste: Option<&str>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut text = input.read(cx).value().to_string();
        if let Some(paste) = paste {
            text.replace_range(input.read(cx).selected_range(), paste);
        }
        Self::ListExpression(input.clone()).open(title, text, window, cx);
    }

    fn cancel(&self, cx: &mut App) {
        if let Self::Parameter { field, .. } = self {
            field.update(cx, |field, _| field.expanded = false);
        }
    }

    fn apply(&self, text: SharedString, changed: bool, window: &mut Window, cx: &mut App) -> bool {
        match self {
            Self::ListExpression(input) => {
                if input.read(cx).value() != text {
                    input.update(cx, |input, cx| input.replace_all(text, window, cx));
                }
                true
            }
            Self::Parameter {
                field,
                language,
                paste_present,
            } => field.update(cx, |field, cx| {
                field.expanded = false;
                let accepted = if !changed && !paste_present {
                    field.commit(window, cx)
                } else {
                    let value = if matches!(language, Some(Language::Script)) {
                        codec::expression(field.data.parameter, text.as_str())
                    } else {
                        codec::encode(field.data.parameter, text.to_string().into())
                    };
                    field.apply(value, window, cx)
                };
                field.expanded = !accepted;
                accepted
            }),
        }
    }

    fn toolbar(
        editor: &Entity<input::EditorState>,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let wayland = picker::on_wayland(window);
        let enabled = !wayland && picker::is_available(cx);
        let title = cx.global::<Translations>().text(if wayland {
            "editor-param-pick-position-wayland"
        } else {
            "editor-param-insert-position"
        });
        let editor = editor.clone();
        div()
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .pb_1()
            .child(
                div()
                    .id("insert-position")
                    .test_support()
                    .when(enabled, |button| {
                        button.capture_any_mouse_down(move |event, window, cx| {
                            let insert = Self::insert_position(&editor, cx);
                            picker::pick(event, window, cx, insert);
                        })
                    })
                    .child(
                        Button::new("pick-position")
                            .ghost()
                            .small()
                            .icon(to_gpui_icon(IconType::Crosshair))
                            .tooltip(title.clone())
                            .accessibility_label(title)
                            .disabled(!enabled),
                    ),
            )
    }

    fn insert_position(
        editor: &Entity<input::EditorState>,
        cx: &App,
    ) -> impl FnOnce(types::Point, &mut Window, &mut App) + use<> {
        let draft = editor.read(cx);
        let original = draft.text().clone();
        let selection = draft.selected_range();
        let editor = editor.downgrade();
        move |point, window, cx| {
            let _ = editor.update(cx, |draft, cx| {
                if draft.text() == &original {
                    draft.set_selected_range(selection, cx);
                    draft.replace(format!("new Point({}, {})", point.x, point.y), window, cx);
                    draft.focus(window, cx);
                }
            });
        }
    }

    pub fn open(self, title: SharedString, text: String, window: &mut Window, cx: &mut App) {
        let (language, apply_id, cancel_id) = match &self {
            Self::Parameter { language, .. } if window.has_active_dialog(cx) => (
                *language,
                "apply-input-expression",
                "cancel-input-expression",
            ),
            Self::Parameter { language, .. } => (*language, "apply", "cancel"),
            Self::ListExpression(_) => (
                Some(Language::Script),
                "apply-expression",
                "cancel-expression",
            ),
        };
        let original = SharedString::from(text);
        let state = cx.new(|cx| {
            input::EditorState::new(window, cx)
                .default_value(original.clone())
                .language(match language {
                    Some(Language::Script) => "typescript",
                    Some(Language::Schema { .. }) => "json",
                    None => "text",
                })
                .line_number(language.is_some())
                .soft_wrap(language.is_none())
        });
        if let Some(language) = language {
            language.watch(&state, window, cx);
        }
        let focus = state.focus_handle(cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let tr = cx.global::<Translations>();
            let error = match &self {
                Self::Parameter {
                    field,
                    language: None,
                    ..
                } => field
                    .read(cx)
                    .data
                    .parameter
                    .kind
                    .validate_text(&state.read(cx).value())
                    .err()
                    .map(|error| codec::Invalid::from(error).message(tr)),
                _ => None,
            };
            let invalid = error.is_some();
            let close = self.clone();
            let cancel = self.clone();
            let apply = self.clone();
            let editor = state.clone();
            let state = state.clone();
            let title = title.clone();
            let original = original.clone();
            dialog
                .title(title.clone())
                .centered()
                .width(px(760.))
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| close.cancel(cx))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new(cancel_id)
                                .label(tr.text("common-cancel"))
                                .on_click(move |_, window, cx| {
                                    cancel.cancel(cx);
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new(apply_id)
                                .primary()
                                .label(tr.text("editor-param-apply"))
                                .on_click(move |_, window, cx| {
                                    let text = state.read(cx).value();
                                    if let Some(language) = language
                                        && !language.check_now(&state, &text, cx)
                                    {
                                        state.focus_handle(cx).focus(window, cx);
                                        window.refresh();
                                        return;
                                    }
                                    let changed = text != original;
                                    if !invalid && apply.apply(text, changed, window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
                .content(move |content, window, cx| {
                    content
                        .h((window.viewport_size().height - px(200.)).clamp(px(100.), px(440.)))
                        .when(matches!(language, Some(Language::Script)), |content| {
                            content.child(Self::toolbar(&editor, window, cx))
                        })
                        .children(error.clone().map(|message| {
                            div()
                                .id("parameter-multiline-error")
                                .test_support()
                                .text_color(cx.theme().danger)
                                .child(message)
                        }))
                        .child(
                            div()
                                .id("parameter-multiline")
                                .test_support()
                                .w_full()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    Editor::new(&editor)
                                        .aria_label(title.clone())
                                        .size_full()
                                        .when(language.is_none(), |editor| {
                                            editor
                                                .font_family(cx.theme().font_family.clone())
                                                .text_sm()
                                        }),
                                ),
                        )
                })
        });
        focus.focus(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{MultilineEditor, input};

    #[gpui_kit::test]
    fn insert_position_uses_the_original_selection_and_undoes_in_one_step(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (editor, cx) = cx.add_window_view(input::EditorState::new);
        let prefix = "/* 🦀 */ move(";
        for selected in ["", "old"] {
            let original = format!("{prefix}{selected})");
            cx.update(|window, cx| {
                editor.update(cx, |draft, cx| {
                    draft.set_value(original.clone(), window, cx);
                    draft.set_selected_range(prefix.len()..prefix.len() + selected.len(), cx);
                });
                let insert = MultilineEditor::insert_position(&editor, cx);
                editor.update(cx, |draft, cx| draft.set_selected_range(0..0, cx));
                insert(types::point(-42, 75), window, cx);
                let draft = editor.read(cx);
                assert_eq!(draft.value(), "/* 🦀 */ move(new Point(-42, 75))");
                let end = draft.text().len() - 1;
                assert_eq!(draft.selected_range(), end..end);
            });
            cx.simulate_keystrokes("ctrl-z");
            cx.update(|_, cx| assert_eq!(editor.read(cx).value(), original));
        }
    }

    #[gpui_kit::test]
    fn late_position_does_not_replace_a_changed_draft(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (editor, cx) = cx.add_window_view(input::EditorState::new);
        cx.update(|window, cx| {
            let insert = MultilineEditor::insert_position(&editor, cx);
            editor.update(cx, |draft, cx| draft.replace("changed", window, cx));
            insert(types::point(42, 75), window, cx);
            assert_eq!(editor.read(cx).value(), "changed");
        });
    }
}

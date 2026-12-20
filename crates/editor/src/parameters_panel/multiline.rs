use gpui_kit::{
    App, AppContext as _, ClipboardItem, Entity, Focusable as _, InteractiveElement as _,
    ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window,
    base::input,
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        input::Editor,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{Field, codec};
use crate::translations::Translations;

/// The dialog owns a separate draft. A row writes back to its list editor,
/// which owns the eventual script edit and undo step.
#[derive(Clone)]
pub(super) enum MultilineEditor {
    Parameter {
        field: Entity<Field>,
        scripting: bool,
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
                scripting,
                paste_present,
            } => field.update(cx, |field, cx| {
                field.expanded = false;
                let accepted = if !changed && !paste_present {
                    field.commit(window, cx)
                } else {
                    let value = if *scripting {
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

    pub fn open(self, title: SharedString, text: String, window: &mut Window, cx: &mut App) {
        let (scripting, apply_id, cancel_id) = match &self {
            Self::Parameter { scripting, .. } if window.has_active_dialog(cx) => (
                *scripting,
                "apply-input-expression",
                "cancel-input-expression",
            ),
            Self::Parameter { scripting, .. } => (*scripting, "apply", "cancel"),
            Self::ListExpression(_) => (true, "apply-expression", "cancel-expression"),
        };
        let original = SharedString::from(text);
        let state = cx.new(|cx| {
            input::EditorState::new(window, cx)
                .default_value(original.clone())
                .language(if scripting { "typescript" } else { "text" })
                .line_number(scripting)
                .soft_wrap(!scripting)
        });
        let focus = state.focus_handle(cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let tr = cx.global::<Translations>();
            let error = match &self {
                Self::Parameter {
                    field,
                    scripting: false,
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
                                .label(tr.text("editor-save-cancel"))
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
                        .children(
                            error
                                .clone()
                                .map(|message| div().text_color(cx.theme().danger).child(message)),
                        )
                        .child(
                            div()
                                .id("parameter-multiline")
                                .test_support()
                                .size_full()
                                .child(
                                    Editor::new(&editor)
                                        .aria_label(title.clone())
                                        .size_full()
                                        .when(!scripting, |editor| {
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

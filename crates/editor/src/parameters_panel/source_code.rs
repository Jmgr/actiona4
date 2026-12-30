use std::rc::Rc;

use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement as _, ParentElement as _, Point, SharedString,
    Styled as _, TestSupportExt as _, Window,
    base::input::{EditorState, Enter, IndentInline, InputEvent, OutdentInline, RopeExt as _},
    component::{
        ActiveTheme as _, Sizable as _, Size,
        input::{Editor, InputGroup},
    },
    div,
    prelude::FluentBuilder as _,
    rems,
};
use serde_json::Value;

use super::{Field, editor::ParameterEditor};

/// Used for both a source-code parameter and the expression mode of a literal parameter.
pub(super) struct SourceCodeEditor {
    pub input: Entity<EditorState>,
}

impl SourceCodeEditor {
    pub fn inline_input<T: 'static>(
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Entity<EditorState> {
        cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language("typescript")
                .line_number(false)
                .folding(false)
                .soft_wrap(false)
                .scroll_beyond_last_line(Some(0))
                .searchable(false)
                .submit_on_enter(true);
            editor.set_scrollbar_renderer(Some(Rc::new(|_, _, _| div().into_any_element())));
            cx.on_blur(&editor.focus_handle(cx), window, |editor, _, cx| {
                if editor.text().lines_len() > 1 {
                    editor.set_scroll_offset(Point::default(), cx);
                }
            })
            .detach();
            editor
        })
    }

    pub fn inline(input: &Entity<EditorState>, editor: Editor, cx: &App) -> Div {
        div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .bg(cx.theme().info.opacity(0.08))
            .capture_action(|_: &IndentInline, window, cx| {
                window.focus_next(cx);
                cx.stop_propagation();
            })
            .capture_action(|_: &OutdentInline, window, cx| {
                window.focus_prev(cx);
                cx.stop_propagation();
            })
            .child(
                div()
                    .id("source-viewport")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(editor),
            )
            .when(input.read(cx).text().lines_len() > 1, |row| {
                row.child(
                    div()
                        .id("source-continuation")
                        .test_support()
                        .flex_none()
                        .px_1()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("[…]"),
                )
            })
    }

    pub fn new(window: &mut Window, cx: &mut Context<Field>) -> Self {
        let input = Self::inline_input(window, cx);
        cx.subscribe_in(
            &input,
            window,
            |field, _, event: &InputEvent, window, cx| {
                if field.active_editor().code_input().is_some() {
                    field.on_input(event, window, cx);
                }
            },
        )
        .detach();
        Self { input }
    }
}

impl ParameterEditor for SourceCodeEditor {
    fn code_input(&self) -> Option<&Entity<EditorState>> {
        Some(&self.input)
    }

    fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.input.focus_handle(cx))
    }

    fn hint(&self) -> Option<&'static str> {
        Some("editor-param-expression-hint")
    }

    fn reset(
        &mut self,
        value: Option<&Value>,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let source = value.and_then(Value::as_str).unwrap_or_default();
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(source.to_owned(), window, cx);
        });
    }

    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let height = rems(1.25);
        let editor = Editor::new(&self.input)
            .aria_label(field.name(cx))
            .with_size(Size::XSmall)
            .disabled(field.data.disabled)
            .appearance(false)
            .h(height)
            .line_height(height)
            .py_0()
            .on_paste(Field::paste_handler(cx));
        let inline = Self::inline(&self.input, editor, cx)
            .w_full()
            .h(height)
            .rounded(cx.theme().radius_tokens().sm)
            .capture_action(cx.listener(|field, enter: &Enter, window, cx| {
                // EditorState inserts a line break even when it emits PressEnter.
                cx.stop_propagation();
                if !enter.shift {
                    field.commit(window, cx);
                }
            }));
        group.addon(Field::value_addon().child(inline))
    }
}

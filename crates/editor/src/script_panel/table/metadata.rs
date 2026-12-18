use action_definition::tree::{Error, Node, NodeId};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    base::StyledExt,
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Escape, Input, InputEvent, InputState, Textarea, TextareaState},
        menu::{ContextMenuExt as _, PopupMenuItem},
        table::TableState,
    },
    deferred, div, px,
};

use super::{ActionRows, HistoryEdit};
use crate::translations::Translations;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum MetadataField {
    Label,
    Comment,
}

impl MetadataField {
    const fn edit_title(self) -> &'static str {
        match self {
            Self::Label => "editor-script-edit-label",
            Self::Comment => "editor-script-edit-comment",
        }
    }

    const fn field_name(self) -> &'static str {
        match self {
            Self::Label => "editor-script-label",
            Self::Comment => "editor-script-comment",
        }
    }

    fn read(self, node: &Node) -> Option<&str> {
        match self {
            Self::Label => node.label(),
            Self::Comment => node.comment(),
        }
    }
}

enum MetadataInput {
    Label(Entity<InputState>),
    Comment(Entity<TextareaState>),
}

pub(super) struct MetadataEditor {
    pub(super) node_id: NodeId,
    field: MetadataField,
    error: Option<Error>,
    input: MetadataInput,
    _subscription: Subscription,
}

impl MetadataEditor {
    fn new(
        node_id: NodeId,
        field: MetadataField,
        value: SharedString,
        window: &mut Window,
        cx: &mut Context<TableState<ActionRows>>,
    ) -> Self {
        let (input, subscription) = match field {
            MetadataField::Label => {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
                let subscription =
                    cx.subscribe_in(&input, window, |table, _, event, window, cx| {
                        Self::handle_input_event(table, event, window, cx);
                    });
                (MetadataInput::Label(input), subscription)
            }
            MetadataField::Comment => {
                let input = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .default_value(value)
                        .submit_on_enter(true)
                });
                let subscription =
                    cx.subscribe_in(&input, window, |table, _, event, window, cx| {
                        Self::handle_input_event(table, event, window, cx);
                    });
                (MetadataInput::Comment(input), subscription)
            }
        };
        Self {
            node_id,
            field,
            error: None,
            input,
            _subscription: subscription,
        }
    }

    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.input {
            MetadataInput::Label(input) => input.focus_handle(cx),
            MetadataInput::Comment(input) => input.focus_handle(cx),
        }
    }

    fn read_value(&self, cx: &App) -> SharedString {
        match &self.input {
            MetadataInput::Label(input) => input.read(cx).value(),
            MetadataInput::Comment(input) => input.read(cx).value(),
        }
    }

    fn handle_input_event(
        table: &mut TableState<ActionRows>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<TableState<ActionRows>>,
    ) {
        match event {
            InputEvent::PressEnter { secondary, shift } if *secondary || !shift => {
                ActionRows::finish_metadata_edit(table, window, cx);
            }
            InputEvent::Blur => {
                table.delegate_mut().commit_metadata_edit(cx);
                cx.notify();
            }
            InputEvent::Change if table.delegate_mut().clear_metadata_error() => cx.notify(),
            _ => {}
        }
    }

    fn render(&self, cx: &Context<TableState<ActionRows>>) -> impl IntoElement + use<> {
        let translations = cx.global::<Translations>();
        let label = translations.text(self.field.field_name());
        let input = match &self.input {
            MetadataInput::Label(input) => Input::new(input)
                .aria_label(label)
                .small()
                .h(px(24.))
                .into_any_element(),
            MetadataInput::Comment(input) => Textarea::new(input)
                .aria_label(label)
                .small()
                .h(px(84.))
                .into_any_element(),
        };
        // Paint above adjacent rows while keeping the table's row height fixed.
        div().relative().size_full().child(deferred(
            div()
                .id("metadata-editor")
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .v_flex()
                .occlude()
                .bg(cx.theme().background)
                .rounded_md()
                .shadow_md()
                .child(input)
                .children(matches!(self.field, MetadataField::Comment).then(|| {
                    div()
                        .px_1()
                        .pb_1()
                        .text_xs()
                        .whitespace_normal()
                        .text_color(cx.theme().muted_foreground)
                        .child(translations.text("editor-script-comment-edit-keys"))
                }))
                .children(self.error.as_ref().map(|error| {
                    let message = match error {
                        Error::DuplicateLabel(_) => "editor-script-duplicate-label",
                        _ => "editor-script-edit-failed",
                    };
                    div()
                        .id("metadata-edit-error")
                        .role(Role::Alert)
                        .p_1()
                        .text_sm()
                        .whitespace_normal()
                        .text_color(cx.theme().danger)
                        .child(translations.text(message))
                }))
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|table, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Left {
                        ActionRows::finish_metadata_edit(table, window, cx);
                    }
                }))
                .on_action(cx.listener(|table, _: &Escape, window, cx| {
                    table.delegate_mut().cancel_metadata_edit();
                    table.focus_handle(cx).focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                })),
        ))
    }
}

impl ActionRows {
    fn read_metadata(&self, id: NodeId, field: MetadataField) -> Result<Option<&str>, Error> {
        self.tree.get_node(id).map(|node| field.read(node))
    }

    fn write_metadata(
        &mut self,
        id: NodeId,
        field: MetadataField,
        value: &str,
    ) -> Result<(), Error> {
        if self.read_metadata(id, field)?.unwrap_or_default() == value {
            return Ok(());
        }
        self.edit_tree(|_, tree| {
            let edit = match field {
                MetadataField::Label => {
                    tree.set_node_label(id, value)?;
                    HistoryEdit::EditLabel
                }
                MetadataField::Comment => {
                    tree.set_node_comment(id, value)?;
                    HistoryEdit::EditComment
                }
            };
            Ok(Some(((), edit)))
        })?;
        Ok(())
    }

    fn begin_metadata_edit(
        table: &mut TableState<Self>,
        id: NodeId,
        field: MetadataField,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let rows = table.delegate_mut();
        if let Some(editor) = &rows.metadata_editor
            && editor.node_id == id
            && editor.field == field
        {
            editor.focus_handle(cx).focus(window, cx);
            return;
        }
        if !rows.commit_metadata_edit(cx) {
            if let Some(editor) = &rows.metadata_editor {
                editor.focus_handle(cx).focus(window, cx);
            }
            cx.notify();
            return;
        }
        let Ok(value) = rows.read_metadata(id, field) else {
            return;
        };
        let value = SharedString::from(value.unwrap_or_default());
        let editor = MetadataEditor::new(id, field, value, window, cx);
        let focus = editor.focus_handle(cx);
        rows.metadata_editor = Some(editor);
        cx.notify();
        window.on_next_frame(move |window, cx| focus.focus(window, cx));
    }

    pub(in crate::script_panel) fn finish_metadata_edit(
        table: &mut TableState<Self>,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> bool {
        if table.delegate().metadata_editor.is_none() {
            return true;
        }
        let valid = table.delegate_mut().commit_metadata_edit(cx);
        if let Some(editor) = &table.delegate().metadata_editor {
            editor.focus_handle(cx).focus(window, cx);
        } else {
            table.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
        valid
    }

    pub(in crate::script_panel) fn commit_metadata_edit(&mut self, cx: &App) -> bool {
        let Some(mut editor) = self.metadata_editor.take() else {
            return true;
        };
        let value = editor.read_value(cx);
        if let Err(error) = self.write_metadata(editor.node_id, editor.field, value.as_str()) {
            editor.error = Some(error);
            self.metadata_editor = Some(editor);
            return false;
        }
        true
    }

    pub(in crate::script_panel) fn cancel_metadata_edit(&mut self) -> bool {
        self.metadata_editor.take().is_some()
    }

    fn clear_metadata_error(&mut self) -> bool {
        self.metadata_editor
            .as_mut()
            .and_then(|editor| editor.error.take())
            .is_some()
    }
}

pub(super) fn metadata_preview(value: Option<&str>) -> SharedString {
    let value = value.unwrap_or_default();
    value.split_once(['\r', '\n']).map_or_else(
        || value.into(),
        |(first_line, _)| format!("{first_line}…").into(),
    )
}

pub(super) fn render_metadata_cell(
    row_ix: usize,
    id: NodeId,
    field: MetadataField,
    value: Option<&str>,
    editor: Option<&MetadataEditor>,
    cx: &Context<TableState<ActionRows>>,
) -> AnyElement {
    if let Some(editor) = editor
        && editor.node_id == id
        && editor.field == field
    {
        return editor.render(cx).into_any_element();
    }
    let table = cx.entity();
    let open_editor = move |window: &mut Window, cx: &mut App| {
        table.update(cx, |table, cx| {
            ActionRows::begin_metadata_edit(table, id, field, window, cx);
        });
    };
    let open_on_double_click = open_editor.clone();
    div()
        .id((field.edit_title(), row_ix))
        .size_full()
        .flex()
        .items_center()
        .child(div().min_w_0().truncate().child(metadata_preview(value)))
        .on_click(move |event, window, cx| {
            if event.click_count() == 2 {
                cx.stop_propagation();
                open_on_double_click(window, cx);
            }
        })
        .context_menu(move |menu, _, cx| {
            let open_editor = open_editor.clone();
            let title = cx.global::<Translations>().text(field.edit_title());
            menu.item(PopupMenuItem::new(title).on_click(move |_, window, cx| {
                open_editor(window, cx);
            }))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{ActionRows, Error, MetadataField};
    use crate::script_panel::sample::build_sample_tree;

    #[test]
    fn undo_restores_labels_and_invalid_or_unchanged_edits_preserve_redo() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let prompt = rows.visible[0];
        let click = rows.visible[2];

        rows.write_metadata(click, MetadataField::Label, "renamed")
            .unwrap();
        assert!(rows.restore_history(false));
        assert_eq!(rows.tree.node_by_label("click_target"), Some(click));
        assert!(
            rows.write_metadata(prompt, MetadataField::Label, "click_target")
                .is_err()
        );
        rows.write_metadata(click, MetadataField::Label, "click_target")
            .unwrap();
        assert!(!rows.can_undo());
        assert!(rows.restore_history(true));
        assert_eq!(rows.tree.node_by_label("renamed"), Some(click));
    }

    #[test]
    fn filter_updates_after_metadata_edits_undo_and_redo() {
        use crate::{script_panel::table::FilterScope, translations::Translations};

        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let click = rows.visible[2];
        let en = Translations::load(Some("en-US")).unwrap();
        rows.set_filter("confirm", FilterScope::Comment, &en);
        rows.select(0, false, false);
        rows.write_metadata(click, MetadataField::Comment, "Updated")
            .unwrap();
        assert!(rows.visible.is_empty());
        assert!(rows.selected.is_empty());
        assert!(rows.restore_history(false));
        assert_eq!(rows.visible, [click]);
        assert!(rows.restore_history(true));
        assert!(rows.visible.is_empty());
        rows.set_filter("updated", FilterScope::Comment, &en);
        assert_eq!(rows.visible, [click]);
    }

    #[test]
    fn edits_unique_labels_and_allows_duplicate_comments() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let prompt = rows.visible[0];
        let click = rows.visible[2];

        rows.write_metadata(prompt, MetadataField::Label, "prompt")
            .unwrap();
        let error = rows
            .write_metadata(prompt, MetadataField::Label, "click_target")
            .unwrap_err();
        assert!(matches!(error, Error::DuplicateLabel(label) if label == "click_target"));
        assert_eq!(
            rows.read_metadata(prompt, MetadataField::Label).unwrap(),
            Some("prompt")
        );
        rows.write_metadata(click, MetadataField::Label, "")
            .unwrap();
        assert_eq!(
            rows.read_metadata(click, MetadataField::Label).unwrap(),
            None
        );
        rows.write_metadata(prompt, MetadataField::Label, "click_target")
            .unwrap();

        let comment = "  Review this\nSecond line  ";
        rows.write_metadata(prompt, MetadataField::Comment, comment)
            .unwrap();
        rows.write_metadata(click, MetadataField::Comment, comment)
            .unwrap();
        assert_eq!(
            rows.read_metadata(prompt, MetadataField::Comment).unwrap(),
            Some(comment)
        );
        assert_eq!(
            rows.read_metadata(click, MetadataField::Comment).unwrap(),
            Some(comment)
        );
        rows.write_metadata(click, MetadataField::Comment, "")
            .unwrap();
        assert_eq!(
            rows.read_metadata(click, MetadataField::Comment).unwrap(),
            None
        );
    }
}

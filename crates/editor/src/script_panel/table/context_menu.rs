use action_definition::tree::NodeId;
use gpui_kit::{
    Context, Focusable as _, Window,
    assets::IconName,
    component::{
        menu::{PopupMenu, PopupMenuItem},
        table::TableState,
    },
};

use super::{ActionRows, ClipboardCommand, metadata::MetadataField};
use crate::{editor, translations::Translations};

impl ActionRows {
    pub(super) fn prepare_row_menu(
        table: &mut TableState<Self>,
        row_ix: usize,
        id: Option<NodeId>,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        // Finishing an edit may have removed a row from the filtered results.
        if !Self::finish_metadata_edit(table, window, cx)
            || table.delegate().visible.get(row_ix).copied() != id
        {
            cx.stop_propagation();
            return;
        }
        table.focus_handle(cx).focus(window, cx);
        let rows = table.delegate_mut();
        if let Some(id) = id {
            if rows.selected.contains(&id) {
                rows.anchor = Some(id);
            } else {
                rows.select(row_ix, false, false);
            }
        } else {
            rows.clear_selection();
            // The table only records clicks on real rows. Include its stripe
            // filler rows and the empty view so both can offer Paste at end.
            table.set_right_clicked_row(Some(row_ix), cx);
        }
        let rows = table.delegate();
        if rows.selected.is_empty()
            && !rows.can_run_clipboard(ClipboardCommand::Copy)
            && !rows.can_run_clipboard(ClipboardCommand::Paste)
        {
            table.set_right_clicked_row(None, cx);
            cx.stop_propagation();
        }
        cx.notify();
    }

    pub(super) fn row_menu(
        &self,
        row_ix: usize,
        mut menu: PopupMenu,
        cx: &Context<TableState<Self>>,
    ) -> PopupMenu {
        let translations = cx.global::<Translations>();
        let item = |key, icon: IconName| PopupMenuItem::new(translations.text(key)).icon(icon);
        let id = self.visible.get(row_ix).copied();
        let node = id.map(|id| (id, self.tree.get_node(id).expect("visible node exists")));
        let branch = node.is_some_and(|(_, node)| node.is_branch());
        if self.can_run_clipboard(ClipboardCommand::Cut) {
            let key = if branch {
                "editor-script-cut-contents"
            } else {
                "editor-script-cut"
            };
            menu = menu.item(item(key, IconName::Scissors).action(Box::new(editor::Cut)));
        }
        if self.can_run_clipboard(ClipboardCommand::Copy) {
            let key = if branch {
                "editor-script-copy-contents"
            } else {
                "editor-script-copy"
            };
            menu = menu.item(item(key, IconName::Copy).action(Box::new(editor::Copy)));
        }
        if self.can_run_clipboard(ClipboardCommand::Paste) {
            let key = match node {
                None => "editor-script-paste-end",
                Some(_) if branch => "editor-script-paste-branch",
                Some(_) => "editor-script-paste-before",
            };
            menu = menu.item(item(key, IconName::ClipboardPaste).action(Box::new(editor::Paste)));
        }
        if self.can_run_clipboard(ClipboardCommand::Duplicate) {
            menu = menu.separator().item(
                item("editor-script-duplicate", IconName::CopyPlus)
                    .action(Box::new(editor::Duplicate)),
            );
        }
        if let Some(enable) = self.enable_target() {
            let (key, icon) = if enable {
                ("editor-script-enable", IconName::Check)
            } else {
                ("editor-script-disable", IconName::CircleSlash)
            };
            menu = menu
                .separator()
                .item(item(key, icon).action(Box::new(editor::ToggleEnabled)));
        }
        if self.selected.len() == 1
            && let Some((id, node)) = node
        {
            menu = menu.separator();
            for (field, icon) in [
                (MetadataField::Label, IconName::Tag),
                (MetadataField::Comment, IconName::MessageSquare),
            ] {
                menu = menu.item(item(field.edit_title(), icon).on_click(cx.listener(
                    move |table, _, window, cx| {
                        Self::begin_metadata_edit(table, id, field, window, cx);
                    },
                )));
            }
            if self.filter.is_none() && node.has_children() {
                let (key, icon) = if node.is_collapsed() {
                    ("editor-script-expand", IconName::ChevronRight)
                } else {
                    ("editor-script-collapse", IconName::ChevronDown)
                };
                menu = menu.item(
                    item(key, icon).on_click(cx.listener(move |table, _, _, cx| {
                        let rows = table.delegate_mut();
                        if rows.visible.contains(&id) {
                            rows.toggle_collapsed(id);
                            cx.notify();
                        }
                    })),
                );
            }
        }
        if self.can_delete_selected_actions() {
            menu = menu.separator().item(
                item("editor-script-delete", IconName::Trash)
                    .action(Box::new(editor::DeleteAction)),
            );
        }
        menu
    }
}

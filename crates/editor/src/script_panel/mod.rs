mod action_drop;
mod filter_bar;
#[cfg(test)]
pub mod sample;
pub mod summary;
mod table;

use action_definition::{actions::ActionDefinition, tree::ActionTree};
use gpui_kit::{
    App, AppContext as _, Bounds, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, ParentElement as _,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    base::{
        StyledExt,
        actions::{Cancel, SelectDown, SelectNextColumn, SelectPrevColumn, SelectUp},
    },
    component::{
        ElementExt as _,
        dock::{BasePanel, Panel, PanelEvent},
        table::{DataTable, TableEvent, TableState},
    },
    div,
};

pub use self::table::{
    ClipboardCommand,
    parameters::{FieldValue, ParameterSelection, Targets},
};
use self::{action_drop::ActionDrop, filter_bar::FilterBar, table::ActionRows};
use crate::{settings::ScriptColumnLayout, translations::Translations};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnabledCommand {
    Toggle,
    Selection(bool),
    InvertSelection,
    All(bool),
}

pub struct ScriptPanel {
    filter: FilterBar,
    table: Entity<TableState<ActionRows>>,
    focus: FocusHandle,
    bounds: Bounds<Pixels>,
}

impl ScriptPanel {
    pub const KEY_CONTEXT: &str = "ScriptPanel";
    pub const SHORTCUT_CONTEXT: &str = "(ScriptPanel || (ScriptPanel > DataTable)) && !Input";

    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        tree: ActionTree,
        columns: &[ScriptColumnLayout],
        undo_history_limit: usize,
    ) -> Self {
        let mut rows = ActionRows::new(tree, columns);
        rows.set_undo_history_limit(undo_history_limit);
        let table = cx.new(|cx| {
            TableState::new(rows, window, cx)
                .row_selectable(false)
                .col_selectable(false)
                .col_resizable(true)
        });
        let mut revision = table.read(cx).delegate().revision();
        let mut selection = table.read(cx).delegate().selection().clone();
        cx.observe(&table, move |_, table, cx| {
            let rows = table.read(cx).delegate();
            let current = rows.revision();
            if revision != current || &selection != rows.selection() {
                selection.clone_from(rows.selection());
                revision = current;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&table, |_, table, event: &TableEvent, cx| {
            table.update(cx, |table, cx| {
                match event {
                    TableEvent::ColumnWidthsChanged(widths) => {
                        table.delegate_mut().update_column_widths(widths);
                    }
                    TableEvent::MoveColumn(..) => {}
                    _ => return,
                }
                table.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.observe_global_in::<Translations>(window, |panel, window, cx| {
            panel.filter.update_locale(window, cx);
            panel.table.update(cx, |table, cx| {
                table
                    .delegate_mut()
                    .update_filter_locale(cx.global::<Translations>());
                table.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        Self {
            filter: FilterBar::new(window, cx),
            table,
            focus: cx.focus_handle(),
            bounds: Bounds::default(),
        }
    }

    pub fn only_branches_selected(&self, cx: &App) -> bool {
        self.table.read(cx).delegate().only_branches_selected()
    }

    pub fn parameters(&self, cx: &App) -> Option<ParameterSelection> {
        self.table.read(cx).delegate().parameters()
    }

    pub fn edit_parameters(
        &self,
        targets: &Targets,
        edits: &[(&'static str, &serde_json::Value)],
        origins: Option<&[Option<usize>]>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.table.update(cx, |table, cx| {
            if table
                .delegate_mut()
                .edit_parameters(targets, edits, origins)
                .unwrap_or(false)
            {
                table.refresh(cx);
                cx.notify();
                true
            } else {
                false
            }
        })
    }

    pub fn revision(&self, cx: &App) -> u64 {
        self.table.read(cx).delegate().revision()
    }

    pub fn replace_tree(&self, tree: ActionTree, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.clear(window, cx);
        self.table.update(cx, |table, cx| {
            table.delegate_mut().replace_tree(tree);
            table.refresh(cx);
            table.scroll_to_col(0, cx);
            table.scroll_to_row(0, cx);
            table.focus_handle(cx).focus(window, cx);
            cx.notify();
        });
    }

    pub fn snapshot(&self, cx: &App) -> ActionTree {
        self.table.read(cx).delegate().snapshot()
    }

    pub fn append_action(
        &self,
        definition: &ActionDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table.update(cx, |table, cx| {
            ActionDrop::AppendToRoot.insert_action(definition, table, window, cx);
        });
    }

    pub fn commit_metadata_edit(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.table.update(cx, |table, cx| {
            ActionRows::finish_metadata_edit(table, window, cx)
        })
    }

    pub fn contains_point(&self, point: Point<Pixels>) -> bool {
        self.bounds.contains(&point)
    }

    pub fn collect_column_layout(&self, cx: &App) -> Vec<ScriptColumnLayout> {
        self.table.read(cx).delegate().collect_column_layout()
    }

    pub fn set_undo_history_limit(&self, limit: usize, cx: &mut Context<Self>) {
        self.table.update(cx, |table, _| {
            table.delegate_mut().set_undo_history_limit(limit);
        });
        cx.notify();
    }

    pub fn can_undo(&self, cx: &App) -> bool {
        self.table.read(cx).delegate().can_undo()
    }

    pub fn can_redo(&self, cx: &App) -> bool {
        self.table.read(cx).delegate().can_redo()
    }

    pub fn history_label(&self, redo: bool, cx: &App) -> Option<SharedString> {
        self.table
            .read(cx)
            .delegate()
            .history_edit(redo)?
            .menu_label(redo, cx.global::<Translations>())
    }

    pub fn restore_history(&self, redo: bool, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let rows = table.delegate_mut();
            if rows.commit_metadata_edit(cx) && rows.restore_history(redo) {
                table.refresh(cx);
            }
            cx.notify();
        });
    }

    fn has_navigation_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window) || self.table.focus_handle(cx).is_focused(window)
    }

    fn select_adjacent(&self, down: bool, window: &Window, cx: &mut Context<Self>) {
        if !self.has_navigation_focus(window, cx) {
            return;
        }
        self.table.update(cx, |table, cx| {
            if let Some(row) = table.delegate_mut().select_adjacent(down) {
                table.scroll_to_row(row, cx);
                cx.notify();
            }
        });
        cx.stop_propagation();
    }

    fn set_active_row_collapsed(&self, collapsed: bool, window: &Window, cx: &mut Context<Self>) {
        if !self.has_navigation_focus(window, cx) {
            return;
        }
        self.table.update(cx, |table, cx| {
            if table.delegate_mut().commit_metadata_edit(cx) {
                table.delegate_mut().set_active_row_collapsed(collapsed);
            }
            cx.notify();
        });
        cx.stop_propagation();
    }

    pub fn select_all(&self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            table.delegate_mut().select_all();
            cx.notify();
        });
    }

    pub fn clear_selection(&self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            if table.delegate_mut().clear_selection() {
                cx.notify();
            }
        });
    }

    pub fn invert_selection(&self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            table.delegate_mut().invert_selection();
            cx.notify();
        });
    }

    pub fn can_run_clipboard(&self, command: ClipboardCommand, cx: &App) -> bool {
        self.table.read(cx).delegate().can_run_clipboard(command)
    }

    pub fn run_clipboard(
        &self,
        command: ClipboardCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table.update(cx, |table, cx| {
            if !ActionRows::finish_metadata_edit(table, window, cx) {
                return;
            }
            match table.delegate_mut().run_clipboard(command) {
                Ok(Some(row)) => table.scroll_to_row(row, cx),
                Ok(None) => {}
                Err(error) => eprintln!("Failed to edit script actions: {error}"),
            }
            cx.notify();
        });
    }

    pub fn can_change_enabled(&self, command: EnabledCommand, cx: &App) -> bool {
        self.table.read(cx).delegate().can_change_enabled(command)
    }

    pub fn change_enabled(
        &self,
        command: EnabledCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table.update(cx, |table, cx| {
            if ActionRows::finish_metadata_edit(table, window, cx) {
                table.delegate_mut().change_enabled(command);
                cx.notify();
            }
        });
    }

    pub fn can_delete_selected_actions(&self, cx: &App) -> bool {
        self.table.read(cx).delegate().can_delete_selected_actions()
    }

    pub fn delete_selected_actions(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            if ActionRows::finish_metadata_edit(table, window, cx)
                && table.delegate_mut().delete_selected_actions()
            {
                if let Some(row) = table.delegate().find_anchor_row() {
                    table.scroll_to_row(row, cx);
                }
                cx.notify();
            }
        });
    }

    pub fn can_move_selected_actions(&self, down: bool, cx: &App) -> bool {
        self.table
            .read(cx)
            .delegate()
            .can_move_selected_actions(down)
    }

    pub fn move_selected_actions(&self, down: bool, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let rows = table.delegate_mut();
            if rows.commit_metadata_edit(cx)
                && let Some(row) = rows.move_selected_actions(down)
            {
                table.scroll_to_row(row, cx);
            }
            cx.notify();
        });
    }
}

impl Render for ScriptPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = cx.entity();
        let table = div()
            .id("script-table-area")
            .flex_1()
            .min_h_0()
            .w_full()
            .key_context(Self::KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|panel, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter"
                    && event.keystroke.modifiers == Modifiers::default()
                    && panel.has_navigation_focus(window, cx)
                    && panel.commit_metadata_edit(window, cx)
                {
                    panel.table.update(cx, |table, cx| {
                        if let Some(row) = table.delegate_mut().reveal_result() {
                            panel.filter.clear(window, cx);
                            table.scroll_to_row(row, cx);
                            cx.stop_propagation();
                        }
                    });
                }
            }))
            .on_click(cx.listener(|panel, event: &ClickEvent, window, cx| {
                if event.is_keyboard()
                    || cx.has_active_drag()
                    || matches!(event, ClickEvent::Mouse(click)
                        if (click.up.position - click.down.position).magnitude() > 2.)
                {
                    return;
                }
                // Clicks on rows and headers are handled within the table.
                panel.table.focus_handle(cx).focus(window, cx);
                panel.clear_selection(cx);
            }))
            .on_modifiers_changed(|_, window, cx| {
                if cx.has_active_drag() {
                    window.refresh();
                }
            })
            .capture_action(cx.listener(|panel, _: &SelectUp, window, cx| {
                panel.select_adjacent(false, window, cx);
            }))
            .capture_action(cx.listener(|panel, _: &SelectDown, window, cx| {
                panel.select_adjacent(true, window, cx);
            }))
            .capture_action(cx.listener(|panel, _: &SelectPrevColumn, window, cx| {
                panel.set_active_row_collapsed(true, window, cx);
            }))
            .capture_action(cx.listener(|panel, _: &SelectNextColumn, window, cx| {
                panel.set_active_row_collapsed(false, window, cx);
            }))
            .capture_action(cx.listener(|panel, _: &Cancel, window, cx| {
                if !cx.stop_active_drag(window) {
                    if !panel.has_navigation_focus(window, cx) {
                        return;
                    }
                    panel.table.update(cx, |table, cx| {
                        if !table.delegate_mut().cancel_metadata_edit() {
                            table.delegate_mut().clear_selection();
                        }
                        cx.notify();
                    });
                }
                cx.stop_propagation();
            }))
            .child(DataTable::new(&self.table).stripe(true));
        div()
            .id("script-panel")
            .size_full()
            .v_flex()
            .on_prepaint(move |bounds, _, cx| {
                panel.update(cx, |panel, _| panel.bounds = bounds);
            })
            .child(self.render_filter(cx))
            .child(table)
    }
}

impl Focusable for ScriptPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<PanelEvent> for ScriptPanel {}

impl BasePanel for ScriptPanel {
    fn panel_name(&self) -> &'static str {
        "script"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for ScriptPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.global::<Translations>().text("editor-panel-script")
    }
}

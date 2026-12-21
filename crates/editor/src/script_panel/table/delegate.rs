use std::ops::Range;

use action_definition::{actions::WithDefinition as _, tree::Node};
use gpui_kit::{
    App, ClickEvent, Context, Div, Focusable, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, ElementExt as _, Icon,
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        table::{Column, TableDelegate, TableState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    ActionRows,
    columns::ScriptColumn,
    metadata::{MetadataField, render_metadata_cell},
};
use crate::{
    action_icons::{create_action_icon, create_branch_icon},
    description_tooltip::DescriptionTooltip,
    script_panel::action_drop::{ActionDrop, register_row_drag, render_row_drop_targets},
    translations::Translations,
};

const COLUMN_TRAILING_SPACE: Pixels = px(12.);
const INDENT_PER_LEVEL: Pixels = px(16.);
const EXPAND_COLLAPSE_WIDTH: Pixels = px(16.);

impl TableDelegate for ActionRows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }
    fn rows_count(&self, _: &App) -> usize {
        self.visible.len()
    }

    fn visible_rows_changed(
        &mut self,
        visible_range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        // The empty state has no scroll viewport. Once the list first lays out,
        // DataTable can use its measured height to paint the remaining stripes.
        let visible = !visible_range.is_empty();
        if visible && !self.body_visible {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        self.body_visible = visible;
    }

    fn column(&self, col_ix: usize, cx: &App) -> Column {
        let (column, _) = self.columns[col_ix];
        let (key, _) = column.properties();
        let width = self.displayed_column_width(col_ix);
        let column = Column::new(key, cx.global::<Translations>().text(key));
        let max_width = column.max_width.max(width);
        column.max_width(max_width).width(width).resizable(true)
    }

    fn fit_column(
        &mut self,
        col_ix: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        let (column, _) = *self.columns.get(col_ix)?;
        let translations = cx.global::<Translations>();
        let mut style = window.text_style();
        style.font_family = cx.theme().font_family.clone();
        // The default table size uses text_sm for both headers and cells.
        let font_size = window.rem_size() * 0.875;
        let measure = |text: SharedString| {
            let text = text
                .split_once(['\r', '\n'])
                .map(|(line, _)| SharedString::from(line))
                .unwrap_or(text);
            if text.is_empty() {
                return Pixels::ZERO;
            }
            let run = style.to_run(text.len());
            window
                .text_system()
                .shape_line(text, font_size, &[run], None)
                .width
        };
        let header_width = measure(translations.text(column.properties().0));
        let cell_widths = self.visible.iter().map(|&id| {
            let node = self.tree.get_node(id).expect("visible node exists");
            let text_width = measure(column.text(&self.tree, id, translations));
            if matches!(column, ScriptColumn::Label)
                && self.tree.disabled_subtree_root(id).is_some()
            {
                text_width + window.rem_size() * 1.5
            } else if matches!(column, ScriptColumn::ActionType) {
                // Include the indentation, expand control, size_4 icon and gap_2.
                let indent = if self.filter.is_some() {
                    Pixels::ZERO
                } else {
                    tree_indent(node) + EXPAND_COLLAPSE_WIDTH
                };
                text_width + indent + window.rem_size() * 1.5
            } else {
                text_width
            }
        });
        // TableState adds the cell padding and applies the resize bounds.
        cell_widths.chain([header_width]).max()
    }

    fn render_header(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let table = cx.entity();
        div()
            .id("header")
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_prepaint(move |bounds, window, cx| {
                let width = (bounds.size.width - COLUMN_TRAILING_SPACE).max(Pixels::ZERO);
                if table.read(cx).delegate().column_area_width != width {
                    // Refresh after layout so the header and body use the same widths.
                    window.defer(cx, move |_, cx| {
                        table.update(cx, |table, cx| {
                            table.delegate_mut().column_area_width = width;
                            table.refresh(cx);
                            cx.notify();
                        });
                    });
                }
            })
    }

    fn render_last_empty_col(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div().w(COLUMN_TRAILING_SPACE).h_full().flex_shrink_0()
    }

    fn move_column(
        &mut self,
        col_ix: usize,
        to_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        let column = self.columns.remove(col_ix);
        self.columns.insert(to_ix, column);
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let table = cx.entity();
        div()
            .size_full()
            .flex()
            .items_center()
            .child(self.column(col_ix, cx).name)
            .context_menu(move |menu, _, cx| {
                let fit_table = table.clone();
                let reset_table = table.clone();
                let translations = cx.global::<Translations>();
                let fit_label = translations.text("editor-script-fit-column");
                let reset_label = translations.text("editor-script-reset-column-layout");
                menu.item(
                    PopupMenuItem::new(fit_label).on_click(move |_, window, cx| {
                        fit_table.update(cx, |table, cx| table.fit_col(col_ix, window, cx));
                    }),
                )
                .item(PopupMenuItem::new(reset_label).on_click(move |_, _, cx| {
                    reset_table.update(cx, |table, cx| {
                        table.delegate_mut().reset_column_layout();
                        table.refresh(cx);
                        table.scroll_to_col(0, cx);
                    });
                }))
            })
    }

    fn context_menu(
        &mut self,
        row_ix: usize,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        // The script owns its selection. Discard the table's transient row index
        // before any command can rearrange the rows.
        cx.defer_in(window, |table, _, cx| table.set_right_clicked_row(None, cx));
        self.row_menu(row_ix, menu, cx)
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let id = self.visible.get(row_ix).copied();
        let row = div().id(("script-row", row_ix)).on_mouse_down(
            MouseButton::Right,
            cx.listener(move |table, _, window, cx| {
                Self::prepare_row_menu(table, row_ix, id, window, cx);
            }),
        );
        let Some(id) = id else {
            return row;
        };
        let node = self.tree.get_node(id).expect("visible node exists");
        let has_children = self.filter.is_none() && node.has_children();
        let selection = cx.theme().tokens.table_active;
        row.when_some(node.payload().try_as_action_ref(), |row, action| {
            row.tooltip(DescriptionTooltip::action(action.definition()).builder())
        })
        .when(self.selected.contains(&id), |row| row.bg(selection))
        .when(self.filter.is_none(), |row| {
            row.when(self.can_drag_row(id), |row| register_row_drag(row, id, cx))
                .child(render_row_drop_targets(
                    &self.tree,
                    id,
                    row_ix + 1 == self.visible.len(),
                    window,
                    cx,
                ))
        })
        .on_click(cx.listener(move |table, event: &ClickEvent, window, cx| {
            table.focus_handle(cx).focus(window, cx);
            let modifiers = event.modifiers();
            let toggle = modifiers.secondary(cx);
            let rows = table.delegate_mut();
            // Committing a metadata edit on mouse down can remove a filtered row.
            if rows.visible.get(row_ix) != Some(&id) {
                cx.stop_propagation();
                return;
            }
            rows.select(row_ix, toggle, modifiers.shift);
            // GPUI counts a rapid sequence continuously, so toggle on each pair.
            let click_count = event.click_count();
            if click_count > 1
                && click_count.is_multiple_of(2)
                && !toggle
                && !modifiers.shift
                && has_children
                && rows.commit_metadata_edit(cx)
            {
                rows.toggle_collapsed(id);
            }
            cx.notify();
            cx.stop_propagation();
        }))
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|table, _, window, cx| {
                    Self::prepare_row_menu(table, 0, None, window, cx);
                }),
            )
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .flex_col()
            .gap_2()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(IconName::Inbox).size_12())
            .child(cx.global::<Translations>().text(if self.filter.is_some() {
                "editor-script-no-matches"
            } else {
                "editor-script-empty"
            }))
            .when(self.filter.is_none(), |empty| {
                empty.child(ActionDrop::register_root_area(
                    div().absolute().inset_0(),
                    Pixels::ZERO,
                    cx,
                ))
            })
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let id = self.visible[row_ix];
        let node = self.tree.get_node(id).expect("visible node exists");
        let disabled = self.tree.disabled_subtree_root(id).is_some();
        let cell = div().truncate().when(disabled, |cell| {
            cell.text_color(cx.theme().muted_foreground)
        });
        let column = self.columns[col_ix].0;
        match column {
            ScriptColumn::Label => cell
                .size_full()
                .flex()
                .items_center()
                .when(disabled, |cell| {
                    cell.gap_2()
                        .child(Icon::new(IconName::CircleSlash).size_4().flex_shrink_0())
                })
                .child(render_metadata_cell(
                    row_ix,
                    id,
                    MetadataField::Label,
                    node.label(),
                    self.metadata_editor.as_ref(),
                    cx,
                )),
            ScriptColumn::ActionType => {
                let name = column.text(&self.tree, id, cx.global::<Translations>());
                let icon = node.payload().try_as_action_ref().map_or_else(
                    || create_branch_icon(cx),
                    |action| create_action_icon(action.definition(), cx),
                );
                let mut cell = cell.flex().items_center();
                if self.filter.is_none() {
                    cell = cell.pl(tree_indent(node));
                    if node.children().is_empty() {
                        cell = cell.child(div().w(EXPAND_COLLAPSE_WIDTH).flex_shrink_0());
                    } else {
                        cell = cell.child(
                            div()
                                .id(("expand-collapse", row_ix))
                                .cursor_pointer()
                                .w(EXPAND_COLLAPSE_WIDTH)
                                .flex_shrink_0()
                                .child(if node.is_collapsed() { "▸" } else { "▾" })
                                .on_click(cx.listener(move |table, _, _, cx| {
                                    cx.stop_propagation();
                                    if table.delegate_mut().commit_metadata_edit(cx) {
                                        table.delegate_mut().toggle_collapsed(id);
                                    }
                                    cx.notify();
                                })),
                        );
                    }
                }
                cell.child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .gap_2()
                        .child(
                            icon.size_4()
                                .flex_shrink_0()
                                .when(disabled, |icon| icon.opacity(0.5)),
                        )
                        .child(div().min_w_0().truncate().child(name)),
                )
            }
            ScriptColumn::Summary => {
                cell.child(column.text(&self.tree, id, cx.global::<Translations>()))
            }
            ScriptColumn::Comment => cell.size_full().child(render_metadata_cell(
                row_ix,
                id,
                MetadataField::Comment,
                node.comment(),
                self.metadata_editor.as_ref(),
                cx,
            )),
        }
    }
}

fn tree_indent(node: &Node) -> Pixels {
    INDENT_PER_LEVEL * node.depth().saturating_sub(1) as f32
}

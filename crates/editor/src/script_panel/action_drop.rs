use std::cell::OnceCell;

use action_definition::{
    TranslationKey,
    actions::ActionDefinition,
    tree::{ActionTree, DropMode, Error, NodeId},
};
use fluent::FluentArgs;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, EntityId, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, table::TableState},
    div,
    prelude::FluentBuilder as _,
    px, relative,
};

use super::table::ActionRows;
use crate::{
    action_drag_preview::place_action_drag_preview, action_list::DraggedAction,
    translations::Translations,
};

const ROOT_DROP_EDGE: Pixels = px(8.);
const DROP_LINE_HEIGHT: Pixels = px(2.);
const MAX_PREVIEW_ACTIONS: usize = 3;

struct ScriptActionDrag {
    table: EntityId,
    actions: OnceCell<Vec<NodeId>>,
}

impl ScriptActionDrag {
    fn actions_from(&self, table: EntityId) -> Option<&[NodeId]> {
        if self.table != table {
            return None;
        }
        self.actions.get().map(Vec::as_slice)
    }
}

struct ScriptActionDragPreview {
    offset: Point<Pixels>,
    actions: Vec<(Icon, SharedString)>,
    remaining: usize,
}

impl Render for ScriptActionDragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let copying = window.modifiers().control;
        let more = (self.remaining > 0).then(|| {
            let mut args = FluentArgs::new();
            args.set("count", self.remaining);
            cx.global::<Translations>()
                .resolve_with_args(TranslationKey::new("editor-script-drag-more"), Some(&args))
                .map_or_else(|| format!("+{}", self.remaining).into(), SharedString::from)
        });
        let theme = cx.theme();
        let preview = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .max_w(px(280.))
                    .children(self.actions.iter().map(|(icon, name)| {
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon.clone().size_4().flex_shrink_0())
                            .child(div().min_w_0().truncate().child(name.clone()))
                    }))
                    .children(
                        more.map(|more| div().text_color(theme.muted_foreground).child(more)),
                    ),
            )
            .when(copying, |preview| {
                preview.child(Icon::new(IconName::Plus).size_4().flex_shrink_0())
            });
        place_action_drag_preview(preview, self.offset, copying)
    }
}

pub(super) fn register_row_drag(
    row: Stateful<Div>,
    id: NodeId,
    cx: &Context<TableState<ActionRows>>,
) -> Stateful<Div> {
    let table = cx.entity();
    row.on_drag(
        ScriptActionDrag {
            table: cx.entity_id(),
            actions: OnceCell::new(),
        },
        move |drag, offset, window, cx| {
            let sources = drag
                .actions
                .get_or_init(|| table.read(cx).delegate().drag_actions(id));
            let rows = table.read(cx).delegate();
            let actions = sources
                .iter()
                .take(MAX_PREVIEW_ACTIONS)
                .filter_map(|&id| rows.describe_dragged_action(id, cx))
                .collect();
            table.focus_handle(cx).focus(window, cx);
            cx.new(|_| ScriptActionDragPreview {
                offset,
                actions,
                remaining: sources.len().saturating_sub(MAX_PREVIEW_ACTIONS),
            })
        },
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ActionDrop {
    AppendToRoot,
    AppendToBranch(NodeId),
    Before(NodeId),
    After(NodeId),
}

impl ActionDrop {
    pub(super) const fn placement(self, tree: &ActionTree) -> (NodeId, DropMode) {
        match self {
            Self::AppendToRoot => (tree.root(), DropMode::AppendChild),
            Self::AppendToBranch(id) => (id, DropMode::AppendChild),
            Self::Before(id) => (id, DropMode::Before),
            Self::After(id) => (id, DropMode::After),
        }
    }

    pub(super) fn for_row(tree: &ActionTree, id: NodeId) -> (Self, Option<Self>) {
        let node = tree.get_node(id).expect("visible node exists");
        if node.is_branch() {
            return (Self::AppendToBranch(id), None);
        }
        let parent = tree
            .ancestors(id)
            .next()
            .expect("visible action has a parent");
        let parent = tree.get_node(parent).expect("action parent exists");
        let after = (parent.is_branch() && parent.children().last() == Some(&id))
            .then_some(Self::After(id));
        (Self::Before(id), after)
    }

    pub(super) fn accepts_existing(self, tree: &ActionTree, sources: &[NodeId]) -> bool {
        let (target, mode) = self.placement(tree);
        tree.can_drop(sources, target, mode)
            && (!matches!(self, Self::After(_)) || Self::for_row(tree, target).1 == Some(self))
    }

    fn drag_over_style(
        self,
        style: StyleRefinement,
        table: &Entity<TableState<ActionRows>>,
        cx: &mut App,
    ) -> StyleRefinement {
        if let Self::AppendToBranch(branch) = self
            && table
                .read(cx)
                .delegate()
                .can_expand_dragged_over_branch(branch)
        {
            // Apply the expansion after GPUI finishes painting the drop targets.
            let table = table.downgrade();
            cx.defer(move |cx| {
                if cx.has_active_drag() {
                    let _ = table.update(cx, |table, cx| {
                        if table.delegate_mut().expand_dragged_over_branch(branch) {
                            cx.notify();
                        }
                    });
                }
            });
        }
        let theme = cx.theme();
        match self {
            Self::AppendToBranch(_) | Self::AppendToRoot => style.opacity(1.),
            Self::Before(_) => style.border_t_2().border_color(theme.drag_border),
            Self::After(_) => style.border_b_2().border_color(theme.drag_border),
        }
    }

    pub(super) fn register_root_area(
        area: Div,
        line_top: Pixels,
        cx: &Context<TableState<ActionRows>>,
    ) -> Div {
        Self::AppendToRoot.register(
            area.opacity(0.).child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(line_top)
                    .h(DROP_LINE_HEIGHT)
                    .bg(cx.theme().drag_border),
            ),
            cx,
        )
    }

    pub(super) fn insert_action(
        self,
        definition: &ActionDefinition,
        table: &mut TableState<ActionRows>,
        window: &mut Window,
        cx: &mut Context<TableState<ActionRows>>,
    ) {
        match table.delegate_mut().insert_action(definition, self) {
            Ok(row) => {
                table.focus_handle(cx).focus(window, cx);
                table.scroll_to_row(row, cx);
            }
            Err(Error::DropNotAllowed) => {}
            Err(error) => eprintln!("Failed to insert action: {error}"),
        }
        cx.notify();
    }

    fn register(self, area: Div, cx: &Context<TableState<ActionRows>>) -> Div {
        let table = cx.entity();
        let table_id = cx.entity_id();
        let new_action_table = table.clone();
        area.drag_over::<DraggedAction>(move |style, _, _, cx| {
            self.drag_over_style(style, &new_action_table, cx)
        })
        .drag_over::<ScriptActionDrag>(move |style, drag, _, cx| {
            if drag
                .actions_from(table_id)
                .is_some_and(|sources| table.read(cx).delegate().accepts_action_drop(sources, self))
            {
                self.drag_over_style(style, &table, cx)
            } else {
                style
            }
        })
        .on_drop(
            cx.listener(move |table, action: &DraggedAction, window, cx| {
                if table.delegate_mut().commit_metadata_edit(cx) {
                    self.insert_action(action.definition, table, window, cx);
                } else {
                    cx.notify();
                }
            }),
        )
        .on_drop(
            cx.listener(move |table, drag: &ScriptActionDrag, window, cx| {
                let Some(sources) = drag.actions_from(table_id) else {
                    return;
                };
                let rows = table.delegate_mut();
                if rows.accepts_action_drop(sources, self) && rows.commit_metadata_edit(cx) {
                    match rows.drop_existing_actions(sources, self, window.modifiers().control) {
                        Ok(row) => {
                            table.focus_handle(cx).focus(window, cx);
                            table.scroll_to_row(row, cx);
                        }
                        Err(error) => eprintln!("Failed to drop script actions: {error}"),
                    }
                }
                cx.notify();
            }),
        )
    }
}

pub(super) fn render_row_drop_targets(
    tree: &ActionTree,
    id: NodeId,
    is_last_row: bool,
    window: &Window,
    cx: &Context<TableState<ActionRows>>,
) -> Div {
    let (main, after) = ActionDrop::for_row(tree, id);
    let split = relative(if after.is_some() { 0.5 } else { 1. });
    let bottom = if is_last_row {
        ROOT_DROP_EDGE
    } else {
        Pixels::ZERO
    };
    let main_area = div().absolute().top_0().w_full().h(split).when(
        matches!(main, ActionDrop::AppendToBranch(_)),
        |area| {
            // Extend only the highlight over the root drop edge, leaving its hit area intact.
            area.opacity(0.).child(
                div()
                    .absolute()
                    .inset_0()
                    .bottom(-bottom)
                    .bg(cx.theme().tokens.drop_target),
            )
        },
    );
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom(bottom)
                .child(main.register(main_area, cx))
                .when_some(after, |area, after| {
                    area.child(
                        after.register(div().absolute().bottom_0().w_full().h(relative(0.5)), cx),
                    )
                }),
        )
        .when(is_last_row, |area| {
            // The table clips this area to its viewport. Starting it inside the last
            // row also leaves a root drop target when the table is scrolled to its end.
            area.child(ActionDrop::register_root_area(
                div()
                    .absolute()
                    .top(relative(1.))
                    .mt(-ROOT_DROP_EDGE)
                    .w_full()
                    .h(window.viewport_size().height),
                ROOT_DROP_EDGE - DROP_LINE_HEIGHT / 2.,
                cx,
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_panel::sample::build_sample_tree;

    #[test]
    fn offers_after_only_for_the_last_action_of_a_branch() {
        let mut tree = build_sample_tree().unwrap();
        let rows = tree.visible_rows();
        let [prompt, yes, click, .., scroll] = rows.as_slice() else {
            panic!("unexpected sample rows");
        };
        assert_eq!(
            ActionDrop::for_row(&tree, *prompt),
            (ActionDrop::Before(*prompt), None)
        );
        assert_eq!(
            ActionDrop::for_row(&tree, *yes),
            (ActionDrop::AppendToBranch(*yes), None)
        );
        assert_eq!(
            ActionDrop::for_row(&tree, *scroll),
            (ActionDrop::Before(*scroll), None)
        );
        assert_eq!(
            ActionDrop::for_row(&tree, *click),
            (ActionDrop::Before(*click), Some(ActionDrop::After(*click)))
        );

        let definition = tree.definition(*scroll).unwrap().unwrap();
        let last = tree.append_new_action(definition, *yes).unwrap();
        assert_eq!(
            ActionDrop::for_row(&tree, *click),
            (ActionDrop::Before(*click), None)
        );
        assert_eq!(
            ActionDrop::for_row(&tree, last),
            (ActionDrop::Before(last), Some(ActionDrop::After(last)))
        );
    }
}

use action_definition::tree::{Error, NodeId};
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, WindowBounds, WindowOptions, component::table, div, point, px, size,
    test::TestWindowExt as _,
};

use super::{ActionRows, HistoryEdit};
use crate::{
    action_list::{ActionListPanel, search_actions},
    script_panel::{ScriptPanel, action_drop::ActionDrop, sample::build_sample_tree},
    settings::ScriptColumnLayout,
    translations::Translations,
};

#[test]
fn enabled_commands_preserve_selection_and_skip_redundant_edits() {
    use crate::script_panel::EnabledCommand::{All, InvertSelection, Selection};
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let ids = rows.visible.clone();
    let (parent, branch, child, sibling) = (ids[0], ids[1], ids[2], ids[5]);
    rows.select(2, false, false);
    rows.change_enabled(Selection(false));
    rows.select(5, true, false);
    let selected = rows.selected.clone();
    rows.change_enabled(InvertSelection);
    assert!(rows.tree.get_node(child).unwrap().is_enabled());
    assert!(!rows.tree.get_node(sibling).unwrap().is_enabled());
    assert_eq!(rows.selected, selected);
    rows.change_enabled(Selection(true));
    assert!(!rows.can_change_enabled(Selection(true)));
    rows.change_enabled(Selection(true));
    assert_eq!(rows.revision(), 3);
    rows.toggle_collapsed(parent);
    rows.clear_selection();
    assert!(!rows.can_change_enabled(InvertSelection));
    rows.change_enabled(All(false));
    assert!(rows.tree.get_node(rows.tree.root()).unwrap().is_enabled());
    assert!(
        ids.iter()
            .all(|&id| !rows.tree.get_node(id).unwrap().is_enabled())
    );
    assert!(!rows.tree.get_node(branch).unwrap().is_enabled());
    assert!(rows.restore_history(false));
    assert!(
        ids.iter()
            .all(|&id| rows.tree.get_node(id).unwrap().is_enabled())
    );
    assert!(rows.restore_history(true));
    rows.change_enabled(All(true));
    assert!(!rows.can_change_enabled(All(true)));
}

struct BranchDragFixture {
    actions: Entity<ActionListPanel>,
    script: Entity<ScriptPanel>,
}

impl Render for BranchDragFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .size_full()
            .child(
                div()
                    .w(px(200.))
                    .h_full()
                    .flex_shrink_0()
                    .child(self.actions.clone()),
            )
            .child(div().flex_1().min_w_0().h_full().child(self.script.clone()))
    }
}

fn branch_drag_fixture(
    cx: &TestAppContext,
) -> (
    Entity<table::TableState<ActionRows>>,
    NodeId,
    VisualTestContext,
) {
    let (window, table, branch) = cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(Translations::load(Some("en-US")).unwrap());
        let (window, fixture) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1000.), px(700.)),
                    cx,
                ))),
                ..WindowOptions::default()
            },
            cx,
            |window, cx| {
                let actions = cx.new(|cx| ActionListPanel::new(window, cx));
                let script = cx
                    .new(|cx| ScriptPanel::new(window, cx, build_sample_tree().unwrap(), &[], 10));
                cx.new(|_| BranchDragFixture { actions, script })
            },
        )
        .unwrap();
        let table = fixture.read(cx).script.read(cx).table.clone();
        let branch = table.update(cx, |table, cx| {
            let rows = table.delegate_mut();
            let branch = rows.visible[1];
            rows.toggle_collapsed(branch);
            cx.notify();
            branch
        });
        (window, table, branch)
    });
    let mut cx = VisualTestContext::from_window(window, cx);
    search_actions(&mut cx, "click");
    (table, branch, cx)
}

fn move_drag(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
}

fn start_drag(cx: &mut VisualTestContext, source: Point<Pixels>, target: Point<Pixels>) {
    cx.simulate_mouse_move(source, None, Modifiers::default());
    cx.simulate_mouse_down(source, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.render_frame(cx));
    move_drag(cx, target);
    assert!(cx.cx.read(|cx| cx.has_active_drag()));
}

fn branch_is_collapsed(
    cx: &VisualTestContext,
    table: &Entity<table::TableState<ActionRows>>,
    branch: NodeId,
) -> bool {
    cx.cx.read(|cx| {
        table
            .read(cx)
            .delegate()
            .tree
            .get_node(branch)
            .unwrap()
            .is_collapsed()
    })
}

#[gpui_kit::test]
fn last_branch_highlights_the_whole_row_but_keeps_the_root_drop_edge(cx: &TestAppContext) {
    use gpui_kit::component::ActiveTheme as _;

    let (table, _, mut cx) = branch_drag_fixture(cx);
    // Remove the trailing Scroll so the last visible row is the empty Cancel branch.
    let (index, branch) = table.update(&mut cx, |table, cx| {
        let rows = table.delegate_mut();
        rows.select(rows.visible.len() - 1, false, false);
        assert!(rows.delete_selected_actions());
        cx.notify();
        (rows.visible.len() - 1, *rows.visible.last().unwrap())
    });
    let (source, row) = cx.update(|window, cx| {
        window.render_frame(cx);
        (
            window.find("click").bounds().center(),
            window.find(("script-row", index)).bounds(),
        )
    });
    let edge = point(row.center().x, row.bottom() - px(4.));
    start_drag(&mut cx, source, row.center());
    cx.update(|window, cx| {
        let scale = window.scale_factor();
        assert!(window.painted_quads().iter().any(|quad| {
            quad.background == cx.theme().tokens.drop_target.into()
                && quad.bounds.contains(&row.center().scale(scale))
                && quad.bounds.contains(&edge.scale(scale))
                && quad.content_mask.bounds.contains(&edge.scale(scale))
        }));
    });

    move_drag(&mut cx, edge);
    cx.update(|window, cx| {
        let quads = window.painted_quads();
        assert!(
            !quads
                .iter()
                .any(|quad| quad.background == cx.theme().tokens.drop_target.into())
        );
        assert!(
            quads
                .iter()
                .any(|quad| quad.background == cx.theme().drag_border.into())
        );
    });
    cx.simulate_mouse_up(edge, MouseButton::Left, Modifiers::default());
    table.update(&mut cx, |table, cx| {
        let rows = table.delegate_mut();
        assert_eq!(
            rows.tree
                .get_node(rows.tree.root())
                .unwrap()
                .children()
                .len(),
            2
        );
        assert!(!rows.tree.get_node(branch).unwrap().has_children());
        assert!(rows.restore_history(false));
        cx.notify();
    });
    start_drag(&mut cx, source, row.center());
    cx.simulate_mouse_up(row.center(), MouseButton::Left, Modifiers::default());
    cx.cx.read(|cx| {
        let tree = &table.read(cx).delegate().tree;
        assert_eq!(tree.get_node(tree.root()).unwrap().children().len(), 1);
        assert_eq!(tree.get_node(branch).unwrap().children().len(), 1);
    });
}

#[gpui_kit::test]
fn drag_hover_immediately_expands_a_branch_for_new_and_existing_actions(cx: &TestAppContext) {
    let (table, branch, mut cx) = branch_drag_fixture(cx);
    let (catalog_action, target) = cx.update(|window, _| {
        (
            window.find("click").bounds().center(),
            window.find(("script-row", 1_usize)).bounds().center(),
        )
    });
    let original_child = cx.cx.read(|cx| {
        table
            .read(cx)
            .delegate()
            .tree
            .get_node(branch)
            .unwrap()
            .children()[0]
    });

    start_drag(&mut cx, catalog_action, target);
    assert!(!branch_is_collapsed(&cx, &table, branch));
    cx.cx.read(|cx| {
        assert!(cx.has_active_drag());
        assert!(!table.read(cx).delegate().can_undo());
    });

    let child_drop = cx.update(|window, cx| {
        window.render_frame(cx);
        let bounds = window.find(("script-row", 2_usize)).bounds();
        point(bounds.center().x, bounds.top() + px(4.))
    });
    move_drag(&mut cx, child_drop);
    cx.simulate_mouse_up(child_drop, MouseButton::Left, Modifiers::default());
    let (scroll, existing) = cx.update(|window, cx| {
        let (scroll, index) = table.update(cx, |table, cx| {
            let rows = table.delegate_mut();
            let children = rows.tree.get_node(branch).unwrap().children();
            assert_eq!(children.len(), 2);
            assert_eq!(children[1], original_child);
            let scroll = *rows.visible.last().unwrap();
            rows.toggle_collapsed(branch);
            cx.notify();
            (scroll, rows.visible.len() - 1)
        });
        window.render_frame(cx);
        (scroll, window.find(("script-row", index)).bounds().center())
    });

    start_drag(&mut cx, existing, target);
    assert!(!branch_is_collapsed(&cx, &table, branch));
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    cx.cx.read(|cx| {
        let rows = table.read(cx).delegate();
        assert_eq!(
            rows.tree.get_node(branch).unwrap().children().last(),
            Some(&scroll)
        );
    });
}

#[gpui_kit::test]
fn drag_hover_skips_invalid_targets_and_keeps_revealed_branches_open(cx: &TestAppContext) {
    let (table, branch, mut cx) = branch_drag_fixture(cx);
    let (ancestor, target, existing) = cx.update(|window, _| {
        let row = |index: usize| window.find(("script-row", index)).bounds().center();
        (row(0), row(1), row(4))
    });

    // The branch belongs to the dragged action, so this is an invalid target.
    start_drag(&mut cx, ancestor, target);
    assert!(branch_is_collapsed(&cx, &table, branch));
    cx.update(|window, cx| window.press("escape", cx));
    assert!(!cx.cx.read(|cx| cx.has_active_drag()));

    start_drag(&mut cx, existing, ancestor);
    assert!(branch_is_collapsed(&cx, &table, branch));
    move_drag(&mut cx, target);
    assert!(!branch_is_collapsed(&cx, &table, branch));
    let outside = point(px(100.), target.y);
    move_drag(&mut cx, outside);
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    assert!(!branch_is_collapsed(&cx, &table, branch));
    assert!(!cx.cx.read(|cx| table.read(cx).delegate().can_undo()));
}

#[test]
fn undo_restores_deleted_subtrees_and_redo_removes_them_together() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let original = rows.visible.clone();
    let prompt = original[0];
    let scroll = original[5];
    rows.selected = [prompt, scroll].into();

    assert!(rows.delete_selected_actions());
    assert!(rows.visible.is_empty());
    assert_eq!(rows.history_edit(false), Some(HistoryEdit::Delete(2)));
    assert!(rows.restore_history(false));
    assert_eq!(rows.visible, original);
    assert_eq!(rows.tree.node_by_label("click_target"), Some(original[2]));
    assert!(!rows.can_undo());
    assert_eq!(rows.history_edit(true), Some(HistoryEdit::Delete(2)));

    rows.select(2, false, false);
    assert!(rows.restore_history(true));
    assert!(rows.visible.is_empty());
    assert!(rows.selected.is_empty());
    assert!(rows.anchor.is_none());
    assert!(!rows.can_redo());
}

#[test]
fn no_op_move_preserves_redo_and_restoring_keeps_expansion_state() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let prompt = rows.visible[0];
    let scroll = rows.visible[5];
    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    let inserted = rows
        .insert_action(definition, ActionDrop::AppendToRoot)
        .unwrap();
    let inserted = rows.visible[inserted];
    rows.toggle_collapsed(prompt);

    assert!(rows.restore_history(false));
    assert_eq!(rows.visible, [prompt, scroll]);
    rows.drop_existing_actions(&[prompt], ActionDrop::Before(scroll), false)
        .unwrap();
    assert!(!rows.can_undo());
    assert_eq!(rows.history_edit(true), Some(HistoryEdit::Insert));
    assert!(rows.restore_history(true));
    assert_eq!(rows.visible, [prompt, scroll, inserted]);

    assert!(rows.restore_history(false));
    rows.drop_existing_actions(&[scroll], ActionDrop::Before(prompt), false)
        .unwrap();
    assert!(!rows.can_redo());
    assert!(rows.restore_history(false));
    assert_eq!(rows.visible, [prompt, scroll]);
}

#[test]
fn limits_snapshots_and_can_disable_history_without_disabling_edits() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let scroll = rows.visible[5];
    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    rows.set_undo_history_limit(2);
    for _ in 0..3 {
        rows.insert_action(definition, ActionDrop::AppendToRoot)
            .unwrap();
    }

    assert!(rows.restore_history(false));
    assert!(rows.restore_history(false));
    assert!(!rows.can_undo());
    assert_eq!(rows.visible.len(), 7);
    rows.set_undo_history_limit(1);
    assert!(rows.restore_history(true));
    assert!(!rows.can_redo());
    assert_eq!(rows.visible.len(), 8);

    rows.set_undo_history_limit(0);
    rows.insert_action(definition, ActionDrop::AppendToRoot)
        .unwrap();
    assert_eq!(rows.visible.len(), 9);
    assert!(!rows.can_undo());
    assert!(!rows.can_redo());
}

#[test]
fn deletes_only_action_selections_and_removes_selected_subtrees_once() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let (prompt, yes, click, scroll) = (
        rows.visible[0],
        rows.visible[1],
        rows.visible[2],
        rows.visible[5],
    );
    let original = rows.visible.clone();

    assert!(!rows.can_delete_selected_actions());
    assert!(!rows.delete_selected_actions());
    for selected in [[yes].into(), [yes, click].into()] {
        rows.selected = selected;
        assert!(!rows.can_delete_selected_actions());
        assert!(!rows.delete_selected_actions());
        assert_eq!(rows.visible, original);
    }

    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    let survivor = rows
        .tree
        .append_new_action(definition, rows.tree.root())
        .unwrap();
    rows.visible = rows.tree.visible_rows();
    rows.selected = [prompt, click, scroll].into();
    rows.anchor = Some(click);
    assert!(rows.can_delete_selected_actions());
    assert!(rows.delete_selected_actions());
    assert_eq!(rows.visible, [survivor]);
    assert_eq!(rows.history_edit(false), Some(HistoryEdit::Delete(2)));
    assert!(rows.tree.node_by_label("click_target").is_none());
    assert_eq!(rows.selected, [survivor].into());
    assert_eq!(rows.anchor, Some(survivor));
    assert!(rows.can_delete_selected_actions());
}

#[test]
fn delete_selects_the_first_surviving_action_in_the_gap() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let scroll = rows.visible[5];
    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    let last = rows
        .tree
        .append_new_action(definition, rows.tree.root())
        .unwrap();
    rows.rebuild_rows();
    rows.select(0, false, false);
    rows.select(6, true, false);
    assert_eq!(rows.anchor, Some(last));

    assert!(rows.delete_selected_actions());
    assert_eq!(rows.selected, [scroll].into());
    assert_eq!(rows.anchor, Some(scroll));
    assert!(rows.delete_selected_actions());
    assert!(rows.selected.is_empty());
    assert!(rows.anchor.is_none());
}

#[test]
fn moves_selected_actions_one_step_and_keeps_subtrees_and_selection() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let [prompt, yes, click, no, cancel, scroll] = rows.visible.clone().try_into().unwrap();
    let root = rows.tree.root();
    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    let last = rows.tree.append_new_action(definition, root).unwrap();
    let next_click = rows.tree.append_new_action(definition, yes).unwrap();
    rows.visible = rows.tree.visible_rows();

    assert!(!rows.can_move_selected_actions(false));
    rows.selected = [yes].into();
    assert!(!rows.can_move_selected_actions(true));
    assert_eq!(rows.move_selected_actions(true), None);

    rows.selected = [prompt, click, scroll].into();
    rows.anchor = Some(click);
    assert!(!rows.can_move_selected_actions(false));
    assert!(rows.can_move_selected_actions(true));
    assert_eq!(rows.move_selected_actions(true), Some(3));
    assert_eq!(rows.history_edit(false), Some(HistoryEdit::Move(2)));
    assert_eq!(
        rows.visible,
        [last, prompt, yes, click, next_click, no, cancel, scroll]
    );
    assert_eq!(rows.selected, [prompt, click, scroll].into());
    assert!(!rows.can_move_selected_actions(true));
    assert_eq!(rows.move_selected_actions(false), Some(2));
    assert_eq!(
        rows.visible,
        [prompt, yes, click, next_click, no, cancel, scroll, last]
    );

    rows.selected = [click, last].into();
    assert!(rows.can_move_selected_actions(true));
    assert_eq!(rows.move_selected_actions(true), Some(3));
    assert_eq!(rows.history_edit(false), Some(HistoryEdit::Move(1)));
    assert_eq!(
        rows.visible,
        [prompt, yes, next_click, click, no, cancel, scroll, last]
    );
}

#[test]
fn moves_in_both_directions_through_branches_and_back_to_the_root() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let [prompt, yes, click, no, cancel, scroll] = rows.visible.clone().try_into().unwrap();
    let root = rows.tree.root();
    let positions = [
        (root, [scroll, prompt, yes, click, no, cancel]),
        (yes, [prompt, yes, scroll, click, no, cancel]),
        (yes, [prompt, yes, click, scroll, no, cancel]),
        (no, [prompt, yes, click, no, scroll, cancel]),
        (cancel, [prompt, yes, click, no, cancel, scroll]),
        (root, [prompt, yes, click, no, cancel, scroll]),
    ];
    rows.selected = [scroll].into();
    rows.anchor = Some(scroll);

    assert!(!rows.can_move_selected_actions(true));
    for (&(parent, visible), down) in positions[..positions.len() - 1]
        .iter()
        .rev()
        .map(|position| (position, false))
        .chain(positions[1..].iter().map(|position| (position, true)))
    {
        assert!(rows.can_move_selected_actions(down));
        let row = rows.move_selected_actions(down).unwrap();
        assert_eq!(rows.visible, visible);
        assert_eq!(visible[row], scroll);
        assert_eq!(rows.tree.ancestors(scroll).next(), Some(parent));
        let depth = rows.tree.get_node(parent).unwrap().depth() + 1;
        assert_eq!(rows.tree.get_node(scroll).unwrap().depth(), depth);
        assert_eq!(rows.selected, [scroll].into());
    }
    assert!(!rows.can_move_selected_actions(true));
}

#[test]
fn moving_skips_collapsed_actions_and_branches() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let [prompt, yes, click, no, cancel, scroll] = rows.visible.clone().try_into().unwrap();
    rows.selected = [scroll].into();

    rows.toggle_collapsed(prompt);
    assert_eq!(rows.move_selected_actions(false), Some(0));
    assert_eq!(rows.visible, [scroll, prompt]);
    assert_eq!(rows.move_selected_actions(true), Some(1));
    assert_eq!(rows.visible, [prompt, scroll]);

    rows.toggle_collapsed(prompt);
    rows.toggle_collapsed(yes);
    assert!(rows.move_selected_actions(false).is_some());
    assert_eq!(rows.tree.ancestors(scroll).next(), Some(cancel));
    assert!(rows.move_selected_actions(false).is_some());
    assert_eq!(rows.tree.ancestors(scroll).next(), Some(no));
    assert_eq!(rows.move_selected_actions(false), Some(0));
    assert_eq!(rows.visible, [scroll, prompt, yes, no, cancel]);
    assert!(!rows.can_move_selected_actions(false));
    assert_eq!(rows.tree.ancestors(click).next(), Some(yes));
}

#[test]
fn groups_dragged_actions_and_branch_children_in_tree_order() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let (prompt, yes, click, no, cancel, scroll) = (
        rows.visible[0],
        rows.visible[1],
        rows.visible[2],
        rows.visible[3],
        rows.visible[4],
        rows.visible[5],
    );
    rows.selected = [scroll, click, prompt].into();
    assert_eq!(rows.drag_actions(click), [prompt, scroll]);
    assert_eq!(rows.drag_actions(yes), [click]);
    assert!(!rows.can_drag_row(cancel));
    assert!(rows.drag_actions(cancel).is_empty());

    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    let no_child = rows.tree.append_new_action(definition, no).unwrap();
    rows.toggle_collapsed(yes);
    rows.selected = [no, cancel, yes].into();
    assert!(rows.can_drag_row(cancel));
    assert_eq!(rows.drag_actions(cancel), [click, no_child]);
    assert!(!rows.visible.contains(&click));
}

#[test]
fn moves_in_tree_order_and_copies_with_unique_labels() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let (yes, click, no, scroll) = (
        rows.visible[1],
        rows.visible[2],
        rows.visible[3],
        rows.visible[5],
    );
    rows.selected = [scroll, click].into();
    let sources = rows.drag_actions(scroll);
    rows.toggle_collapsed(no);
    rows.drop_existing_actions(&sources, ActionDrop::AppendToBranch(no), false)
        .unwrap();
    assert!(rows.tree.get_node(yes).unwrap().children().is_empty());
    assert_eq!(rows.tree.get_node(no).unwrap().children(), [click, scroll]);
    assert!(!rows.tree.get_node(no).unwrap().is_collapsed());
    assert_eq!(rows.selected, [click, scroll].into());

    let row = rows
        .drop_existing_actions(&[click], ActionDrop::After(scroll), true)
        .unwrap();
    let copy = rows.visible[row];
    assert_ne!(copy, click);
    assert_eq!(
        rows.tree.get_node(no).unwrap().children(),
        [click, scroll, copy]
    );
    assert_eq!(rows.selected, [copy].into());
    assert_eq!(rows.tree.node_by_label("click_target"), Some(click));
    assert_eq!(rows.tree.node_by_label("click_target_copy"), Some(copy));
    assert_eq!(
        rows.tree.get_node(copy).unwrap().comment(),
        Some("Confirm the selection")
    );
}

#[test]
fn rejects_self_descendant_and_stale_after_targets_for_move_and_copy() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let (prompt, yes, click, scroll) = (
        rows.visible[0],
        rows.visible[1],
        rows.visible[2],
        rows.visible[5],
    );
    let definition = rows.tree.definition(scroll).unwrap().unwrap();
    rows.tree.append_new_action(definition, yes).unwrap();
    let original = rows.tree.rows().to_vec();
    rows.selected = [prompt].into();
    for copy in [false, true] {
        for (source, target) in [
            (prompt, ActionDrop::Before(prompt)),
            (prompt, ActionDrop::AppendToBranch(yes)),
            (prompt, ActionDrop::Before(click)),
            (scroll, ActionDrop::After(click)),
        ] {
            assert!(matches!(
                rows.drop_existing_actions(&[source], target, copy),
                Err(Error::DropNotAllowed)
            ));
        }
    }
    assert_eq!(rows.tree.rows(), original);
    assert_eq!(rows.selected, [prompt].into());
}

#[test]
fn inserts_dropped_actions_at_the_requested_positions() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let root = rows.tree.root();
    let prompt = rows.visible[0];
    let yes = rows.visible[1];
    let click = rows.visible[2];
    let scroll = *rows.visible.last().unwrap();
    let definition = rows.tree.definition(scroll).unwrap().unwrap();

    for (target, parent, index) in [
        (ActionDrop::AppendToRoot, root, 2),
        (ActionDrop::Before(click), yes, 0),
        (ActionDrop::After(click), yes, 2),
        (ActionDrop::AppendToBranch(yes), yes, 3),
    ] {
        if target == ActionDrop::AppendToBranch(yes) {
            rows.toggle_collapsed(yes);
        }
        let row = rows.insert_action(definition, target).unwrap();
        let inserted = rows.visible[row];
        assert_eq!(
            rows.tree.get_node(parent).unwrap().children()[index],
            inserted
        );
        assert_eq!(
            rows.tree.definition(inserted).unwrap().unwrap().id,
            definition.id
        );
        assert_eq!(rows.selected, [inserted].into());
    }
    assert_eq!(rows.tree.get_node(root).unwrap().children()[0], prompt);
    assert!(!rows.tree.get_node(yes).unwrap().is_collapsed());
}

#[test]
fn rightmost_column_fills_available_width_without_saving_it() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    rows.column_area_width = px(1000.);
    assert_eq!(rows.displayed_column_width(3), px(450.));

    rows.update_column_widths(&[px(150.), px(200.), px(230.), px(450.)]);
    assert_eq!(rows.displayed_column_width(3), px(420.));
    assert_eq!(rows.collect_column_layout()[3].width, 200.);

    rows.columns.rotate_right(1);
    assert_eq!(rows.displayed_column_width(0), px(200.));
    assert_eq!(rows.displayed_column_width(3), px(450.));

    rows.column_area_width = px(600.);
    assert_eq!(rows.displayed_column_width(3), px(230.));
    rows.update_column_widths(&[px(200.), px(150.), px(200.), px(280.)]);
    assert_eq!(rows.collect_column_layout()[3].width, 280.);
}

#[test]
fn restores_columns_by_key_and_fills_missing_defaults() {
    let saved = [
        ScriptColumnLayout {
            key: "editor-script-parameters".into(),
            width: 260.,
        },
        ScriptColumnLayout {
            key: "editor-script-comment".into(),
            width: 280.,
        },
        ScriptColumnLayout {
            key: "unknown-column".into(),
            width: 50.,
        },
        ScriptColumnLayout {
            key: "editor-script-comment".into(),
            width: 100.,
        },
        ScriptColumnLayout {
            key: "editor-script-label".into(),
            width: f32::NAN,
        },
    ];
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &saved);
    let layout = rows.collect_column_layout();
    let columns: Vec<_> = layout
        .iter()
        .map(|column| (column.key.as_str(), px(column.width)))
        .collect();
    assert_eq!(
        columns,
        [
            ("editor-script-parameters", px(260.)),
            ("editor-script-comment", px(280.)),
            ("editor-script-label", px(120.)),
            ("editor-script-type", px(200.)),
        ]
    );

    rows.update_column_widths(&[px(320.), px(130.), px(200.), px(230.)]);
    let layout = rows.collect_column_layout();
    let mut restored = ActionRows::new(build_sample_tree().unwrap(), &layout);
    let widths: Vec<_> = restored.columns.iter().map(|(_, width)| *width).collect();
    assert_eq!(widths, [px(320.), px(130.), px(200.), px(230.)]);

    restored.reset_column_layout();
    let layout = restored.collect_column_layout();
    let columns: Vec<_> = layout
        .iter()
        .map(|column| (column.key.as_str(), px(column.width)))
        .collect();
    assert_eq!(
        columns,
        [
            ("editor-script-label", px(120.)),
            ("editor-script-type", px(200.)),
            ("editor-script-parameters", px(230.)),
            ("editor-script-comment", px(200.)),
        ]
    );
}

#[test]
fn displays_the_summary_column_using_the_saved_key() {
    use super::columns::ScriptColumn;
    use crate::translations::Translations;

    let rows = ActionRows::new(build_sample_tree().unwrap(), &[]);

    for (locale, title, preview) in [
        ("en-US", "Summary", "Left · At (320, 180)"),
        ("fr-FR", "Résumé", "Gauche · En (320, 180)"),
    ] {
        let translations = Translations::load(Some(locale)).unwrap();
        let column = ScriptColumn::Summary;
        assert_eq!(translations.text(column.properties().0), title);
        assert_eq!(
            column
                .text(&rows.tree, rows.visible[2], &translations)
                .replace(['\u{2068}', '\u{2069}'], ""),
            preview
        );
        assert!(
            column
                .text(&rows.tree, rows.visible[1], &translations)
                .is_empty()
        );
    }
}

#[test]
fn navigate_and_expand_or_collapse_active_row() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let expanded = rows.visible.clone();

    assert_eq!(rows.select_adjacent(true), Some(0));
    rows.set_active_row_collapsed(true);
    rows.set_active_row_collapsed(true);
    assert_eq!(rows.visible, [expanded[0], expanded[5]]);

    rows.set_active_row_collapsed(false);
    assert_eq!(rows.visible, expanded);
    assert_eq!(rows.select_adjacent(true), Some(1));
    assert_eq!(rows.select_adjacent(false), Some(0));
}

#[test]
fn bulk_selection_uses_visible_rows_of_the_selected_kind() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let ids = rows.visible.clone();

    rows.select_all();
    assert_eq!(rows.selected, [ids[0], ids[2], ids[5]].into());
    rows.clear_selection();
    assert!(rows.selected.is_empty());
    assert!(rows.anchor.is_none());

    rows.select(1, false, false);
    rows.invert_selection();
    assert_eq!(rows.selected, [ids[3], ids[4]].into());
    rows.select_all();
    assert_eq!(rows.selected, [ids[1], ids[3], ids[4]].into());

    rows.clear_selection();
    rows.toggle_collapsed(ids[1]);
    rows.invert_selection();
    assert_eq!(rows.selected, [ids[0], ids[5]].into());
}

#[test]
fn modified_clicks_keep_selection_to_one_kind() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let [message_box, yes, click, no, cancel, scroll] = rows.visible.as_slice() else {
        panic!("unexpected sample rows");
    };
    let (message_box, yes, click, no, cancel, scroll) =
        (*message_box, *yes, *click, *no, *cancel, *scroll);

    rows.select(1, false, false);
    rows.select(2, true, false);
    assert_eq!(rows.selected, [yes].into());

    rows.select(4, false, true);
    assert_eq!(rows.selected, [yes, no, cancel].into());

    rows.select(0, false, false);
    rows.select(5, false, true);
    assert_eq!(rows.selected, [message_box, click, scroll].into());

    rows.select(2, true, false);
    assert_eq!(rows.selected, [message_box, scroll].into());
    rows.select(2, true, false);
    rows.toggle_collapsed(yes);
    assert_eq!(rows.selected, [message_box, scroll].into());
    assert!(!rows.visible.contains(&click));
}

#[test]
fn revisions_survive_undo_and_distinguish_new_edits_without_history() {
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let start = rows.revision();
    let prompt = rows.visible[0];
    let scroll = rows.visible[5];
    rows.toggle_collapsed(prompt);
    rows.select(1, false, false);
    assert_eq!(rows.revision(), start);
    assert!(rows.delete_selected_actions());
    let saved = rows.revision();
    assert_ne!(saved, start);
    assert!(rows.restore_history(false));
    assert_eq!(rows.revision(), start);
    assert!(rows.restore_history(true));
    assert_eq!(rows.revision(), saved);
    assert!(rows.restore_history(false));
    rows.drop_existing_actions(&[scroll], ActionDrop::Before(prompt), false)
        .unwrap();
    let branch = rows.revision();
    assert_ne!(branch, saved);
    assert!(!rows.can_redo());
    rows.set_undo_history_limit(0);
    rows.select(0, false, false);
    assert!(rows.delete_selected_actions());
    assert_ne!(rows.revision(), branch);
    assert!(!rows.can_undo());
}

#[test]
fn filter_matches_full_metadata_and_localized_columns_in_script_order() {
    use super::FilterScope::{ActionName, Comment, Everything, Label, Summary};
    let en = Translations::load(Some("en-US")).unwrap();
    let fr = Translations::load(Some("fr-FR")).unwrap();
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let prompt = rows.visible[0];
    let yes = rows.visible[1];
    let click = rows.visible[2];
    let scroll = *rows.visible.last().unwrap();
    rows.tree.set_node_label(yes, "click_branch").unwrap();
    rows.tree
        .set_node_comment(yes, "First line\nHidden text")
        .unwrap();
    rows.toggle_collapsed(prompt);
    let original = rows.visible.clone();
    for (scope, query, expected) in [
        (Everything, "  cLicK  ", vec![prompt, yes, click]),
        (Everything, "320, 180", vec![click]),
        (Label, "CLICK_", vec![yes, click]),
        (Label, "target", vec![click]),
        (ActionName, "click", vec![click]),
        (ActionName, "yes", vec![yes]),
        (Comment, "hidden TEXT", vec![yes]),
        (Comment, "confirm", vec![click]),
        (Summary, "Left · At (320, 180)", vec![click]),
        (Summary, "yes", vec![]),
        (Summary, "Gauche · En (320, 180)", vec![]),
    ] {
        rows.set_filter(query, scope, &en);
        assert_eq!(rows.visible, expected, "{scope:?} {query}");
    }
    rows.update_filter_locale(&fr);
    assert_eq!(rows.visible, [click]);
    rows.set_filter("OUI", ActionName, &fr);
    assert_eq!(rows.visible, [yes]);
    rows.set_filter("DÉFILER", ActionName, &fr);
    assert_eq!(rows.visible, [scroll]);
    rows.set_filter("   ", ActionName, &fr);
    assert_eq!(rows.visible, original);
    assert!(rows.tree.get_node(prompt).unwrap().is_collapsed());
    assert_eq!(rows.revision(), 0);
    assert!(!rows.can_undo());
}

#[test]
fn filter_restricts_selection_and_blocks_structural_edits() {
    use super::FilterScope;
    let en = Translations::load(Some("en-US")).unwrap();
    let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
    let original = rows.visible.clone();
    let prompt = original[0];
    let click = original[2];
    let scroll = *original.last().unwrap();
    let definition = rows.tree.definition(click).unwrap().unwrap();
    rows.select(original.len() - 1, false, false);
    rows.set_filter("click", FilterScope::Everything, &en);
    assert!(rows.selected.is_empty());
    assert!(rows.anchor.is_none());
    rows.select_all();
    assert_eq!(rows.selected, [prompt, click].into());
    rows.select(0, false, false);
    rows.set_active_row_collapsed(true);
    assert!(!rows.tree.get_node(prompt).unwrap().is_collapsed());
    assert!(!rows.can_delete_selected_actions());
    assert!(!rows.delete_selected_actions());
    assert!(!rows.can_move_selected_actions(true));
    assert_eq!(rows.move_selected_actions(true), None);
    let target = ActionDrop::AppendToRoot;
    assert!(!rows.accepts_action_drop(&[click], target));
    assert!(rows.drop_existing_actions(&[click], target, true).is_err());
    assert!(rows.insert_action(definition, target).is_err());
    rows.set_filter("nothingmatches", FilterScope::Everything, &en);
    assert!(rows.insert_action(definition, target).is_err());
    assert_eq!(rows.select_adjacent(true), None);
    rows.set_filter("", FilterScope::Everything, &en);
    assert_eq!(rows.visible, original);
    assert!(!rows.can_undo());
    assert!(!rows.selected.contains(&scroll));
}

#[gpui_kit::test]
fn filter_reveals_nested_result_without_changing_collapse_until_enter(cx: &TestAppContext) {
    let (table, branch, mut cx) = branch_drag_fixture(cx);
    let click = cx.cx.read(|cx| {
        table
            .read(cx)
            .delegate()
            .tree
            .node_by_label("click_target")
            .unwrap()
    });
    cx.update(|window, cx| {
        window.click("script-filter", cx);
        window.input("click_target", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(table.read(cx).delegate().visible, [click]);
        assert!(window.try_find(("expand-collapse", 0_usize)).is_none());
        window.drag_to("click", ("script-row", 0_usize), cx);
        assert_eq!(table.read(cx).delegate().revision(), 0);
        window.click(("script-row", 0_usize), cx);
    });
    assert!(branch_is_collapsed(&cx, &table, branch));
    cx.simulate_keystrokes("enter");
    assert!(!branch_is_collapsed(&cx, &table, branch));
    cx.cx.read(|cx| {
        let rows = table.read(cx).delegate();
        assert_eq!(rows.visible, rows.tree.visible_rows());
        assert_eq!(rows.selected, [click].into());
        assert_eq!(rows.find_anchor_row(), Some(2));
        assert_eq!(rows.revision(), 0);
    });
}

#[test]
fn wait_handler_columns_follow_the_input_and_locale() {
    use std::time::Duration;

    use action_definition::{
        actions::{Or, Wait, WithCommonParameters as _},
        tree::ActionTree,
    };

    use super::columns::ScriptColumn;
    use crate::translations::Translations;
    let mut tree = ActionTree::default();
    let id = tree
        .append_new_action(&Or::DEFINITION, tree.root())
        .unwrap();
    let mut wait = (Wait::DEFINITION.create_instance)();
    wait.set_timeout(Some(Duration::from_secs(2).into()));
    tree.set_action_parameter(id, "inputs", serde_json::json!([wait]))
        .unwrap();
    let branch = tree.get_node(id).unwrap().children()[0];
    for (locale, name, timeout) in [
        ("en-US", "1. Wait", "Timeout 2 s"),
        ("fr-FR", "1. Attendre", "Délai maximal de 2 s"),
    ] {
        let tr = Translations::load(Some(locale)).unwrap();
        let text = |column: ScriptColumn| {
            column
                .text(&tree, branch, &tr)
                .replace(['\u{2068}', '\u{2069}'], "")
        };
        assert_eq!(text(ScriptColumn::ActionType), name);
        assert_eq!(text(ScriptColumn::Summary), format!("500 ms · {timeout}"));
    }
}

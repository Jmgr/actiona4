use std::{fs, path::Path};

use action_definition::{
    actions::{ActionCategory, ActionDefinition},
    tree::ActionTree,
};
use async_compat::Compat;
use config::Store;
use file_format::Script;
use futures::executor::block_on;
use gpui_kit::{
    AppContext as _, Bounds, Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton,
    TestAppContext, VisualTestContext, WindowBounds, WindowOptions,
    component::WindowExt as _,
    point, px, size,
    test::{ClickOptions, TestWindowExt as _},
};
use tempfile::tempdir;
use tokio::sync::mpsc;

use super::{
    About, ClearRecentScripts, Editor, Help, OpenRecentScript, Redo, SaveScriptCopyAs, Undo,
};
use crate::{
    action_list::search_actions,
    script::save_metadata,
    script_panel::sample::build_sample_tree,
    settings::{EditorSettingsSaver, EditorState},
    shortcuts::{KeyboardShortcuts, ShortcutOverrides},
    translations::Translations,
};

fn sample_fixture(cx: &TestAppContext, directory: &Path) -> (Entity<Editor>, VisualTestContext) {
    let mut script = Script::new();
    *script.actions_mut() = build_sample_tree().unwrap();
    fixture(cx, directory, script)
}

fn fixture(
    cx: &TestAppContext,
    directory: &Path,
    script: Script,
) -> (Entity<Editor>, VisualTestContext) {
    // SQLite runs on Tokio workers, outside GPUI’s deterministic test scheduler.
    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(Translations::load(Some("en-US")).unwrap());
        KeyboardShortcuts::load(&ShortcutOverrides::new(), cx).install(cx);
    });
    open_fixture(cx, directory, script, EditorState::default())
}

fn open_fixture(
    cx: &TestAppContext,
    directory: &Path,
    script: Script,
    state: EditorState,
) -> (Entity<Editor>, VisualTestContext) {
    let settings = EditorSettingsSaver::new(
        Store::new(directory.to_owned(), "editor-settings.toml"),
        Store::new(directory.to_owned(), "settings.toml"),
    );
    let (window, editor) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(700.)),
                    cx,
                ))),
                ..WindowOptions::default()
            },
            cx,
            |window, cx| cx.new(|cx| Editor::new(window, cx, settings, state, script)),
        )
        .unwrap()
    });
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.update(|window, cx| window.render_frame(cx));
    (editor, cx)
}

fn wait_for_save(editor: &Entity<Editor>, cx: &VisualTestContext) {
    cx.run_until_parked();
    cx.cx.foreground_executor().block_test(
        cx.cx
            .clone()
            .condition(editor, |editor, _| editor.pending_save.is_none()),
    );
}

fn load(path: &Path) -> Script {
    block_on(Compat::new(Script::load(path, None))).unwrap()
}

fn edit_label(cx: &mut VisualTestContext, text: &str) {
    cx.update(|window, cx| {
        let row = ("script-row", 0_usize);
        let bounds = window.find(row).bounds();
        let label = window.find(("col-header", 0_usize)).bounds().center();
        let offset = point(label.x - bounds.left(), bounds.center().y - bounds.top());
        window.click_with_options(
            row,
            ClickOptions::new().with_count(2).with_offset(offset),
            cx,
        );
        window.click_at(row, offset, cx);
        window.input(text, cx);
    });
    cx.run_until_parked();
}

#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn client_title_bar_respects_unsaved_changes(cx: &TestAppContext) {
    use gpui_kit::Decorations;

    let dir = tempdir().unwrap();
    let (_, mut cx) = sample_fixture(cx, dir.path());
    let handle = cx.update(|window, _| {
        assert!(window.try_find("title-bar").is_none());
        window.window_handle()
    });
    cx.simulate_window_decorations_change(
        handle,
        Decorations::Client {
            tiling: gpui_kit::Tiling::default(),
        },
    );
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("title-bar");
    });
    edit_label(&mut cx, "modified");
    cx.update(|window, cx| window.click("close", cx));
    cx.run_until_parked();
    assert!(cx.cx.has_pending_prompt());
    cx.cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");

    cx.simulate_window_decorations_change(handle, Decorations::Server);
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("title-bar").is_none());
    });
}

#[gpui_kit::test]
fn untitled_script_starts_empty_and_accepts_the_first_action(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), Script::new());
    let path = dir.path().join("empty.actiona");
    assert_eq!(cx.window_title().unwrap(), "Untitled — Actiona 4");
    cx.update(|window, cx| {
        assert!(editor.update(cx, |editor, cx| editor.confirm_close(window, cx)));
        assert!(window.try_find(("script-row", 0_usize)).is_none());
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    assert!(load(&path).actions().visible_rows().is_empty());

    search_actions(&mut cx, "click");
    cx.update(|window, cx| {
        window.drag_to("click", "table", cx);
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 0_usize)).is_some());
    });
    assert!(cx.window_title().unwrap().starts_with('*'));
    cx.simulate_keystrokes("ctrl-s");
    wait_for_save(&editor, &cx);
    assert_eq!(load(&path).actions().visible_rows().len(), 1);
}

#[gpui_kit::test]
fn first_action_paints_stripes_without_hovering_the_script(cx: &TestAppContext) {
    use gpui_kit::component::ActiveTheme as _;

    let dir = tempdir().unwrap();
    let (_editor, mut cx) = fixture(cx, dir.path(), Script::new());
    search_actions(&mut cx, "click");
    cx.update(|window, cx| window.double_click("click", cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // Only deliver a requested frame. Forcing a refresh would hide a missing repaint.
    let requested = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| {
        if requested > 0 {
            window.draw(cx).clear(cx);
        }
        let row = window.find(("script-row", 0_usize)).bounds();
        let below = (row.center() + point(px(0.), row.size.height)).scale(window.scale_factor());
        assert!(window.painted_quads().iter().any(|quad| {
            quad.bounds.contains(&below) && quad.background == cx.theme().tokens.table_even.into()
        }));
    });
}

#[gpui_kit::test]
fn action_list_double_click_inserts_once_and_supports_undo(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), Script::new());
    search_actions(&mut cx, "click");
    let script = cx.cx.read(|cx| editor.read(cx).script_panel.clone());
    cx.update(|window, cx| {
        let mouse = (ActionCategory::Mouse as u8).to_string();
        window.click(mouse.clone(), cx);
        assert!(window.try_find("click").is_none());
        window.click(mouse.clone(), cx);
        window.double_click(mouse, cx);
        window.click("click", cx);
        assert!(script.read(cx).snapshot(cx).visible_rows().is_empty());
        assert!(!script.read(cx).can_undo(cx));
        window.double_click("click", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let tree = script.read(cx).snapshot(cx);
        let rows = tree.visible_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(tree.definition(rows[0]).unwrap().unwrap().id, "click");
        assert!(
            window
                .within("parameters-panel")
                .try_find("position")
                .is_some()
        );
    });
    assert!(cx.window_title().unwrap().starts_with('*'));
    cx.dispatch_action(Undo);
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert!(script.read(cx).snapshot(cx).visible_rows().is_empty()));
    assert!(!cx.window_title().unwrap().starts_with('*'));
    cx.dispatch_action(Redo);
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert_eq!(script.read(cx).snapshot(cx).visible_rows().len(), 1));
}

#[gpui_kit::test]
fn action_list_double_click_appends_at_root_and_selects_the_new_action(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    search_actions(&mut cx, "click");
    let script = cx.cx.read(|cx| editor.read(cx).script_panel.clone());
    let original = cx.cx.read(|cx| script.read(cx).snapshot(cx));
    cx.update(|window, cx| {
        window.click(("script-row", 1_usize), cx);
        window.double_click("click", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let tree = script.read(cx).snapshot(cx);
        let root = tree.get_node(tree.root()).unwrap();
        let (last, previous) = root.children().split_last().unwrap();
        assert_eq!(
            previous,
            original.get_node(original.root()).unwrap().children()
        );
        assert_eq!(tree.definition(*last).unwrap().unwrap().id, "click");
    });
    cx.simulate_keystrokes("delete");
    cx.cx
        .read(|cx| assert_eq!(script.read(cx).snapshot(cx).rows(), original.rows()));
}

#[gpui_kit::test]
fn action_list_double_click_preserves_invalid_edits(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    search_actions(&mut cx, "click");
    let script = cx.cx.read(|cx| editor.read(cx).script_panel.clone());
    edit_label(&mut cx, "click_target");
    cx.update(|window, cx| window.double_click("click", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| assert!(!script.read(cx).can_undo(cx)));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    click_parameter(&mut cx, "amount");
    cx.update(|window, cx| {
        window.input("-1", cx);
        window.double_click("click", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| assert!(!script.read(cx).can_undo(cx)));
}

#[gpui_kit::test]
fn action_list_double_click_respects_script_filter(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    search_actions(&mut cx, "click");
    let script = cx.cx.read(|cx| editor.read(cx).script_panel.clone());
    cx.update(|window, cx| {
        window.click("script-filter", cx);
        window.input("click_target", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 1_usize)).is_none());
        window.double_click("click", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| assert!(!script.read(cx).can_undo(cx)));
}

#[gpui_kit::test]
fn saves_the_latest_tree_and_tracks_the_saved_revision(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let first = dir.path().join("first.actiona");
    let second = dir.path().join("second.ACTIONA");
    cx.update(|window, cx| {
        window.double_click(("script-row", 1_usize), cx);
        window.render_frame(cx);
    });
    assert_eq!(cx.window_title().unwrap(), "Untitled — Actiona 4");
    edit_label(&mut cx, "prompt");
    cx.simulate_keystrokes("ctrl-s ctrl-s");
    assert!(cx.cx.did_prompt_for_new_path());
    cx.cx
        .simulate_new_path_selection(|_| Some(dir.path().join("first")));
    wait_for_save(&editor, &cx);
    assert!(!cx.cx.did_prompt_for_new_path());
    assert_eq!(cx.window_title().unwrap(), "first.actiona — Actiona 4");
    let saved = load(&first);
    assert_eq!(saved.metadata().unwrap().program, "actiona-editor");
    let tree = saved.actions();
    let prompt = tree.node_by_label("prompt").unwrap();
    let branch = tree.get_node(prompt).unwrap().children()[0];
    assert!(tree.get_node(branch).unwrap().is_collapsed());
    let click = tree.node_by_label("click_target").unwrap();
    assert_eq!(
        tree.get_node(click).unwrap().comment(),
        Some("Confirm the selection")
    );

    cx.dispatch_action(Undo);
    cx.run_until_parked();
    assert!(cx.window_title().unwrap().starts_with('*'));
    cx.dispatch_action(Redo);
    cx.run_until_parked();
    assert!(!cx.window_title().unwrap().starts_with('*'));
    cx.dispatch_action(Undo);
    cx.simulate_keystrokes("ctrl-s");
    wait_for_save(&editor, &cx);
    assert!(load(&first).actions().node_by_label("prompt").is_none());

    cx.dispatch_action(Redo);
    fs::write(&second, b"old").unwrap();
    cx.simulate_keystrokes("ctrl-shift-s");
    cx.cx.simulate_new_path_selection(|_| Some(second.clone()));
    wait_for_save(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "second.ACTIONA — Actiona 4");
    assert!(load(&first).actions().node_by_label("prompt").is_none());
    assert!(load(&second).actions().node_by_label("prompt").is_some());
}

#[gpui_kit::test]
fn cancelling_or_failing_a_save_preserves_unsaved_changes(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let existing = dir.path().join("existing.actiona");
    fs::write(&existing, b"preserve").unwrap();
    edit_label(&mut cx, "prompt");
    cx.simulate_keystrokes("ctrl-s");
    cx.cx.simulate_new_path_selection(|_| None);
    wait_for_save(&editor, &cx);
    assert!(cx.window_title().unwrap().starts_with('*'));

    cx.simulate_keystrokes("ctrl-s");
    cx.cx
        .simulate_new_path_selection(|_| Some(dir.path().join("existing")));
    cx.run_until_parked();
    assert!(!cx.cx.has_pending_prompt());
    cx.cx.simulate_new_path_selection(|directory| {
        assert_eq!(directory, dir.path());
        None
    });
    wait_for_save(&editor, &cx);
    assert_eq!(fs::read(&existing).unwrap(), b"preserve");

    cx.simulate_keystrokes("ctrl-q ctrl-q");
    cx.cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    cx.cx
        .simulate_new_path_selection(|_| Some(dir.path().join("missing/file")));
    wait_for_save(&editor, &cx);
    assert_eq!(
        cx.cx.pending_prompt().unwrap().0,
        "Couldn’t save the script"
    );
    cx.cx.simulate_prompt_answer("OK");
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");
    cx.simulate_keystrokes("ctrl-q");
    cx.cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-q");
    cx.cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    assert!(!cx.cx.did_prompt_for_new_path());
    assert!(!cx.cx.has_pending_prompt());
}

#[gpui_kit::test]
fn close_during_save_rechecks_later_edits_and_conflicts(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let path = dir.path().join("script.actiona");
    edit_label(&mut cx, "prompt");
    cx.simulate_keystrokes("ctrl-s");
    cx.dispatch_action(Undo);
    cx.simulate_keystrokes("ctrl-q");
    assert!(!cx.cx.has_pending_prompt());
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    assert!(cx.window_title().unwrap().starts_with('*'));
    assert!(load(&path).actions().node_by_label("prompt").is_some());
    cx.cx.simulate_prompt_answer("Save");
    wait_for_save(&editor, &cx);
    assert!(load(&path).actions().node_by_label("prompt").is_none());
    assert!(!cx.window_title().unwrap().starts_with('*'));

    let mut external = load(&path);
    *external.actions_mut() = ActionTree::default();
    let metadata = save_metadata();
    block_on(Compat::new(
        external.save(metadata, mpsc::unbounded_channel().0),
    ))
    .unwrap();
    cx.dispatch_action(Redo);
    cx.simulate_keystrokes("ctrl-s");
    wait_for_save(&editor, &cx);
    assert!(
        cx.cx
            .pending_prompt()
            .unwrap()
            .1
            .contains("changed on disk")
    );
    assert!(cx.window_title().unwrap().starts_with('*'));
    assert!(load(&path).actions().visible_rows().is_empty());
}

#[gpui_kit::test]
fn duplicate_label_blocks_both_save_and_close(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    edit_label(&mut cx, "click_target");
    cx.simulate_keystrokes("ctrl-s");
    assert!(!cx.cx.did_prompt_for_new_path());
    cx.update(|window, cx| {
        assert!(!editor.update(cx, |editor, cx| editor.confirm_close(window, cx)));
    });
    assert!(!cx.cx.has_pending_prompt());
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("valid", cx));
    cx.simulate_keystrokes("ctrl-s");
    let path = dir.path().join("replace.actiona");
    fs::write(&path, b"old").unwrap();
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    assert!(!cx.cx.has_pending_prompt());
    assert!(!cx.cx.did_prompt_for_new_path());
    assert!(load(&path).actions().node_by_label("valid").is_some());
    cx.update(|window, cx| {
        assert!(editor.update(cx, |editor, cx| editor.confirm_close(window, cx)));
    });
}

fn write_script(path: &Path, tree: ActionTree) {
    let mut script = Script::new();
    *script.actions_mut() = tree;
    block_on(Compat::new(script.save_as(
        path,
        false,
        save_metadata(),
        mpsc::unbounded_channel().0,
    )))
    .unwrap();
}

fn drop_files(cx: &mut VisualTestContext, files: &[&Path]) {
    let position = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("table").bounds().center()
    });
    let paths = ExternalPaths(files.iter().map(|path| path.to_path_buf()).collect());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.simulate_event(FileDropEvent::Submit { position });
    cx.simulate_event(FileDropEvent::Ended);
}

fn wait_for_open(editor: &Entity<Editor>, cx: &VisualTestContext) {
    cx.run_until_parked();
    cx.cx
        .foreground_executor()
        .block_test(cx.cx.clone().condition(editor, |editor, _| !editor.opening));
}

#[gpui_kit::test]
fn external_drop_and_open_command_share_the_current_document(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), Script::new());
    let first = dir.path().join("first script.ACTIONA");
    let second = dir.path().join("second.actiona");
    write_script(&first, build_sample_tree().unwrap());
    write_script(&second, ActionTree::default());

    drop_files(&mut cx, &[&first]);
    assert!(!cx.cx.did_prompt_for_paths());
    wait_for_open(&editor, &cx);
    assert_eq!(
        cx.window_title().unwrap(),
        "first script.ACTIONA — Actiona 4"
    );
    edit_label(&mut cx, "updated");
    cx.simulate_keystrokes("ctrl-s");
    wait_for_save(&editor, &cx);
    assert!(load(&first).actions().node_by_label("updated").is_some());

    cx.simulate_keystrokes("ctrl-o");
    cx.cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![second.clone()])
    });
    wait_for_open(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "second.actiona — Actiona 4");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert!(panel.snapshot(cx).visible_rows().is_empty());
        assert!(!panel.can_undo(cx) && !panel.can_redo(cx));
    });
    cx.simulate_keystrokes("ctrl-o");
    cx.cx.simulate_path_prompt_response(|_| None);
    wait_for_open(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "second.actiona — Actiona 4");
}

#[gpui_kit::test]
fn dropped_script_respects_cancel_and_save_before_replacing(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let old = dir.path().join("old.actiona");
    let next = dir.path().join("next.actiona");
    write_script(&next, ActionTree::default());
    edit_label(&mut cx, "changes");
    drop_files(&mut cx, &[&next]);
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");

    drop_files(&mut cx, &[&next]);
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    cx.cx.simulate_new_path_selection(|_| None);
    wait_for_save(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");

    drop_files(&mut cx, &[&next]);
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    cx.cx.simulate_new_path_selection(|_| Some(old.clone()));
    wait_for_save(&editor, &cx);
    assert!(load(&old).actions().node_by_label("changes").is_some());
    assert_eq!(cx.window_title().unwrap(), "next.actiona — Actiona 4");
}

#[gpui_kit::test]
fn invalid_drops_keep_edits_and_discard_opens_only_a_valid_script(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let next = dir.path().join("next.actiona");
    let broken = dir.path().join("broken.actiona");
    write_script(&next, ActionTree::default());
    fs::write(&broken, b"invalid").unwrap();
    edit_label(&mut cx, "changes");
    cx.simulate_keystrokes("enter");
    drop_files(&mut cx, &[&dir.path().join("other.txt")]);
    drop_files(&mut cx, &[&next, &broken]);
    wait_for_open(&editor, &cx);
    assert!(!cx.cx.has_pending_prompt());
    drop_files(&mut cx, &[&broken]);
    wait_for_open(&editor, &cx);
    assert_eq!(
        cx.cx.pending_prompt().unwrap().0,
        "Couldn’t open the script"
    );
    cx.cx.simulate_prompt_answer("OK");
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");
    drop_files(&mut cx, &[&next]);
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    assert_eq!(cx.window_title().unwrap(), "next.actiona — Actiona 4");
    assert!(!cx.cx.did_prompt_for_new_path());
}

#[gpui_kit::test]
fn new_script_protects_edits_then_resets_path_and_history(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let saved = dir.path().join("saved.actiona");
    edit_label(&mut cx, "edited");
    cx.simulate_keystrokes("ctrl-n");
    assert_eq!(
        cx.cx.pending_prompt().unwrap().0,
        "Save changes before creating a new script?"
    );
    cx.cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");

    cx.simulate_keystrokes("ctrl-n");
    cx.cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    cx.cx.simulate_new_path_selection(|_| None);
    wait_for_save(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "*Untitled — Actiona 4");

    cx.simulate_keystrokes("ctrl-n");
    cx.cx.simulate_prompt_answer("Save");
    cx.run_until_parked();
    cx.cx.simulate_new_path_selection(|_| Some(saved.clone()));
    wait_for_save(&editor, &cx);
    assert!(load(&saved).actions().node_by_label("edited").is_some());
    assert_eq!(cx.window_title().unwrap(), "Untitled — Actiona 4");
    cx.cx.read(|cx| {
        let editor = editor.read(cx);
        let panel = editor.script_panel.read(cx);
        assert!(editor.script.path().is_none());
        assert!(panel.snapshot(cx).visible_rows().is_empty());
        assert!(!panel.can_undo(cx) && !panel.can_redo(cx));
        assert_eq!(editor.recent.read(cx).paths, [saved]);
    });
}

#[gpui_kit::test]
fn save_copy_preserves_the_original_and_its_dirty_revision(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let source = dir.path().join("source.actiona");
    let copy = dir.path().join("copy.actiona");

    cx.simulate_keystrokes("ctrl-s");
    cx.cx.simulate_new_path_selection(|_| Some(source.clone()));
    wait_for_save(&editor, &cx);
    edit_label(&mut cx, "edited");
    cx.dispatch_action(SaveScriptCopyAs);
    cx.run_until_parked();
    cx.cx.simulate_new_path_selection(|_| Some(copy.clone()));
    wait_for_save(&editor, &cx);
    assert!(load(&copy).actions().node_by_label("edited").is_some());
    assert!(load(&source).actions().node_by_label("edited").is_none());
    assert_eq!(cx.window_title().unwrap(), "*source.actiona — Actiona 4");
    cx.cx
        .read(|cx| assert_eq!(editor.read(cx).recent.read(cx).paths, [source.as_path()]));

    cx.dispatch_action(SaveScriptCopyAs);
    cx.run_until_parked();
    cx.cx.simulate_new_path_selection(|_| Some(source.clone()));
    wait_for_save(&editor, &cx);
    cx.cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert!(load(&source).actions().node_by_label("edited").is_none());
    cx.simulate_keystrokes("ctrl-s");
    wait_for_save(&editor, &cx);
    assert!(load(&source).actions().node_by_label("edited").is_some());
    assert_eq!(cx.window_title().unwrap(), "source.actiona — Actiona 4");
}

#[gpui_kit::test]
fn recent_scripts_only_promote_successfully_opened_files(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let first = dir.path().join("R&D.actiona");
    let second = dir.path().join("other.actiona");
    cx.simulate_keystrokes("ctrl-s");
    cx.cx.simulate_new_path_selection(|_| Some(first.clone()));
    wait_for_save(&editor, &cx);
    cx.simulate_keystrokes("ctrl-shift-s");
    cx.cx.simulate_new_path_selection(|_| Some(second.clone()));
    wait_for_save(&editor, &cx);
    edit_label(&mut cx, "discard_me");
    cx.dispatch_action(OpenRecentScript {
        path: first.clone(),
    });
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.window_title().unwrap(), "*other.actiona — Actiona 4");
    cx.cx.read(|cx| {
        assert_eq!(
            editor.read(cx).recent.read(cx).paths,
            [second.as_path(), first.as_path()]
        );
    });

    cx.dispatch_action(OpenRecentScript {
        path: first.clone(),
    });
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    assert_eq!(cx.window_title().unwrap(), "R&D.actiona — Actiona 4");
    assert!(!cx.cx.did_prompt_for_paths());
    cx.dispatch_action(OpenRecentScript {
        path: dir.path().join("missing.actiona"),
    });
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    cx.update(|window, cx| {
        let state = editor.update(cx, |editor, cx| editor.collect_state(window, cx));
        assert_eq!(state.recent_files, [first, second]);
    });
    cx.dispatch_action(ClearRecentScripts);
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert!(editor.read(cx).recent.read(cx).paths.is_empty()));
    assert_eq!(cx.window_title().unwrap(), "R&D.actiona — Actiona 4");
}

fn click_toolbar(cx: &mut VisualTestContext, action: &'static str) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(action, cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn toolbar_uses_the_current_script_and_history(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let path = dir.path().join("toolbar.actiona");
    edit_label(&mut cx, "from_toolbar");
    click_toolbar(&mut cx, "editor::SaveScript");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    assert!(
        load(&path)
            .actions()
            .node_by_label("from_toolbar")
            .is_some()
    );

    click_toolbar(&mut cx, "editor::Undo");
    assert_eq!(cx.window_title().unwrap(), "*toolbar.actiona — Actiona 4");
    click_toolbar(&mut cx, "editor::Redo");
    assert_eq!(cx.window_title().unwrap(), "toolbar.actiona — Actiona 4");
    click_toolbar(&mut cx, "editor::NewScript");
    assert_eq!(cx.window_title().unwrap(), "Untitled — Actiona 4");
    click_toolbar(&mut cx, "editor::OpenScript");
    cx.cx
        .simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    wait_for_open(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "toolbar.actiona — Actiona 4");
}

#[gpui_kit::test]
fn window_menu_toggles_the_toolbar_and_saves_visibility(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), Script::new());
    cx.update(|window, _| assert!(window.try_find("editor::NewScript").is_some()));
    for hidden in [true, false] {
        cx.simulate_keystrokes("alt-w t");
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.try_find("editor::NewScript").is_none(), hidden);
            assert_eq!(
                editor
                    .update(cx, |editor, cx| editor.collect_state(window, cx))
                    .toolbar_hidden,
                hidden
            );
        });
    }
}

#[gpui_kit::test]
fn saving_before_opening_a_hard_link_keeps_the_just_saved_edits(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("original.actiona");
    let alias = dir.path().join("alias.actiona");
    write_script(&path, build_sample_tree().unwrap());
    fs::hard_link(&path, &alias).unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), load(&path));
    edit_label(&mut cx, "saved_edit");
    drop_files(&mut cx, &[&alias]);
    wait_for_open(&editor, &cx);
    cx.cx.simulate_prompt_answer("Save");
    wait_for_save(&editor, &cx);
    assert_eq!(cx.window_title().unwrap(), "original.actiona — Actiona 4");
    assert!(load(&alias).actions().node_by_label("saved_edit").is_some());
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert!(panel.snapshot(cx).node_by_label("saved_edit").is_some());
    });

    drop_files(&mut cx, &[&alias]);
    wait_for_open(&editor, &cx);
    cx.cx
        .read(|cx| assert_eq!(editor.read(cx).recent.read(cx).paths, [alias]));
}

#[gpui_kit::test]
fn delete_skips_branch_headings_and_keeps_keyboard_selection(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    // Click is inside Yes, followed by two empty branches and a Scroll action.
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    cx.simulate_keystrokes("delete");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("parameters-panel").find("amount");
    });
    cx.simulate_keystrokes("delete");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("parameters-panel").find("text");
    });
    cx.simulate_keystrokes("delete");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert!(panel.snapshot(cx).visible_rows().is_empty());
        assert!(!panel.can_delete_selected_actions(cx));
    });
}

#[gpui_kit::test]
fn script_filter_shortcut_scope_and_escape_preserve_the_document(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let path = dir.path().join("filtered.actiona");
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.simulate_keystrokes("ctrl-f");
    cx.update(|window, cx| window.input("320", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 0_usize)).is_some());
        assert!(window.try_find(("script-row", 1_usize)).is_none());
        window.click("script-filter-scope", cx);
    });
    cx.simulate_keystrokes("down enter");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 0_usize)).is_none());
        window.click("script-filter", cx);
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 2_usize)).is_some());
    });
    cx.simulate_keystrokes("ctrl-f");
    cx.update(|window, cx| window.input("click_target", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("script-row", 0_usize), cx);
    });
    cx.simulate_keystrokes("delete pagedown");
    assert!(!cx.window_title().unwrap().starts_with('*'));
    cx.simulate_keystrokes("ctrl-s");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    let saved = load(&path);
    assert_eq!(
        saved.actions().rows().len(),
        build_sample_tree().unwrap().rows().len()
    );
    assert!(saved.actions().node_by_label("click_target").is_some());
    assert!(!cx.window_title().unwrap().starts_with('*'));
    cx.simulate_keystrokes("ctrl-n");
    search_actions(&mut cx, "click");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag_to("click", "table", cx);
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 0_usize)).is_some());
    });
}

#[gpui_kit::test]
fn filter_cannot_hide_an_invalid_label(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    edit_label(&mut cx, "click_target");
    cx.update(|window, cx| window.click("script-filter", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 0_usize)).is_some());
        assert!(!editor.read(cx).script_panel.read(cx).can_undo(cx));
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("renamed", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(tree.node_by_label("renamed"), Some(tree.visible_rows()[0]));
    });
}

fn script_menu(cx: &mut VisualTestContext, row: usize) -> Vec<String> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.right_click(("script-row", row), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .within("popup-menu")
            .elements()
            .iter()
            .filter_map(|element| element.label().map(str::to_owned))
            .collect()
    })
}

fn choose_script_item(cx: &mut VisualTestContext, label: &str) {
    let point = cx.update(|window, _| {
        window
            .within("popup-menu")
            .find_by_label(label)
            .bounds()
            .center()
    });
    cx.simulate_mouse_move(point, None, Modifiers::default());
    cx.simulate_click(point, Modifiers::default());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn execution_errors_wrap_long_details_and_can_be_dismissed(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (_editor, mut window) = sample_fixture(cx, dir.path());
    window.update(|window, cx| {
        Editor::show_execution_error(
            "editor-execution-failed",
            "action NodeId(3v1): failed to resolve parameter `text`: script error: Error converting from js 'undefined' into type 'string'",
            window,
            cx,
        );
        window.render_frame(cx);
        let bounds = window.find("execution-error-detail").bounds();
        assert!(bounds.size.width <= px(560.) && bounds.size.height > px(30.), "{bounds:?}");
    });
    window.simulate_keystrokes("escape");
    window.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn help_opens_the_website_and_about_can_be_dismissed(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut window) = sample_fixture(cx, dir.path());
    cx.read(|cx| {
        let commands = editor.read(cx).menu_bar.read(cx).palette_commands(cx);
        for label in ["Help", "About…"] {
            assert!(
                commands
                    .iter()
                    .any(|command| command.label == label && command.is_enabled(cx))
            );
        }
    });
    window.simulate_keystrokes("f1");
    assert_eq!(cx.opened_url().as_deref(), Some("https://actiona.app"));
    window.dispatch_action(About);
    window.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        window.click("license-label", cx);
    });
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/Jmgr/actiona4/blob/main/LICENSE")
    );
    window.simulate_keystrokes("escape");
    window.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    window.dispatch_action(Help);
    assert_eq!(cx.opened_url().as_deref(), Some("https://actiona.app"));
    window.dispatch_action(About);
    window.update(|window, cx| {
        window.click("about-close", cx);
        assert!(!window.has_active_dialog(cx));
    });
}

#[gpui_kit::test]
fn submenu_commands_remain_available_in_the_palette(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, cx) = sample_fixture(cx, dir.path());
    cx.cx.read(|cx| {
        let commands = editor.read(cx).menu_bar.read(cx).palette_commands(cx);
        for label in [
            "Run",
            "Stop",
            "Select All",
            "Enable or Disable",
            "Enable Selection",
            "Disable Selection",
            "Invert Selected States",
            "Enable All",
            "Disable All",
        ] {
            let command = commands
                .iter()
                .find(|command| command.label == label)
                .unwrap_or_else(|| panic!("missing {label}"));
            assert_eq!(
                command.is_enabled(cx),
                matches!(label, "Run" | "Select All" | "Disable All")
            );
        }
    });
}

#[gpui_kit::test]
fn disabled_branch_preserves_child_settings_and_supports_undo(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    assert!(script_menu(&mut cx, 1).contains(&"Disable".to_owned()));
    choose_script_item(&mut cx, "Disable");
    let tree = cx
        .cx
        .read(|cx| editor.read(cx).script_panel.read(cx).snapshot(cx));
    let branch = tree.visible_rows()[1];
    let child = tree.visible_rows()[2];
    assert!(tree.get_node(child).unwrap().is_enabled());
    assert_eq!(tree.disabled_subtree_root(child), Some(branch));
    assert!(script_menu(&mut cx, 1).contains(&"Enable".to_owned()));
    cx.simulate_keystrokes("escape ctrl-e");
    let tree = cx
        .cx
        .read(|cx| editor.read(cx).script_panel.read(cx).snapshot(cx));
    assert_eq!(tree.disabled_subtree_root(child), None);
    cx.simulate_keystrokes("ctrl-z");
    let tree = cx
        .cx
        .read(|cx| editor.read(cx).script_panel.read(cx).snapshot(cx));
    assert_eq!(tree.disabled_subtree_root(child), Some(branch));
}

#[gpui_kit::test]
fn script_menu_cuts_branch_contents_and_pastes_before_an_action(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    assert_eq!(
        script_menu(&mut cx, 1),
        [
            "Cut contents",
            "Copy contents",
            "Disable",
            "Edit label",
            "Edit comment",
            "Collapse"
        ]
    );
    choose_script_item(&mut cx, "Cut contents");
    let tree = cx
        .cx
        .read(|cx| editor.read(cx).script_panel.read(cx).snapshot(cx));
    assert!(
        tree.get_node(tree.visible_rows()[1])
            .unwrap()
            .children()
            .is_empty()
    );
    assert_eq!(
        script_menu(&mut cx, 1),
        ["Paste into branch", "Disable", "Edit label", "Edit comment"]
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(
        script_menu(&mut cx, 0),
        [
            "Cut",
            "Copy",
            "Paste before",
            "Duplicate",
            "Disable",
            "Edit label",
            "Edit comment",
            "Collapse",
            "Delete"
        ]
    );
    choose_script_item(&mut cx, "Paste before");
    let tree = cx
        .cx
        .read(|cx| editor.read(cx).script_panel.read(cx).snapshot(cx));
    assert_eq!(
        tree.node_by_label("click_target"),
        Some(tree.visible_rows()[0])
    );
    cx.simulate_keystrokes("ctrl-z ctrl-z");
    assert!(!cx.window_title().unwrap().starts_with('*'));
}

#[gpui_kit::test]
fn script_menu_preserves_selection_and_pastes_on_blank_space(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(
        script_menu(&mut cx, 5),
        ["Cut", "Copy", "Duplicate", "Disable", "Delete"]
    );
    choose_script_item(&mut cx, "Copy");
    assert!(!cx.window_title().unwrap().starts_with('*'));
    let point = cx.update(|window, _| {
        let last = window.find(("script-row", 5_usize)).bounds();
        last.center() + point(px(0.), last.size.height * 2.)
    });
    cx.simulate_mouse_move(point, None, Modifiers::default());
    cx.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    choose_script_item(&mut cx, "Paste at end");
    let tree = cx
        .cx
        .read(|cx| editor.read(cx).script_panel.read(cx).snapshot(cx));
    assert_eq!(tree.visible_rows().len(), 12);
    assert_eq!(
        tree.node_by_label("click_target_copy"),
        Some(tree.visible_rows()[8])
    );
}

#[gpui_kit::test]
fn script_menu_supports_empty_scripts_and_clipboard_shortcuts(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    cx.simulate_keystrokes("ctrl-c ctrl-n");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.right_click("table", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    choose_script_item(&mut cx, "Paste at end");
    cx.simulate_keystrokes("ctrl-d ctrl-x ctrl-v");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 4);
        let tree = panel.snapshot(cx);
        assert_eq!(tree.visible_rows().len(), 2);
        assert_eq!(
            tree.node_by_label("click_target_copy"),
            Some(tree.visible_rows()[1])
        );
    });
}

#[gpui_kit::test]
fn script_menu_on_label_cell_edits_metadata_and_respects_invalid_input(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| {
        let row = ("script-row", 0_usize);
        let bounds = window.find(row).bounds();
        let label = window.find(("col-header", 0_usize)).bounds().center();
        let offset = point(label.x - bounds.left(), bounds.center().y - bounds.top());
        window.click_with_options(
            row,
            ClickOptions::new()
                .with_button(MouseButton::Right)
                .with_offset(offset),
            cx,
        );
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    choose_script_item(&mut cx, "Edit label");
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.input("click_target", cx);
    });
    cx.simulate_keystrokes("ctrl-a ctrl-x");
    cx.cx.read(|cx| {
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("click_target")
        );
    });
    cx.simulate_keystrokes("ctrl-v");
    cx.update(|window, cx| window.right_click(("script-row", 5_usize), cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("popup-menu").is_none());
        assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("renamed", cx));
    cx.simulate_keystrokes("enter");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(tree.node_by_label("renamed"), Some(tree.visible_rows()[0]));
    });
}

#[gpui_kit::test]
fn script_menu_filters_commands_and_shares_the_edit_menu_clipboard(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    cx.simulate_keystrokes("alt-e c");
    cx.simulate_keystrokes("ctrl-f");
    cx.update(|window, cx| window.input("click_target", cx));
    cx.run_until_parked();
    assert_eq!(
        script_menu(&mut cx, 0),
        ["Copy", "Disable", "Edit label", "Edit comment"]
    );
    cx.simulate_keystrokes("escape enter");
    cx.run_until_parked();
    assert_eq!(
        script_menu(&mut cx, 3),
        ["Paste into branch", "Disable", "Edit label", "Edit comment"]
    );
    choose_script_item(&mut cx, "Paste into branch");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(
            tree.node_by_label("click_target_copy"),
            Some(tree.visible_rows()[4])
        );
        let commands = editor.read(cx).menu_bar.read(cx).palette_commands(cx);
        for label in ["Cut", "Copy", "Paste", "Duplicate"] {
            assert!(
                commands
                    .iter()
                    .any(|command| command.label == label && command.is_enabled(cx))
            );
        }
    });
}

fn click_parameter(cx: &mut VisualTestContext, key: &'static str) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let bounds = window.within("parameters-panel").find(key).bounds();
        assert!(
            bounds.size.width > px(140.) && bounds.size.width < px(380.),
            "{key} {bounds:?}"
        );
        window.click_at(key, point(px(18.), bounds.size.height / 2.), cx);
    });
}

#[gpui_kit::test]
fn settings_keyboard_navigation(cx: &TestAppContext) {
    use super::Settings;
    let dir = tempdir().unwrap();
    let (_, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    cx.simulate_keystrokes("tab down");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("manage-ai-connections");
    });
    cx.update(|window, cx| {
        window.press("tab", cx);
        assert_eq!(window.find("settings-disable-ai").focused(), Some(true));
        window.press("tab", cx);
        assert_eq!(window.find("manage-ai-connections").focused(), Some(true));
        window.press("enter", cx);
        window.find("ai-close");
    });
    cx.simulate_keystrokes("escape ctrl-tab");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("check-for-updates-now");
        window.press("tab", cx);
        assert_eq!(window.find("settings-update-check").focused(), Some(true));
    });
    cx.simulate_keystrokes("ctrl-shift-tab");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("manage-ai-connections");
    });
    cx.simulate_keystrokes("up");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("settings-theme");
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn settings_navigation_keeps_disable_ai_available_and_filters_sections(cx: &TestAppContext) {
    use super::Settings;
    use crate::settings::AiEnabled;

    let dir = tempdir().unwrap();
    let (_, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|_, cx| cx.set_global(AiEnabled(false)));
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-tab");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("settings-disable-ai").checked(), Some(true));
        assert!(window.try_find("manage-ai-connections").is_none());
    });
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, cx| window.input("language", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("settings-language");
        assert!(window.try_find("editor-settings-updates").is_none());
        assert!(window.try_find("settings-theme").is_none());
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        window.find("editor-settings-updates");
    });
}

#[gpui_kit::test]
fn settings_disable_ai_round_trips_without_editing_the_script(cx: &TestAppContext) {
    use action_definition::actions::GenerateText;

    use super::Settings;
    use crate::settings::ai_enabled;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    tree.append_new_action(&GenerateText::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    let dialog = cx.cx.read(|cx| editor.read(cx).settings_dialog.clone());
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        window.click(("script-row", 0_usize), cx);
    });
    search_actions(&mut cx, "generate");
    cx.update(|window, _| {
        window.find("generate_text");
    });
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-tab tab");
    for enabled in [false, true] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("settings-disable-ai").checked(), Some(enabled));
            if enabled {
                window.click("settings-disable-ai", cx);
            } else {
                window.press("space", cx);
            }
        });
        cx.cx.foreground_executor().block_test(
            cx.cx
                .clone()
                .condition(&dialog, |_, cx| ai_enabled(cx) == enabled),
        );
        cx.run_until_parked();
        let store = Store::<config::CommonSettings>::new(dir.path().to_owned(), "settings.toml");
        block_on(Compat::new(store.load())).unwrap();
        assert_eq!(store.with(|s| s.ai_enabled), enabled);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("settings-disable-ai").checked(), Some(!enabled));
            assert_eq!(window.try_find("manage-ai-connections").is_some(), enabled);
            assert_eq!(window.try_find("models-refresh").is_some(), enabled);
            assert_eq!(window.try_find("generate_text").is_some(), enabled);
            assert_eq!(window.try_find("generate_number").is_some(), enabled);
            assert_eq!(window.try_find("generate_json").is_some(), enabled);
            assert_eq!(window.try_find("generate_image").is_some(), enabled);
            assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0);
        });
    }
}

#[gpui_kit::test]
fn ai_manager_opens_above_settings(cx: &TestAppContext) {
    use super::Settings;

    let dir = tempdir().unwrap();
    let (_, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.dispatch_action(Settings);
    cx.run_until_parked();
    cx.update(|window, cx| window.click("editor-settings-ai", cx));
    cx.update(|window, cx| window.click("manage-ai-connections", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("ai-close");
    });
    cx.simulate_click(point(px(30.), px(350.)), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("ai-close").is_none());
        assert!(window.has_active_dialog(cx));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn ai_manager_from_picker_preserves_portable_selection(cx: &TestAppContext) {
    use action_definition::actions::GenerateText;

    use crate::settings::ai::ConnectionsChanged;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&GenerateText::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.run_until_parked();
    click_parameter(&mut cx, "connection");
    cx.simulate_keystrokes("m a n a g e enter");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        cx.set_global(ConnectionsChanged);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        assert_eq!(
            tree.action_parameter(id, "connection").unwrap(),
            serde_json::json!({"connection":"any"})
        );
        assert!(tree.action_parameter(id, "model").unwrap()["value"].is_null());
        assert_eq!(panel.revision(cx), 0);
    });
}

#[gpui_kit::test]
fn generate_text_model_selects_provider_and_model_in_one_edit_without_an_account(
    cx: &TestAppContext,
) {
    use action_definition::actions::GenerateText;
    check_generation_model_selection(cx, &GenerateText::DEFINITION);
}

#[gpui_kit::test]
fn open_action_can_pick_a_file_or_folder_and_keeps_the_path_on_cancel(cx: &TestAppContext) {
    use action_definition::actions::Open;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&Open::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.run_until_parked();
    for (button, folder, selection) in [
        ("pick-file", false, Some(dir.path().join("my image.png"))),
        ("pick-folder", true, Some(dir.path().to_owned())),
        ("pick-file", false, None),
    ] {
        cx.update(|window, cx| window.within("path").click(button, cx));
        cx.run_until_parked();
        cx.cx.simulate_path_prompt_response(|options| {
            assert_eq!(options.directories, folder);
            assert_eq!(options.files, !folder);
            assert!(!options.multiple);
            selection.clone().map(|path| vec![path])
        });
        cx.run_until_parked();
        cx.cx.read(|cx| {
            let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
            let path = tree.action_parameter(id, "path").unwrap();
            assert_eq!(
                path["value"],
                selection.as_deref().unwrap_or(dir.path()).to_str().unwrap()
            );
        });
    }
}

#[gpui_kit::test]
fn image_model_selects_provider_and_model_in_one_edit_without_an_account(cx: &TestAppContext) {
    use action_definition::actions::GenerateImage;
    check_generation_model_selection(cx, &GenerateImage::DEFINITION);
}

fn check_generation_model_selection(cx: &TestAppContext, definition: &'static ActionDefinition) {
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree.append_new_action(definition, tree.root()).unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.run_until_parked();
    click_parameter(&mut cx, "model");
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let connection = tree.action_parameter(id, "connection").unwrap();
        assert_eq!(connection["connection"], "any");
        assert!(connection["provider"].is_string());
        assert!(tree.action_parameter(id, "model").unwrap()["value"].is_string());
        assert_eq!(panel.revision(cx), 1);
    });
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(
            tree.action_parameter(id, "connection").unwrap(),
            serde_json::json!({"connection":"any"})
        );
        assert!(tree.action_parameter(id, "model").unwrap()["value"].is_null());
    });
}

#[gpui_kit::test]
fn generate_text_model_allows_manual_entry_without_changing_connection(cx: &TestAppContext) {
    use action_definition::actions::GenerateText;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&GenerateText::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.run_until_parked();
    click_parameter(&mut cx, "model");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    cx.update(|window, cx| window.input("new-model-id", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        assert_eq!(
            tree.action_parameter(id, "model").unwrap()["value"],
            "new-model-id"
        );
        assert_eq!(
            tree.action_parameter(id, "connection").unwrap(),
            serde_json::json!({"connection":"any"})
        );
        assert_eq!(panel.revision(cx), 1);
    });
}

#[gpui_kit::test]
fn generate_json_schema_validates_on_enter_blur_and_apply(cx: &TestAppContext) {
    use action_definition::actions::GenerateJson;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&GenerateJson::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("parameter-section-advanced", cx);
    });
    let stored = |cx: &VisualTestContext| {
        cx.cx.read(|cx| {
            let panel = editor.read(cx).script_panel.read(cx);
            let schema = panel.snapshot(cx).action_parameter(id, "schema").unwrap();
            (panel.revision(cx), schema["value"].clone())
        })
    };
    click_parameter(&mut cx, "schema");
    let long = format!(r#"{{"type":"bad","description":"{}"}}"#, "x".repeat(180));
    cx.update(|window, cx| window.input(&long, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .painted_underlines()
                .iter()
                .any(|line| line.wavy.as_bool()),
            "inline schema underline"
        );
    });
    assert_eq!(stored(&cx), (0, serde_json::Value::Null));
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input(r#"{"type":"wrong"}"#, cx));
    click_parameter(&mut cx, "result");
    assert_eq!(stored(&cx), (0, serde_json::Value::Null));
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("{}", cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(stored(&cx), (1, "{}".into()));

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("native_schema").click("boolean", cx);
    });
    cx.run_until_parked();
    click_parameter(&mut cx, "schema");
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("true", cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(stored(&cx), (2, "{}".into()));
    cx.simulate_keystrokes("escape");

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("schema").click("expand", cx);
    });
    cx.run_until_parked();
    for invalid in ["{\ninvalid", "{\n  \"$ref\": \"#/$defs/missing\"\n}"] {
        cx.simulate_keystrokes("ctrl-a");
        cx.update(|window, cx| {
            window.input(invalid, cx);
            window.render_frame(cx);
            assert!(window.try_find("parameter-multiline-error").is_none());
            window.click("apply", cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("parameter-multiline");
            assert!(window.try_find("parameter-multiline-error").is_none());
            assert!(
                window
                    .painted_underlines()
                    .iter()
                    .any(|line| line.wavy.as_bool()),
                "multiline schema underline"
            );
        });
        assert_eq!(stored(&cx), (2, "{}".into()));
    }
    let valid = "{\n  \"type\": \"integer\"\n}";
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| {
        window.input(valid, cx);
        window.click("apply", cx);
    });
    cx.run_until_parked();
    assert_eq!(stored(&cx), (3, valid.into()));
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("schema").click("clear", cx);
    });
    cx.run_until_parked();
    assert_eq!(stored(&cx), (4, serde_json::Value::Null));
}

#[gpui_kit::test]
fn disabled_ai_keeps_existing_generate_text_parameters(cx: &TestAppContext) {
    use action_definition::actions::GenerateText;

    use crate::settings::{AiEnabled, ai};

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&GenerateText::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| {
        cx.set_global(AiEnabled(false));
        ai::open(window, cx);
        assert!(!window.has_active_dialog(cx));
        window.click(("script-row", 0_usize), cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        for key in [
            "connection",
            "model",
            "prompt",
            "result",
            "parameter-section-advanced",
            "parameter-section-timing",
        ] {
            assert!(
                window.within("parameters-panel").try_find(key).is_some(),
                "{key}"
            );
        }
        assert!(
            window
                .within("parameters-panel")
                .try_find("temperature")
                .is_none()
        );
    });
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(
            panel
                .snapshot(cx)
                .action_parameter(id, "connection")
                .unwrap(),
            serde_json::json!({"connection":"any"})
        );
        assert_eq!(panel.revision(cx), 0);
    });
}

#[gpui_kit::test]
fn parameter_selection_validation_and_save(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| {
        assert!(window.try_find("parameters-panel").is_some());
        window.click(("script-row", 1_usize), cx);
        window.render_frame(cx);
        assert!(
            window
                .within("parameters-panel")
                .try_find("position")
                .is_none()
        );
        window.click(("script-row", 2_usize), cx);
    });
    click_parameter(&mut cx, "position");
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("-4", cx));
    cx.simulate_keystrokes("tab home backspace ctrl-a");
    cx.update(|window, cx| window.input("5", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let click = tree.node_by_label("click_target").unwrap();
        assert_eq!(
            tree.action_parameter(click, "position").unwrap()["value"],
            serde_json::json!({"x":-4,"y":5})
        );
        assert_eq!(panel.revision(cx), 1);
    });
    click_parameter(&mut cx, "amount");
    cx.update(|window, cx| window.input("-1", cx));
    cx.simulate_keystrokes("ctrl-s");
    assert!(!cx.cx.did_prompt_for_new_path());
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    click_parameter(&mut cx, "pause_before");
    cx.update(|window, cx| window.input("5s", cx));
    cx.simulate_keystrokes("ctrl-s");
    let path = dir.path().join("parameters.actiona");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    let saved = load(&path);
    let tree = saved.actions();
    let click = tree.node_by_label("click_target").unwrap();
    assert_eq!(tree.pause_before(click).unwrap().unwrap().as_secs(), 5);
    assert_eq!(
        tree.action_parameter(click, "amount").unwrap()["value"],
        serde_json::Value::Null
    );
}

#[gpui_kit::test]
fn parameter_position_placeholder_focuses_x_before_y(cx: &TestAppContext) {
    use action_definition::actions::Click;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let click = tree
        .append_new_action(&Click::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    // Click the Y half, independent of how many buttons follow the coordinates.
    for text in ["32", "84"] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let mut field = window.within("position");
            let size = field.find("value-addon").bounds().size;
            field.click_at(
                "value-addon",
                point(size.width * 0.75, size.height / 2.),
                cx,
            );
        });
        cx.update(|window, cx| window.input(text, cx));
    }
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(
            panel
                .snapshot(cx)
                .action_parameter(click, "position")
                .unwrap()["value"],
            serde_json::json!({"x":32,"y":84})
        );
        assert_eq!(panel.revision(cx), 1);
    });
}

#[gpui_kit::test]
fn parameter_position_copies_and_pastes_both_coordinates(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    click_parameter(&mut cx, "position");
    let clipboard = |cx: &VisualTestContext| cx.cx.read(|cx| cx.read_from_clipboard()?.text());
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(clipboard(&cx).as_deref(), Some("320:180"));
    cx.update(|_, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("54:52".into())));
    cx.simulate_keystrokes("ctrl-v enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let id = tree.node_by_label("click_target").unwrap();
        assert_eq!(
            tree.action_parameter(id, "position").unwrap()["value"],
            serde_json::json!({"x":54,"y":52})
        );
        assert_eq!(panel.revision(cx), 1);
    });

    for offset in [-16., 16.] {
        click_parameter(&mut cx, "amount");
        cx.update(|window, cx| {
            window.render_frame(cx);
            let mut field = window.within("position");
            let size = field.find("value-addon").bounds().size;
            let at = point(size.width / 2. + px(offset), size.height / 2.);
            field.click_with_options(
                "value-addon",
                ClickOptions::new().with_count(2).with_offset(at),
                cx,
            );
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        });
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&cx).as_deref(), Some("54:52"));
    }

    for reverse in [false, true] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let bounds = window.within("position").find("value-addon").bounds();
            let x = point(bounds.left() + px(15.), bounds.center().y);
            let y = point(bounds.right() - px(15.), bounds.center().y);
            let (from, to) = if reverse { (y, x) } else { (x, y) };
            window.drag(from, to, cx);
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        });
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(&cx).as_deref(), Some("54:52"));
    }

    click_parameter(&mut cx, "position");
    cx.simulate_keystrokes("home shift-end ctrl-c");
    assert_eq!(clipboard(&cx).as_deref(), Some("54"));
}

#[gpui_kit::test]
fn parameter_position_paste_cancel_clear_and_undo(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let position = |cx: &VisualTestContext| {
        cx.cx.read(|cx| {
            let panel = editor.read(cx).script_panel.read(cx);
            let tree = panel.snapshot(cx);
            let id = tree.node_by_label("click_target").unwrap();
            let point = tree.action_parameter(id, "position").unwrap();
            (panel.revision(cx), point["value"].clone())
        })
    };
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    click_parameter(&mut cx, "position");
    cx.simulate_keystrokes("home shift-end backspace enter");
    assert_eq!(position(&cx), (0, serde_json::json!({"x":320,"y":180})));
    cx.simulate_keystrokes("escape tab");
    cx.update(|_, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("8: -12".into())));
    cx.simulate_keystrokes("ctrl-v");
    assert_eq!(position(&cx).0, 0);
    click_parameter(&mut cx, "amount");
    let edited = (1, serde_json::json!({"x":8,"y":-12}));
    assert_eq!(position(&cx), edited);

    click_parameter(&mut cx, "position");
    cx.simulate_keystrokes("ctrl-a backspace enter");
    assert_eq!(position(&cx), (2, serde_json::Value::Null));
    click_toolbar(&mut cx, "editor::Undo");
    assert_eq!(position(&cx), edited);
}

#[gpui_kit::test]
fn parameter_script_undo_and_mode_switch(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| {
        window.click(("script-row", 2_usize), cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("position").click("mode", cx);
    });
    cx.run_until_parked();
    choose_script_item(&mut cx, "Script expression");
    cx.update(|window, cx| window.input("new Point(1,2)", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let click = tree.node_by_label("click_target").unwrap();
        assert_eq!(
            tree.action_parameter(click, "position").unwrap(),
            serde_json::json!({"mode":"script","source":"new Point(1,2)"})
        );
        assert_eq!(panel.revision(cx), 1);
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let click = tree.node_by_label("click_target").unwrap();
        assert_eq!(
            tree.action_parameter(click, "position").unwrap()["value"]["x"],
            320
        );
        assert_eq!(panel.revision(cx), 0);
    });
}

#[gpui_kit::test]
fn parameter_multiline_source_preserves_code_when_expanded(cx: &TestAppContext) {
    use action_definition::actions::{ActionInstance, Code};

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let source = "const path = standardPaths.home + '/a-long-preview-name.png';\nawait vars.image.save(path);";
    tree.append_action_instance(ActionInstance::Code(Code::new(source).into()), tree.root())
        .unwrap();
    let (_editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let source = window.find("source").bounds();
        let branches = window.find("branches").bounds();
        assert!(source.bottom() <= branches.top());
        let mut field = window.within("source");
        let viewport = field.find("source-viewport").bounds();
        let marker = field.find("source-continuation").bounds();
        let expand = field.find("expand").bounds();
        assert!(viewport.size.width > px(0.) && marker.size.width > px(0.));
        assert!(viewport.right() <= marker.left());
        assert!(marker.right() <= expand.left());
        field.click("expand", cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(
        cx.cx.read_from_clipboard().unwrap().text().as_deref(),
        Some(source)
    );
    cx.update(|window, cx| {
        window.input("println(42);", cx);
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let field = window.within("source");
        assert!(field.try_find("source-continuation").is_none());
        assert!(field.try_find("expand").is_some());
    });
}

#[gpui_kit::test]
fn parameter_multiline_script_reports_syntax_errors_while_editing(cx: &TestAppContext) {
    use std::time::Duration;

    use action_definition::actions::Code;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&Code::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("source").click("expand", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.input("const broken: number = ;", cx));
    cx.run_until_parked();
    cx.cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("parameter-multiline-error").is_none());
        assert!(
            window
                .painted_underlines()
                .iter()
                .any(|line| line.wavy.as_bool()),
            "script underline"
        );
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0);
    });
    cx.simulate_keystrokes("ctrl-a");
    let valid = "const value: number = 42;\nawait sleep(value);";
    cx.update(|window, cx| window.input(valid, cx));
    cx.run_until_parked();
    cx.cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("parameter-multiline-error").is_none());
        assert!(
            !window
                .painted_underlines()
                .iter()
                .any(|line| line.wavy.as_bool())
        );
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(tree.action_parameter(id, "source").unwrap(), valid);
    });
}

#[gpui_kit::test]
fn parameter_multiline_dialog_and_blur(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    click_parameter(&mut cx, "text");
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("Greeting", cx));
    click_parameter(&mut cx, "title");
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 1));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("text").click("expand", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("insert-position").is_none());
        window.click("parameter-multiline", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("hello", cx));
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| {
        window.input("world", cx);
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let id = tree.visible_rows()[0];
        assert_eq!(
            tree.action_parameter(id, "text").unwrap()["value"],
            "hello\nworld"
        );
        assert_eq!(panel.revision(cx), 2);
    });
    cx.update(|window, cx| assert!(editor.update(cx, |editor, cx| editor.commit_edit(window, cx))));
}

#[gpui_kit::test]
fn parameter_bulk_edit_preserves_unrelated_values(cx: &TestAppContext) {
    use action_definition::actions::Click;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let first = tree
        .append_new_action(&Click::DEFINITION, tree.root())
        .unwrap();
    let second = tree
        .append_new_action(&Click::DEFINITION, tree.root())
        .unwrap();
    let original = serde_json::json!({"mode":"script","source":"n"});
    tree.set_action_parameter(second, "amount", original.clone())
        .unwrap();
    let other = serde_json::json!({"mode":"static","value":true});
    tree.set_action_parameter(second, "relative_position", other.clone())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.simulate_keystrokes("ctrl-a");
    click_parameter(&mut cx, "amount");
    cx.update(|window, cx| window.input("34", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        assert_eq!(panel.revision(cx), 1);
        for id in [first, second] {
            assert_eq!(tree.action_parameter(id, "amount").unwrap()["value"], 34);
        }
        assert_eq!(
            tree.action_parameter(second, "relative_position").unwrap(),
            other
        );
        assert_eq!(
            tree.action_parameter(first, "relative_position").unwrap()["value"],
            false
        );
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 0);
        let tree = panel.snapshot(cx);
        assert_eq!(tree.action_parameter(second, "amount").unwrap(), original);
        assert!(tree.action_parameter(first, "amount").unwrap()["value"].is_null());
    });
}

#[gpui_kit::test]
fn parameter_multiline_paste_is_staged_until_apply(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    click_parameter(&mut cx, "text");
    cx.simulate_keystrokes("ctrl-a");
    let payload = "Été\n🦀 second line";
    cx.update(|_, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(payload.into())));
    cx.simulate_keystrokes("ctrl-v");
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("parameter-multiline").is_some());
        assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0);
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        assert_eq!(
            tree.action_parameter(tree.visible_rows()[0], "text")
                .unwrap()["value"],
            payload
        );
        assert_eq!(panel.revision(cx), 1);
    });
}

#[gpui_kit::test]
fn clipboard_platform_badges_keep_selection_editable(cx: &TestAppContext) {
    use action_definition::actions::SetClipboardText;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let action = tree
        .append_new_action(&SetClipboardText::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    let picker = cx.update(|window, cx| {
        window.render_frame(cx);
        // The script-mode button also uses "mode". Target the full clipboard row.
        let bounds = window
            .find_all("mode")
            .into_iter()
            .map(|item| item.bounds())
            .max_by_key(|bounds| bounds.size.width)
            .unwrap();
        point(bounds.left() + px(18.), bounds.center().y)
    });
    cx.simulate_click(picker, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("platform-Windows")
                .label()
                .unwrap()
                .starts_with("Not supported on")
        );
        assert!(
            window
                .find("platform-Linux")
                .label()
                .unwrap()
                .starts_with("Supported on")
        );
        assert!(window.try_find("platform-Wayland").is_none());
    });
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(
            tree.action_parameter(action, "mode").unwrap()["value"],
            "selection"
        );
    });
}

#[gpui_kit::test]
fn parameter_discrete_choices_and_locale_refresh(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 2_usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("parameter-section-advanced", cx);
        window.render_frame(cx);
        window.within("relative_position").click("boolean", cx);
    });
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 1));
    click_parameter(&mut cx, "button");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    cx.update(|_, cx| cx.set_global(Translations::load(Some("fr-FR")).unwrap()));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let click = tree.node_by_label("click_target").unwrap();
        assert_eq!(
            tree.action_parameter(click, "relative_position").unwrap()["value"],
            true
        );
        assert_eq!(
            tree.action_parameter(click, "button").unwrap()["value"],
            "middle"
        );
        assert_eq!(panel.revision(cx), 2);
    });
}

#[gpui_kit::test]
fn parameter_clear_optional_labels_inline_and_in_dialog(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    for dialog in [false, true] {
        click_parameter(&mut cx, "yes_label");
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.within("yes_label").try_find("clear").is_none());
            window.input("Proceed", cx);
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.within("yes_label").try_find("clear").is_some());
            if dialog {
                window.within("yes_label").click("expand", cx);
            }
        });
        if dialog {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click("parameter-multiline", cx);
            });
        }
        cx.simulate_keystrokes("ctrl-a backspace");
        if dialog {
            cx.update(|window, cx| window.click("apply", cx));
        } else {
            cx.simulate_keystrokes("enter");
        }
        cx.run_until_parked();
        cx.cx.read(|cx| {
            let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
            assert_eq!(
                tree.action_parameter(tree.visible_rows()[0], "yes_label")
                    .unwrap(),
                serde_json::json!({"mode":"static","value":null})
            );
        });
    }
    let path = dir.path().join("labels.actiona");
    cx.simulate_keystrokes("ctrl-s");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    let saved = load(&path);
    let tree = saved.actions();
    assert_eq!(
        tree.action_parameter(tree.visible_rows()[0], "yes_label")
            .unwrap(),
        serde_json::json!({"mode":"static","value":null})
    );
}

#[gpui_kit::test]
fn parameter_duration_menu_and_clear_in_french(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| {
        window.click(("script-row", 2_usize), cx);
        cx.set_global(Translations::load(Some("fr-FR")).unwrap());
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("pause_before").click("durations", cx);
    });
    cx.run_until_parked();
    choose_script_item(&mut cx, "1 heure");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let click = tree.node_by_label("click_target").unwrap();
        assert_eq!(tree.pause_before(click).unwrap().unwrap().as_secs(), 3600);
        assert_eq!(panel.revision(cx), 1);
    });
    click_parameter(&mut cx, "pause_before");
    cx.simulate_keystrokes("ctrl-a backspace enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        let click = tree.node_by_label("click_target").unwrap();
        assert_eq!(tree.pause_before(click).unwrap(), None);
        assert_eq!(panel.revision(cx), 2);
    });
}

#[gpui_kit::test]
fn parameter_duration_typed_in_french_reopens_in_english(cx: &TestAppContext) {
    use std::time::Duration;

    use action_definition::{
        actions::{ActionInstance, Wait},
        scriptable::Scriptable,
    };

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    tree.append_new_action(&Wait::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| {
        cx.set_global(Translations::load(Some("fr-FR")).unwrap());
        window.click(("script-row", 0_usize), cx);
    });
    click_parameter(&mut cx, "duration");
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("1 heure", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    cx.simulate_keystrokes("ctrl-s");
    let path = dir.path().join("duration.actiona");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);

    cx.update(|_, cx| cx.set_global(Translations::load(Some("en-US")).unwrap()));
    let loaded = load(&path);
    let tree = loaded.actions();
    let id = tree.visible_rows()[0];
    assert_eq!(
        tree.action_parameter(id, "duration").unwrap(),
        serde_json::json!({"mode":"static","value":"1h"})
    );
    let node = tree.get_node(id).unwrap();
    let Some(ActionInstance::Wait(wait)) = node.payload().try_as_action_ref() else {
        panic!("Expected a Wait action");
    };
    let Scriptable::Static { value } = wait.action.duration.value() else {
        panic!("Expected a literal duration");
    };
    assert_eq!(Duration::from(*value), Duration::from_hours(1));
}

#[gpui_kit::test]
fn parameter_waits_and_while_use_duration_and_source_controls(cx: &TestAppContext) {
    use action_definition::actions::{Wait, WaitUntil, WaitWhile, While};
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    for definition in [
        &Wait::DEFINITION,
        &WaitUntil::DEFINITION,
        &WaitWhile::DEFINITION,
        &While::DEFINITION,
    ] {
        tree.append_new_action(definition, tree.root()).unwrap();
    }
    let (editor, mut cx) = fixture(cx, dir.path(), script);

    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    click_parameter(&mut cx, "duration");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.within("duration").try_find("durations").is_some());
        assert!(window.within("parameters-panel").try_find("unit").is_none());
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("1 min 30 s", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(
            tree.action_parameter(tree.visible_rows()[0], "duration")
                .unwrap()["value"],
            "500ms"
        );
    });
    click_toolbar(&mut cx, "editor::Redo");

    let conditions = ["vars.ready", "vars.busy", "vars.remaining > 0"];
    for (row, source) in (1_usize..).zip(conditions) {
        cx.update(|window, cx| window.click(("script-row", row), cx));
        click_parameter(&mut cx, "condition");
        cx.update(|window, cx| {
            window.render_frame(cx);
            let field = window.within("condition");
            assert!(field.try_find("boolean").is_none());
            assert!(field.try_find("mode").is_none());
            assert!(field.try_find("expand").is_some());
        });
        cx.simulate_keystrokes("ctrl-a");
        cx.update(|window, cx| window.input(source, cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        click_toolbar(&mut cx, "editor::Undo");
        cx.cx.read(|cx| {
            let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
            assert_eq!(
                tree.action_parameter(tree.visible_rows()[row], "condition")
                    .unwrap(),
                "false"
            );
        });
        click_toolbar(&mut cx, "editor::Redo");
    }
    let path = dir.path().join("flow.actiona");
    click_toolbar(&mut cx, "editor::SaveScript");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    let saved = load(&path);
    let tree = saved.actions();
    let rows = tree.visible_rows();
    assert_eq!(
        tree.action_parameter(rows[0], "duration").unwrap()["value"],
        "1m 30s"
    );
    for (row, source) in (1_usize..).zip(conditions) {
        assert_eq!(
            tree.action_parameter(rows[row], "condition").unwrap(),
            source
        );
    }
    for &id in &rows[1..=2] {
        assert_eq!(
            tree.action_parameter(id, "poll_interval").unwrap()["value"],
            "200ms"
        );
    }
}

#[gpui_kit::test]
fn parameter_switch_bulk_edit_uses_one_source_commit(cx: &TestAppContext) {
    use action_definition::actions::Switch;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let actions = ["vars.first", "vars.second"].map(|source| {
        let id = tree
            .append_new_action(&Switch::DEFINITION, tree.root())
            .unwrap();
        tree.set_node_collapsed(id, true).unwrap();
        tree.set_action_parameter(id, "value", source.into())
            .unwrap();
        (id, source)
    });
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.simulate_keystrokes("ctrl-a");
    click_parameter(&mut cx, "value");
    cx.update(|window, cx| {
        window.render_frame(cx);
        let field = window.within("value");
        assert!(field.try_find("mode").is_none());
        assert!(field.try_find("expand").is_some());
        window.input("vars.selected", cx);
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        let tree = panel.snapshot(cx);
        for (id, _) in actions {
            assert_eq!(tree.action_parameter(id, "value").unwrap(), "vars.selected");
        }
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        for (id, source) in actions {
            assert_eq!(tree.action_parameter(id, "value").unwrap(), source);
        }
    });
}

#[gpui_kit::test]
fn parameter_sections_toggle_independently_and_show_edits_when_collapsed(cx: &TestAppContext) {
    use action_definition::actions::{Click, Test};

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    tree.append_new_action(&Click::DEFINITION, tree.root())
        .unwrap();
    tree.append_new_action(&Test::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);

    let advanced = "parameter-section-advanced";
    let timing = "parameter-section-timing";
    let custom = "action-test-simulation";
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("parameter-section-essential").is_none());
        assert!(window.find("amount").bounds().bottom() <= window.find(advanced).bounds().top());
        assert!(window.find(advanced).bounds().top() < window.find(timing).bounds().top());
        assert!(
            window
                .within("parameters-panel")
                .try_find("interval")
                .is_none()
        );
        assert!(window.within(advanced).try_find("modified").is_none());
        window.click(advanced, cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("position").bounds().left(),
            window.find("interval").bounds().left()
        );
    });
    click_parameter(&mut cx, "interval");
    cx.update(|window, cx| window.input("500 ms", cx));
    cx.update(|window, cx| window.click(advanced, cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .within("parameters-panel")
                .try_find("interval")
                .is_none()
        );
        assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 1);
        assert!(window.within(advanced).try_find("modified").is_some());
        assert_eq!(window.find_all("modified").len(), 1);
        window.click(timing, cx);
        window.render_frame(cx);
        assert!(
            window
                .within("parameters-panel")
                .try_find("pause_after")
                .is_none()
        );
        assert!(
            window
                .within("parameters-panel")
                .try_find("relative_position")
                .is_none()
        );
        for field in ["position", "button", "amount"] {
            assert!(window.within("parameters-panel").find(field).visible());
        }
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.within(advanced).try_find("modified").is_none());
        assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0);
        window.click(("script-row", 1_usize), cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find(custom).bounds().top() < window.find(timing).bounds().top());
        assert!(
            window
                .within("parameters-panel")
                .try_find("duration")
                .is_some()
        );
        assert!(
            window
                .within("parameters-panel")
                .try_find("pause_after")
                .is_some()
        );
        window.click(custom, cx);
        cx.set_global(Translations::load(Some("fr-FR")).unwrap());
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .within("parameters-panel")
                .try_find("duration")
                .is_none()
        );
        assert!(
            window
                .within("parameters-panel")
                .try_find("percent")
                .is_some()
        );
        window.click(custom, cx);
        window.render_frame(cx);
        assert!(
            window
                .within("parameters-panel")
                .try_find("duration")
                .is_some()
        );
    });
}

fn edit_list(cx: &mut VisualTestContext, key: &'static str) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within(key).click("edit-list", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("list-editor");
    });
}

fn add_list_item(cx: &mut VisualTestContext, text: &str) {
    cx.update(|window, cx| window.click("add-item", cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.input(text, cx));
}

fn array_mode(cx: &mut VisualTestContext, mode: &str) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("array").click("mode", cx);
    });
    cx.run_until_parked();
    choose_script_item(cx, mode);
}

#[gpui_kit::test]
fn parameter_array_multiline_paste_and_cancel_only_affect_the_current_dialog(cx: &TestAppContext) {
    use action_definition::actions::ForEach;
    use serde_json::json;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&ForEach::DEFINITION, tree.root())
        .unwrap();
    let original = json!({"mode":"static","value":[{"type":"expression","value":"vars.old"}]});
    tree.set_action_parameter(id, "array", original.clone())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    edit_list(&mut cx, "array");
    add_list_item(&mut cx, "still here");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .within(("list-item", 0_usize))
            .click("item-value", cx);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("vars.a\n+ 1".into()));
    });
    cx.simulate_keystrokes("ctrl-a ctrl-v");
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("parameter-multiline");
        window.find("insert-position");
        window.click("cancel-expression", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("list-item", 1_usize));
        window
            .within(("list-item", 0_usize))
            .click("item-expand", cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    cx.cx.read(|cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("vars.old")
        );
    });
    cx.update(|window, cx| window.input("vars.replacement", cx));
    cx.update(|window, cx| window.click("apply-expression", cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.click("cancel", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 0);
        assert_eq!(
            panel.snapshot(cx).action_parameter(id, "array").unwrap(),
            original
        );
    });
}

#[gpui_kit::test]
fn parameter_array_round_trip_and_cancel_keep_the_list(cx: &TestAppContext) {
    use action_definition::actions::ForEach;
    use serde_json::json;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&ForEach::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    edit_list(&mut cx, "array");
    add_list_item(&mut cx, "sample");
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();

    array_mode(&mut cx, "Script expression");
    array_mode(&mut cx, "Value");
    edit_list(&mut cx, "array");
    cx.update(|window, cx| {
        window.find(("list-item", 0_usize));
        window.click("cancel", cx);
    });
    cx.run_until_parked();
    edit_list(&mut cx, "array");
    cx.update(|window, cx| {
        window.find(("list-item", 0_usize));
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        assert_eq!(
            panel.snapshot(cx).action_parameter(id, "array").unwrap(),
            json!({"mode":"static","value":[{"type":"text","value":"sample"}]})
        );
    });

    array_mode(&mut cx, "Script expression");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    array_mode(&mut cx, "Value");
    edit_list(&mut cx, "array");
    cx.update(|window, cx| {
        window.find(("list-item", 0_usize));
        window.click("cancel", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("array").find("edit-list");
    });
}

#[gpui_kit::test]
fn parameter_array_saves_only_active_mode_and_undo_restores_previous_value(cx: &TestAppContext) {
    use action_definition::actions::ForEach;
    use serde_json::json;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&ForEach::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    edit_list(&mut cx, "array");
    add_list_item(&mut cx, "hello");
    add_list_item(&mut cx, "42");
    cx.update(|window, cx| window.within(("list-item", 1_usize)).click("item-type", cx));
    cx.run_until_parked();
    choose_script_item(&mut cx, "Number");
    cx.update(|window, cx| window.within(("list-item", 1_usize)).click("move-up", cx));
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    let expected = json!({"mode":"static","value":[{"type":"number","value":42.0},{"type":"text","value":"hello"}]});
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        assert_eq!(
            panel.snapshot(cx).action_parameter(id, "array").unwrap(),
            expected
        );
    });
    array_mode(&mut cx, "Script expression");
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    cx.cx.read(|cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("[42, \"hello\"]")
        );
    });
    cx.update(|window, cx| window.input("vars.items", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(
            panel.snapshot(cx).action_parameter(id, "array").unwrap(),
            expected
        );
    });
    click_toolbar(&mut cx, "editor::Redo");
    cx.simulate_keystrokes("ctrl-s");
    let path = dir.path().join("array.actiona");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    let loaded = load(&path);
    let tree = loaded.actions();
    let saved = tree
        .action_parameter(tree.visible_rows()[0], "array")
        .unwrap();
    assert_eq!(saved, json!({"mode":"script","source":"vars.items"}));
    cx.update(|window, cx| {
        let panel = editor.read(cx).script_panel.clone();
        panel.update(cx, |panel, cx| panel.replace_tree(tree.clone(), window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    array_mode(&mut cx, "Value");
    edit_list(&mut cx, "array");
    add_list_item(&mut cx, "discarded");
    cx.update(|window, cx| window.click("cancel", cx));
    cx.run_until_parked();
    edit_list(&mut cx, "array");
    cx.update(|window, cx| {
        assert!(window.try_find(("list-item", 0_usize)).is_none());
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-s");
    wait_for_save(&editor, &cx);
    let loaded = load(&path);
    let tree = loaded.actions();
    assert_eq!(
        tree.action_parameter(tree.visible_rows()[0], "array")
            .unwrap(),
        json!({"mode":"static","value":[]})
    );
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        assert_eq!(
            tree.action_parameter(tree.visible_rows()[0], "array")
                .unwrap(),
            saved
        );
    });
}

#[gpui_kit::test]
fn parameter_switch_cases_keep_children_and_validate_both_columns(cx: &TestAppContext) {
    use action_definition::actions::{Click, Switch};
    use serde_json::json;

    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&Switch::DEFINITION, tree.root())
        .unwrap();
    let original = json!([{"name":"old","value":"1"}]);
    tree.set_action_parameter(id, "cases", original.clone())
        .unwrap();
    let default = tree.get_node(id).unwrap().children()[0];
    let first = tree.get_node(id).unwrap().children()[1];
    let fallback = tree.append_new_action(&Click::DEFINITION, default).unwrap();
    let child = tree.append_new_action(&Click::DEFINITION, first).unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    edit_list(&mut cx, "cases");
    add_list_item(&mut cx, " old ");
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("list-error");
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input(" ready ", cx));
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("list-error");
        window.input("\"ready\"", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("list-error").is_none());
        window.within(("list-item", 0_usize)).click("case-name", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("renamed", cx));
    cx.update(|window, cx| {
        window
            .within(("list-item", 0_usize))
            .click("item-expand", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("vars.number", cx));
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| {
        window.input("+ 1", cx);
        window.click("apply-expression", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("list-editor");
        assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0);
    });
    cx.update(|window, cx| window.within(("list-item", 0_usize)).click("move-down", cx));
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        let tree = panel.snapshot(cx);
        assert_eq!(
            tree.action_parameter(id, "cases").unwrap(),
            json!([
                {"name":"ready","value":"\"ready\""},
                {"name":"renamed","value":"vars.number\n+ 1"}
            ])
        );
        assert_eq!(tree.get_node(id).unwrap().children()[0], default);
        assert_eq!(tree.get_node(default).unwrap().children(), [fallback]);
        assert_eq!(tree.get_node(id).unwrap().children()[2], first);
        assert_eq!(tree.get_node(first).unwrap().children(), [child]);
    });
    edit_list(&mut cx, "cases");
    cx.update(|window, cx| {
        window
            .within(("list-item", 1_usize))
            .click("remove-item", cx);
    });
    cx.update(|window, cx| window.click("cancel", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        assert!(panel.snapshot(cx).get_node(child).is_ok());
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(tree.action_parameter(id, "cases").unwrap(), original);
        assert_eq!(tree.get_node(id).unwrap().children(), [default, first]);
        assert_eq!(tree.get_node(first).unwrap().children(), [child]);
    });
}

#[gpui_kit::test]
fn parameter_branch_list_validates_and_preserves_children_on_rename(cx: &TestAppContext) {
    use action_definition::actions::{Click, RandomBranch};
    use serde_json::json;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&RandomBranch::DEFINITION, tree.root())
        .unwrap();
    tree.set_action_parameter(id, "branches", json!(["first", "second"]))
        .unwrap();
    let first = tree.get_node(id).unwrap().children()[0];
    let child = tree.append_new_action(&Click::DEFINITION, first).unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    edit_list(&mut cx, "branches");
    add_list_item(&mut cx, " first ");
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("list-error");
        window.click("cancel", cx);
    });
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0));
    edit_list(&mut cx, "branches");
    cx.update(|window, cx| {
        window
            .within(("list-item", 0_usize))
            .click("item-value", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input(" renamed ", cx));
    cx.update(|window, cx| window.within(("list-item", 0_usize)).click("move-down", cx));
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        let tree = panel.snapshot(cx);
        assert_eq!(panel.revision(cx), 1);
        assert_eq!(
            tree.action_parameter(id, "branches").unwrap(),
            json!(["second", "renamed"])
        );
        assert_eq!(tree.get_node(id).unwrap().children()[1], first);
        assert_eq!(tree.get_node(first).unwrap().children(), [child]);
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(
            tree.action_parameter(id, "branches").unwrap(),
            json!(["first", "second"])
        );
        assert_eq!(tree.get_node(first).unwrap().children(), [child]);
    });
}

fn open_wait_inputs(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("inputs").click("edit-list", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("wait-dialog");
    });
}

fn add_wait(cx: &mut VisualTestContext, parent: usize, name: &str) {
    cx.update(|window, cx| {
        window
            .within(("wait-controls", parent))
            .click("wait-picker", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.input(name, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui_kit::test]
fn parameter_wait_group_edit_nested_apply_undo_and_save(cx: &TestAppContext) {
    use action_definition::{
        actions::{ActionInstance, Or},
        tree::{BranchKind, NodePayload, Static},
    };
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&Or::DEFINITION, tree.root())
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    open_wait_inputs(&mut cx);
    cx.update(|window, cx| {
        window
            .within(("wait-controls", 0_usize))
            .click("add-group", cx);
    });
    cx.run_until_parked();
    choose_script_item(&mut cx, "Wait for all");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(("wait-row", 1_usize));
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("wait-error");
    });
    add_wait(&mut cx, 1, "Wait until");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("condition").click("expand", cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("vars.ready", cx));
    cx.update(|window, cx| window.click("apply-input-expression", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .within(("wait-row", 2_usize))
                .try_find("timeout")
                .is_none()
        );
        window
            .within(("wait-row", 2_usize))
            .click("parameter-section-advanced", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within(("wait-row", 2_usize)).click("timeout", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("1 heure", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.cx
        .read(|cx| assert_eq!(editor.read(cx).script_panel.read(cx).revision(cx), 0));
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    let inputs = cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        let tree = panel.snapshot(cx);
        let children = tree.get_node(id).unwrap().children();
        assert_eq!(children.len(), 2);
        assert!(matches!(
            tree.get_node(children[1]).unwrap().payload(),
            NodePayload::Static(Static::Branch(BranchKind::Timeout))
        ));
        let inputs = tree.action_parameter(id, "inputs").unwrap();
        assert_eq!(inputs[0]["inputs"][0]["condition"], "vars.ready");
        assert_eq!(inputs[0]["inputs"][0]["timeout"], "1h");
        inputs
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert!(tree.get_node(id).unwrap().children().is_empty());
    });
    click_toolbar(&mut cx, "editor::Redo");
    cx.simulate_keystrokes("ctrl-s");
    let path = dir.path().join("waits.actiona");
    cx.cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait_for_save(&editor, &cx);
    cx.update(|_, cx| cx.set_global(Translations::load(Some("fr-FR")).unwrap()));
    let saved = load(&path);
    let tree = saved.actions();
    let saved_id = tree.visible_rows()[0];
    assert_eq!(tree.action_parameter(saved_id, "inputs").unwrap(), inputs);
    assert!(matches!(
        tree.get_node(saved_id)
            .unwrap()
            .payload()
            .try_as_action_ref(),
        Some(ActionInstance::Or(_))
    ));
    open_wait_inputs(&mut cx);
    cx.update(|window, cx| {
        window
            .within(("wait-row", 2_usize))
            .click("remove-item", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.click("cancel", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(tree.action_parameter(id, "inputs").unwrap(), inputs);
    });
}

#[gpui_kit::test]
fn parameter_wait_group_reorders_duplicate_handlers_and_blocks_invalid_edits(cx: &TestAppContext) {
    use action_definition::actions::{Click, Or, Wait};
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&Or::DEFINITION, tree.root())
        .unwrap();
    let wait = (Wait::DEFINITION.create_instance)();
    tree.set_action_parameter(id, "inputs", serde_json::json!([wait, wait]))
        .unwrap();
    let [a, b] = *tree.get_node(id).unwrap().children() else {
        panic!()
    };
    let handler = tree.append_new_action(&Click::DEFINITION, a).unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    open_wait_inputs(&mut cx);
    let [a_pos, b_pos] = cx.update(|window, _| {
        [1_usize, 2].map(|i| {
            window
                .within(("wait-row", i))
                .find("drag-item")
                .bounds()
                .center()
        })
    });
    cx.simulate_mouse_move(b_pos, None, Modifiers::default());
    cx.simulate_mouse_down(b_pos, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_mouse_move(a_pos, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_mouse_up(a_pos, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.find(("wait-row", 2_usize)).bounds().top()
                < window.find(("wait-row", 1_usize)).bounds().top()
        );
        window.within(("wait-row", 2_usize)).click("move-down", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.within(("wait-row", 2_usize)).click("move-up", cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        let tree = panel.snapshot(cx);
        assert_eq!(tree.get_node(id).unwrap().children(), [b, a]);
        assert_eq!(tree.get_node(a).unwrap().children(), [handler]);
    });
    open_wait_inputs(&mut cx);
    cx.update(|window, cx| {
        for id in [1_usize, 2] {
            window.within(("wait-row", id)).find("duration");
        }
        window
            .within(("wait-row", 2_usize))
            .click("toggle-card", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .within(("wait-row", 2_usize))
                .try_find("duration")
                .is_none()
        );
        window.within(("wait-row", 1_usize)).click("duration", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("invalid", cx));
    cx.update(|window, cx| window.click("apply", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("wait-dialog");
        window.click("cancel", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("wait-dialog").is_none());
    });
    click_toolbar(&mut cx, "editor::Undo");
    cx.cx.read(|cx| {
        let tree = editor.read(cx).script_panel.read(cx).snapshot(cx);
        assert_eq!(tree.get_node(id).unwrap().children(), [a, b]);
    });
}

#[gpui_kit::test]
fn parameter_wait_group_fits_its_content(cx: &TestAppContext) {
    use action_definition::actions::And;
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    tree.append_new_action(&And::DEFINITION, tree.root())
        .unwrap();
    let (_editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    open_wait_inputs(&mut cx);
    let height = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("wait-dialog").bounds().size.height
        })
    };
    let empty = height(&mut cx);
    add_wait(&mut cx, 0, "Wait until");
    let expanded = height(&mut cx);
    let row = ("wait-row", 1_usize);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("wait-conditions").bounds().size.height,
            window.find(row).bounds().size.height
        );
        window.within(row).click("toggle-card", cx);
    });
    let collapsed = height(&mut cx);
    assert!(empty < collapsed && collapsed < expanded);
    cx.update(|window, cx| window.within(row).click("remove-item", cx));
    assert_eq!(height(&mut cx), empty);
}

#[gpui_kit::test]
fn parameter_wait_group_cards_keep_separate_drafts_and_reveal_new_conditions(cx: &TestAppContext) {
    use action_definition::actions::{And, WaitUntil};
    let dir = tempdir().unwrap();
    let mut script = Script::new();
    let tree = script.actions_mut();
    let id = tree
        .append_new_action(&And::DEFINITION, tree.root())
        .unwrap();
    let wait = (WaitUntil::DEFINITION.create_instance)();
    tree.set_action_parameter(id, "inputs", serde_json::json!([wait, wait]))
        .unwrap();
    let (editor, mut cx) = fixture(cx, dir.path(), script);
    cx.update(|window, cx| window.click(("script-row", 0_usize), cx));
    open_wait_inputs(&mut cx);
    let first = ("wait-row", 1_usize);
    let second = ("wait-row", 2_usize);
    cx.update(|window, cx| window.within(first).click("parameter-section-advanced", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within(first).find("timeout");
        assert!(window.within(second).try_find("timeout").is_none());
        window.within(first).click("poll_interval", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("3 s", cx));
    cx.update(|window, cx| window.within(first).click("toggle-card", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.within(first).try_find("poll_interval").is_none());
        window
            .within(second)
            .click("parameter-section-advanced", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within(second).click("poll_interval", cx);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| window.input("4 s", cx));
    for _ in 0..3 {
        add_wait(&mut cx, 0, "Wait until");
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        let viewport = window.find("wait-conditions").bounds();
        let card = window.find(("wait-row", 5_usize)).bounds();
        assert!(viewport.contains(&card.center()), "{viewport:?} {card:?}");
        assert!(window.find(first).bounds().top() < viewport.top());
        let controls = window.find(("wait-controls", 0_usize)).bounds();
        assert!(controls.top() >= viewport.bottom());
        assert!(window.find("apply").bounds().bottom() <= window.viewport_size().height);
        window.click("apply", cx);
    });
    cx.run_until_parked();
    cx.cx.read(|cx| {
        let panel = editor.read(cx).script_panel.read(cx);
        assert_eq!(panel.revision(cx), 1);
        let inputs = panel.snapshot(cx).action_parameter(id, "inputs").unwrap();
        assert_eq!(inputs.as_array().unwrap().len(), 5);
        assert_eq!(inputs[0]["poll_interval"]["value"], "3s");
        assert_eq!(inputs[1]["poll_interval"]["value"], "4s");
    });
}

#[gpui_kit::test]
fn window_menu_toggles_side_panels_without_discarding_edits(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    edit_label(&mut cx, "preserved");
    for (kind, keys) in [
        (PanelKind::Actions, "alt-w a"),
        (PanelKind::Parameters, "alt-w p"),
    ] {
        for hidden in [true, false] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                assert_eq!(
                    editor
                        .update(cx, |editor, cx| editor.collect_state(window, cx))
                        .hidden_panels
                        .contains(&kind),
                    hidden
                );
                assert_eq!(
                    window.try_find(("detach-panel", kind as usize)).is_none(),
                    hidden,
                    "{kind:?}"
                );
                assert!(
                    editor
                        .read(cx)
                        .script_panel
                        .read(cx)
                        .snapshot(cx)
                        .node_by_label("preserved")
                        .is_some()
                );
            });
        }
    }
}

#[gpui_kit::test]
fn panel_header_detaches_docks_and_closes(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    for kind in [PanelKind::Actions, PanelKind::Parameters] {
        let ix = kind as usize;
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("detach-panel", ix), cx);
        });
        cx.run_until_parked();
        let handle = cx.cx.read(|cx| editor.read(cx).panels.detached[&kind]);
        cx.cx.update(|cx| {
            handle
                .update(cx, |_, window, cx| {
                    window.render_frame(cx);
                    window.click(("dock-panel", ix), cx);
                })
                .unwrap();
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(editor.read(cx).panels.detached.is_empty());
            window.render_frame(cx);
            window.click(("close-panel", ix), cx);
        });
        cx.run_until_parked();
        cx.cx
            .read(|cx| assert!(editor.read(cx).panels.hidden.contains(&kind)));
    }
}

#[gpui_kit::test]
fn detached_panels_share_selection_edits_and_shortcuts(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (editor, mut main) = sample_fixture(cx, dir.path());
    let mut detach = |kind| {
        main.update(|window, cx| {
            window.render_frame(cx);
            window.click(("detach-panel", kind as usize), cx);
        });
        main.run_until_parked();
        let handle = cx.read(|cx| editor.read(cx).panels.detached[&kind]);
        VisualTestContext::from_window(handle, cx)
    };
    let mut actions = detach(PanelKind::Actions);
    let mut parameters = detach(PanelKind::Parameters);
    search_actions(&mut actions, "click");

    let revision = || cx.read(|cx| editor.read(cx).script_panel.read(cx).revision(cx));
    actions.update(|window, cx| {
        window.render_frame(cx);
        window.double_click("click", cx);
    });
    actions.run_until_parked();
    assert_eq!(revision(), 1);
    parameters.update(|window, cx| {
        window.render_frame(cx);
        window.click("pause_before", cx);
        window.input("5s", cx);
    });
    parameters.simulate_keystrokes("enter");
    parameters.run_until_parked();
    assert_eq!(revision(), 2);
    main.update(|window, cx| {
        window.render_frame(cx);
        window.click(("script-row", 0_usize), cx);
    });
    main.simulate_keystrokes("ctrl-z");
    main.run_until_parked();
    assert_eq!(revision(), 1);
    let kind = PanelKind::Parameters;
    parameters.update(|window, cx| {
        window.render_frame(cx);
        window.click(("close-panel", kind as usize), cx);
    });
    main.run_until_parked();
    cx.read(|cx| assert!(editor.read(cx).panels.hidden.contains(&kind)));
    main.simulate_keystrokes("alt-w p");
    main.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("detach-panel", kind as usize)).is_some());
        assert!(!editor.read(cx).panels.detached.contains_key(&kind));
        editor.update(cx, |editor, cx| editor.close_panels(cx));
    });
}

#[gpui_kit::test]
fn script_has_no_detach_or_close_controls(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (_editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("script-row", 0_usize)).is_some());
        for control in ["detach-panel", "close-panel"] {
            assert!(
                window
                    .try_find((control, PanelKind::Script as usize))
                    .is_none()
            );
        }
    });
}

#[gpui_kit::test]
fn drag_side_panel_to_tab(cx: &TestAppContext) {
    drag_side_panel(cx, false);
}

#[gpui_kit::test]
fn drag_side_panel_to_split(cx: &TestAppContext) {
    drag_side_panel(cx, true);
}

fn drag_side_panel(cx: &TestAppContext, split: bool) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    cx.update(|window, cx| {
        let handle = window
            .find(("detach-panel", PanelKind::Actions as usize))
            .bounds()
            .center();
        let table = window.find("table").bounds();
        let from = point(handle.x / 2., handle.y);
        let to = if split {
            point(table.center().x, table.bottom() - px(15.))
        } else {
            point(table.center().x, handle.y)
        };
        window.drag(from, to, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let state = editor.read(cx).dock_area.read(cx).dump(cx);
        assert_eq!(state.center.children.len(), 2, "{state:?}");
        assert_eq!(window.try_find("table").is_some(), split, "{state:?}");
        assert!(
            window
                .try_find(("detach-panel", PanelKind::Actions as usize))
                .is_some()
        );
    });
}

#[gpui_kit::test]
fn drag_script_into_tabs_then_split_it_out(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    let actions = ("detach-panel", PanelKind::Actions as usize);
    let parameters = ("detach-panel", PanelKind::Parameters as usize);
    cx.update(|window, cx| {
        let handle = window.find(actions).bounds().center();
        let from = point(window.find("table").bounds().center().x, handle.y);
        window.drag(from, point(handle.x / 2., handle.y), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let state = editor.read(cx).dock_area.read(cx).dump(cx);
        assert_eq!(state.center.children.len(), 2, "{state:?}");
        assert_eq!(state.center.children[0].children.len(), 2);
        assert!(window.try_find(actions).is_none());
        assert!(window.try_find("table").is_some());
        assert!(
            window
                .try_find(("close-panel", PanelKind::Script as usize))
                .is_none()
        );
        let handle = window.find(parameters).bounds().center();
        let from = point(window.find("table").bounds().center().x, handle.y);
        window.drag(from, point(handle.x, px(300.)), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let state = editor.read(cx).dock_area.read(cx).dump(cx);
        assert_eq!(state.center.children.len(), 3, "{state:?}");
        assert!(window.find("table").bounds().left() > window.find(parameters).bounds().center().x);
        assert!(window.try_find(actions).is_some());
    });
}

#[gpui_kit::test]
fn drag_parameters_before_script(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (_editor, mut cx) = sample_fixture(cx, dir.path());
    let parameters = ("detach-panel", PanelKind::Parameters as usize);
    cx.update(|window, cx| {
        let handle = window.find(parameters).bounds().center();
        let table = window.find("table").bounds();
        let from = point(handle.x - px(100.), handle.y);
        window.drag(from, point(table.left() + px(15.), table.center().y), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find(parameters).bounds().center().x < window.find("table").bounds().left());
    });
}

#[gpui_kit::test]
fn detached_panel_survives_restart_until_docked(cx: &TestAppContext) {
    use super::PanelKind;
    let dir = tempdir().unwrap();
    let (editor, mut main) = fixture(cx, dir.path(), Script::new());
    let kind = PanelKind::Parameters;
    main.simulate_keystrokes("alt-w a");
    main.update(|window, cx| {
        window.render_frame(cx);
        window.click(("detach-panel", kind as usize), cx);
    });
    main.run_until_parked();
    let state = main.update(|window, cx| {
        let state = editor.update(cx, |editor, cx| {
            let state = editor.collect_state(window, cx);
            editor.close_panels(cx);
            state
        });
        window.remove_window();
        state
    });
    let bounds = state.detached_panels[&kind];
    let state = block_on(Compat::new(async {
        Store::new(dir.path().to_owned(), "editor-state.toml")
            .replace(state)
            .await
            .unwrap();
        let store = Store::<EditorState>::new(dir.path().to_owned(), "editor-state.toml");
        store.load().await.unwrap();
        store.with(Clone::clone)
    }));
    let (editor, mut main) = open_fixture(cx, dir.path(), Script::new(), state);
    main.run_until_parked();
    let handle = main.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("detach-panel", kind as usize)).is_none());
        let state = editor.update(cx, |editor, cx| editor.collect_state(window, cx));
        assert_eq!(state.detached_panels[&kind], bounds);
        assert!(state.hidden_panels.contains(&PanelKind::Actions));
        editor.read(cx).panels.detached[&kind]
    });
    cx.update(|cx| {
        handle
            .update(cx, |_, window, cx| {
                window.render_frame(cx);
                window.click(("dock-panel", kind as usize), cx);
            })
            .unwrap();
    });
    main.run_until_parked();
    main.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("detach-panel", kind as usize)).is_some());
        assert!(
            editor
                .update(cx, |editor, cx| editor.collect_state(window, cx))
                .detached_panels
                .is_empty()
        );
    });
}

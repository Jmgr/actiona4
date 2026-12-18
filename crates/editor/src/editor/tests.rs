use std::{fs, path::Path};

use action_definition::tree::ActionTree;
use async_compat::Compat;
use config::Store;
use file_format::Script;
use futures::executor::block_on;
use gpui_kit::{
    AppContext as _, Bounds, Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton,
    TestAppContext, VisualTestContext, WindowBounds, WindowOptions, point, px, size,
    test::{ClickOptions, TestWindowExt as _},
};
use tempfile::tempdir;
use tokio::sync::mpsc;

use super::{ClearRecentScripts, Editor, OpenRecentScript, Redo, SaveScriptCopyAs, Undo};
use crate::{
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
    let settings = EditorSettingsSaver::new(
        Store::new(directory.to_owned(), "editor-settings.toml"),
        Store::new(directory.to_owned(), "settings.toml"),
    );
    let (window, editor) = cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(Translations::load(Some("en-US")).unwrap());
        KeyboardShortcuts::load(&ShortcutOverrides::new(), cx).install(cx);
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
            |window, cx| {
                cx.new(|cx| Editor::new(window, cx, settings, EditorState::default(), script))
            },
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
    block_on(Compat::new(Script::load(path, mpsc::unbounded_channel().0))).unwrap()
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
        let state = editor.read(cx).collect_state(window, cx);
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
                editor.read(cx).collect_state(window, cx).toolbar_hidden,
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
fn script_menu_cuts_branch_contents_and_pastes_before_an_action(cx: &TestAppContext) {
    let dir = tempdir().unwrap();
    let (editor, mut cx) = sample_fixture(cx, dir.path());
    assert_eq!(
        script_menu(&mut cx, 1),
        [
            "Cut contents",
            "Copy contents",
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
        ["Paste into branch", "Edit label", "Edit comment"]
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(
        script_menu(&mut cx, 0),
        [
            "Cut",
            "Copy",
            "Paste before",
            "Duplicate",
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
        ["Cut", "Copy", "Duplicate", "Delete"]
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
        ["Copy", "Edit label", "Edit comment"]
    );
    cx.simulate_keystrokes("escape enter");
    cx.run_until_parked();
    assert_eq!(
        script_menu(&mut cx, 3),
        ["Paste into branch", "Edit label", "Edit comment"]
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

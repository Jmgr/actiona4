#![allow(clippy::derive_partial_eq_without_eq)] // due to gpui_kit::actions!

use std::path::{Path, PathBuf};

use file_format::database::ReadWriteDatabase;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyBinding, ModifiersChangedEvent, MouseButton, MouseDownEvent, ParentElement as _,
    PromptButton, PromptLevel, Render, Styled as _, TaskExt, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        dock::{DockArea, DockLayout, DockPlacement, DockSkin, panel_handle},
        status_bar::StatusBar,
    },
    div, px,
};

use crate::{
    action_list::ActionListPanel,
    command_palette::CommandPalette,
    menubar::{MenuBar, MenuBarEntry, MenuBarItem},
    script_panel::ScriptPanel,
    settings::{
        EditorSettingsSaver, ScriptColumnLayout,
        dialog::{SettingsDialog, UndoHistoryLimitChanged},
    },
    translations::Translations,
};

gpui_kit::actions!(
    editor,
    [
        // File
        NewScript,
        OpenScript,
        SaveScript,
        SaveScriptAs,
        SaveScriptCopyAs,
        Quit,
        // Edit
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        SelectAll,
        SelectNone,
        InvertSelection,
        Execute,
        ExecuteSelection,
        DeleteAction,
        MoveUp,
        MoveDown,
        // Tools
        OpenCommandPalette,
        Settings,
        // Script
        Parameters,
        Resources,
        ScriptSettings,
        // Window
        NewActionWindow,
        ConsoleWindow,
        ToolbarWindow,
        // ?
        Help,
        About,
    ]
);

#[derive(gpui_kit::Action, Clone, Debug, Eq, PartialEq)]
#[action(namespace = editor, no_json)]
struct OpenRecentScript {
    path: PathBuf,
}

pub struct Editor {
    menu_bar: Entity<MenuBar>,
    focus: FocusHandle,
    settings_dialog: Entity<SettingsDialog>,
    command_palette: Entity<CommandPalette>,
    script_panel: Entity<ScriptPanel>,
    dock_area: Entity<DockArea>,
    edited: bool,
    close_prompt_open: bool,
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &OpenScript, _, _| {
                // open
            }))
            .on_action(cx.listener(|_, _: &OpenRecentScript, _, _| {
                // open recent
            }))
            .on_action(cx.listener(Self::on_new_script))
            .on_action(cx.listener(Self::on_save_script))
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(|editor, _: &Undo, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.restore_history(false, cx));
            }))
            .on_action(cx.listener(|editor, _: &Redo, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.restore_history(true, cx));
            }))
            .on_action(cx.listener(|editor, _: &SelectAll, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.select_all(cx));
            }))
            .on_action(cx.listener(|editor, _: &SelectNone, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.clear_selection(cx));
            }))
            .on_action(cx.listener(|editor, _: &InvertSelection, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.invert_selection(cx));
            }))
            .on_action(cx.listener(|editor, _: &DeleteAction, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.delete_selected_actions(cx));
            }))
            .on_action(cx.listener(|editor, _: &MoveUp, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.move_selected_actions(false, cx));
            }))
            .on_action(cx.listener(|editor, _: &MoveDown, _, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.move_selected_actions(true, cx));
            }))
            .on_action(cx.listener(|editor, _: &Settings, window, cx| {
                editor
                    .settings_dialog
                    .update(cx, |dialog, cx| dialog.open(window, cx));
            }))
            .on_action(cx.listener(|editor, _: &OpenCommandPalette, window, cx| {
                editor
                    .command_palette
                    .update(cx, |dialog, cx| dialog.open(window, cx));
            }))
            .on_modifiers_changed(cx.listener(|editor, _: &ModifiersChangedEvent, _, cx| {
                editor.menu_bar.update(cx, |_, cx| cx.notify());
            }))
            .child(
                div()
                    .h_8()
                    .w_full()
                    .flex_shrink_0()
                    .child(self.menu_bar.clone()),
            )
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .capture_any_mouse_down(cx.listener(|editor, event: &MouseDownEvent, _, cx| {
                        if event.button == MouseButton::Left
                            && !editor.script_panel.read(cx).contains_point(event.position)
                        {
                            editor
                                .script_panel
                                .update(cx, |panel, cx| panel.clear_selection(cx));
                        }
                    }))
                    .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
                    .child(
                        StatusBar::new()
                            .left(cx.global::<Translations>().text("editor-status-sample"))
                            .flex_shrink_0(),
                    ),
            )
    }
}

impl Editor {
    fn mark_document_as_edited(&mut self, edited: bool, cx: &mut Context<Self>) {
        self.edited = edited;
        cx.notify();
    }

    fn on_new_script(
        _editor: &mut Self,
        _action: &NewScript,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // TMP
        cx.spawn(async move |editor, task_cx| -> gpui_kit::Result<()> {
            editor.update(task_cx, |editor, cx: &mut Context<Self>| {
                editor.mark_document_as_edited(true, cx);
            })?;

            Ok(())
        })
        .detach_and_log_err(cx);
        // TODO
    }

    fn on_save_script(
        _editor: &mut Self,
        _action: &SaveScript,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = cx.prompt_for_new_path(Path::new("."), Some("Untitled.actiona"));

        cx.spawn(async move |editor, task_cx| -> gpui_kit::Result<()> {
            match selection.await {
                Ok(Ok(Some(path))) => {
                    // Pass this path to your Save As code.
                    println!("Save destination: {}", path.display());
                    let _ = editor.update(task_cx, |editor, cx| {
                        editor.edited = false;
                        cx.notify();
                    });
                }
                Ok(Ok(None)) => {} // User cancelled.
                Ok(Err(error)) => eprintln!("Save dialog failed: {error}"),
                Err(error) => eprintln!("Save dialog closed without a result: {error}"),
            }

            editor.update(task_cx, |editor, cx: &mut Context<Self>| {
                editor.mark_document_as_edited(false, cx);
            })?;

            Ok(())
        })
        .detach_and_log_err(cx);
    }

    fn on_quit(&mut self, _action: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirm_close(window, cx) {
            cx.quit();
        }
    }

    /// Returns whether the window can close immediately. A pending prompt handles the decision later.
    pub(crate) fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.close_prompt_open {
            return false;
        }
        if !self.edited {
            return true;
        }

        self.close_prompt_open = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            "Save changes before quitting?",
            None,
            &[
                PromptButton::ok("Save"),
                PromptButton::new("Discard"),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );

        cx.spawn(async move |editor, task_cx| {
            let answer = answer.await;
            if editor
                .update(task_cx, |editor, _| editor.close_prompt_open = false)
                .is_err()
            {
                return;
            }

            todo!();
            /*
            match answer {
                Ok(0) => {
                    // Await the save here. Quit only after it succeeds.
                }
                Ok(1) => task_cx.update(|app| app.quit()),
                _ => {}
            }
            */
        })
        .detach();
        false
    }

    pub fn close_settings(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let dialog = editor.read(cx).settings_dialog.clone();
        dialog.update(cx, |dialog, cx| dialog.close(window, cx));
    }

    pub fn collect_script_column_layout(&self, cx: &App) -> Vec<ScriptColumnLayout> {
        self.script_panel.read(cx).collect_column_layout(cx)
    }

    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        settings_saver: EditorSettingsSaver,
        script_columns: &[ScriptColumnLayout],
    ) -> Self {
        let script_context = Some(ScriptPanel::KEY_CONTEXT);
        cx.bind_keys([
            KeyBinding::new("ctrl-n", NewScript, None),
            KeyBinding::new("ctrl-o", OpenScript, None),
            KeyBinding::new("ctrl-s", SaveScript, None),
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("ctrl-z", Undo, script_context),
            KeyBinding::new("ctrl-y", Redo, script_context),
            KeyBinding::new("ctrl-a", SelectAll, script_context),
            KeyBinding::new("ctrl-shift-a", SelectNone, script_context),
            KeyBinding::new("ctrl-i", InvertSelection, script_context),
            KeyBinding::new("delete", DeleteAction, script_context),
            KeyBinding::new("pageup", MoveUp, script_context),
            KeyBinding::new("pagedown", MoveDown, script_context),
            KeyBinding::new("ctrl-,", Settings, None),
            KeyBinding::new("ctrl-shift-p", OpenCommandPalette, None),
        ]);

        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let actions = cx.new(|cx| ActionListPanel::new(window, cx));
        let undo_history_limit = settings_saver
            .editor
            .with(|settings| settings.undo_history_limit);
        let script_panel =
            cx.new(|cx| ScriptPanel::new(window, cx, script_columns, undo_history_limit));
        let settings_dialog = cx.new(|cx| SettingsDialog::new(settings_saver, window, cx));
        cx.subscribe(
            &settings_dialog,
            |editor, _, event: &UndoHistoryLimitChanged, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.set_undo_history_limit(event.0, cx));
            },
        )
        .detach();
        let menu_script_panel = script_panel.clone();
        let menu_bar = MenuBar::new(window, cx, move |translations| {
            Self::menu_entries(translations, &menu_script_panel)
        });
        let command_palette = cx.new(|_| CommandPalette::new(menu_bar.clone(), focus.clone()));
        let (dock_area, _) = DockSkin::dock_area("actiona-editor", None, window, cx);
        dock_area.update(cx, |area, cx| {
            let center = DockLayout::tabs().panel_view(panel_handle(script_panel.clone()), cx);
            let left = DockLayout::tabs().panel_view(panel_handle(actions), cx);

            area.set_center(center, window, cx);
            area.set_dock(DockPlacement::Left, left, window, cx);
            area.set_dock_size(DockPlacement::Left, px(256.), window, cx);
        });

        Self {
            menu_bar,
            focus,
            settings_dialog,
            command_palette,
            script_panel,
            dock_area,
            edited: false,
            close_prompt_open: false,
        }
    }

    fn menu_entries(
        translations: &Translations,
        script_panel: &Entity<ScriptPanel>,
    ) -> Vec<MenuBarEntry> {
        let delete_panel = script_panel.clone();
        let move_up_panel = script_panel.clone();
        let move_down_panel = script_panel.clone();
        let undo_panel = script_panel.clone();
        let redo_panel = script_panel.clone();
        let undo_label_panel = script_panel.clone();
        let redo_label_panel = script_panel.clone();
        vec![
            MenuBarEntry::new(
                "editor-menu-file",
                translations,
                [
                    MenuBarItem::new("editor-menu-file-new", translations, NewScript)
                        .with_icon(IconName::FilePlus)
                        .in_palette(),
                    MenuBarItem::new("editor-menu-file-open", translations, OpenScript)
                        .with_icon(IconName::FolderOpen),
                    MenuBarItem::submenu("editor-menu-file-recent", translations, |_| vec![]),
                    MenuBarItem::new("editor-menu-file-save", translations, SaveScript)
                        .with_icon(IconName::Save)
                        .in_palette(),
                    MenuBarItem::new("editor-menu-file-save-as", translations, SaveScriptAs)
                        .with_icon(IconName::Save),
                    MenuBarItem::separator(),
                    MenuBarItem::new("editor-menu-file-quit", translations, Quit)
                        .with_icon(IconName::LogOut)
                        .in_palette(),
                ],
            ),
            MenuBarEntry::new(
                "editor-menu-edit",
                translations,
                [
                    MenuBarItem::new("editor-menu-edit-undo", translations, Undo)
                        .with_icon(IconName::Undo)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .with_dynamic_label(move |cx| {
                            undo_label_panel.read(cx).history_label(false, cx)
                        })
                        .enabled_when(move |cx| undo_panel.read(cx).can_undo(cx))
                        .in_palette(),
                    MenuBarItem::new("editor-menu-edit-redo", translations, Redo)
                        .with_icon(IconName::Redo)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .with_dynamic_label(move |cx| {
                            redo_label_panel.read(cx).history_label(true, cx)
                        })
                        .enabled_when(move |cx| redo_panel.read(cx).can_redo(cx))
                        .in_palette(),
                    MenuBarItem::separator(),
                    MenuBarItem::new("editor-menu-edit-select-all", translations, SelectAll)
                        .with_icon(IconName::SquareCheck)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .in_palette(),
                    MenuBarItem::new("editor-menu-edit-select-none", translations, SelectNone)
                        .with_icon(IconName::SquareDashed)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .in_palette(),
                    MenuBarItem::new(
                        "editor-menu-edit-invert-selection",
                        translations,
                        InvertSelection,
                    )
                    .with_icon(IconName::ArrowLeftRight)
                    .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                    .in_palette(),
                    MenuBarItem::separator(),
                    MenuBarItem::new("editor-menu-edit-delete-action", translations, DeleteAction)
                        .with_icon(IconName::Trash)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .enabled_when(move |cx| {
                            delete_panel.read(cx).can_delete_selected_actions(cx)
                        })
                        .in_palette(),
                    MenuBarItem::new("editor-menu-edit-move-up", translations, MoveUp)
                        .with_icon(IconName::ArrowUp)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .enabled_when(move |cx| {
                            move_up_panel.read(cx).can_move_selected_actions(false, cx)
                        })
                        .in_palette(),
                    MenuBarItem::new("editor-menu-edit-move-down", translations, MoveDown)
                        .with_icon(IconName::ArrowDown)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .enabled_when(move |cx| {
                            move_down_panel.read(cx).can_move_selected_actions(true, cx)
                        })
                        .in_palette(),
                ],
            ),
            MenuBarEntry::new(
                "editor-menu-tools",
                translations,
                [
                    MenuBarItem::new(
                        "editor-menu-tools-command-palette",
                        translations,
                        OpenCommandPalette,
                    ),
                    MenuBarItem::new("editor-menu-tools-settings", translations, Settings)
                        .in_palette(),
                ],
            ),
            MenuBarEntry::new("editor-menu-script", translations, []),
            MenuBarEntry::new("editor-menu-window", translations, []),
            MenuBarEntry::new("editor-menu-help", translations, []),
        ]
    }
}

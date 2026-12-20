#![allow(clippy::derive_partial_eq_without_eq)] // due to gpui_kit::actions!

mod open;
mod recent;
mod save;

use std::path::PathBuf;

use file_format::Script;
use gpui_kit::{
    App, AppContext as _, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement as _,
    IntoElement, ModifiersChangedEvent, MouseDownEvent, ParentElement as _, PlatformInput, Render,
    Styled as _, WeakEntity, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        dock::{DockArea, DockLayout, DockPlacement, DockSkin, panel_handle},
        status_bar::StatusBar,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use self::recent::RecentScripts;
use crate::{
    action_list::{ActionActivated, ActionListPanel},
    command_palette::CommandPalette,
    menubar::{CommandToolbar, MenuBar, MenuBarEntry, MenuBarItem},
    parameters_panel::ParametersPanel,
    script_panel::{ClipboardCommand, ScriptPanel},
    settings::{
        EditorSettingsSaver, EditorState,
        dialog::{LimitChanged, SettingsDialog},
    },
    shortcuts::{EDITOR_CONTEXT, dialog::ShortcutDialog},
    translations::Translations,
};

gpui_kit::actions!(
    editor,
    [
        // File
        NewScript,
        OpenScript,
        ClearRecentScripts,
        SaveScript,
        SaveScriptAs,
        SaveScriptCopyAs,
        Quit,
        // Edit
        Undo,
        Redo,
        FocusScriptFilter,
        Cut,
        Copy,
        Paste,
        Duplicate,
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
        OpenKeyboardShortcuts,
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
    toolbar_hidden: bool,
    focus: FocusHandle,
    settings_dialog: Entity<SettingsDialog>,
    shortcut_dialog: Entity<ShortcutDialog>,
    command_palette: Entity<CommandPalette>,
    script_panel: Entity<ScriptPanel>,
    parameters_panel: Entity<ParametersPanel>,
    dock_area: Entity<DockArea>,
    script: Script,
    recent: Entity<RecentScripts>,
    saved_revision: u64,
    pending_save: Option<save::PendingSave>,
    opening: bool,
    unsaved_prompt_open: bool,
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .key_context(EDITOR_CONTEXT)
            .track_focus(&self.focus)
            // GPUI leaves keyboard hover suppression active on native file drags.
            // Forward the first move as pointer input so on_drop can hit-test the editor.
            .on_drag_move::<ExternalPaths>(|event, window, cx| {
                if window.last_input_was_keyboard() {
                    let movement = event.event.clone();
                    window.defer(cx, move |window, cx| {
                        if cx.has_active_drag() {
                            window.dispatch_event(PlatformInput::MouseMove(movement), cx);
                        }
                    });
                }
            })
            .on_drop(cx.listener(Self::on_file_drop))
            .on_action(cx.listener(|editor, _: &NewScript, window, cx| {
                if editor.can_replace(window, cx) {
                    editor.request_replace(open::Replacement::default(), window, cx);
                }
            }))
            .on_action(cx.listener(|editor, _: &ClearRecentScripts, _, cx| {
                editor.recent.update(cx, |recent, _| recent.paths.clear());
            }))
            .on_action(cx.listener(|editor, _: &OpenScript, window, cx| {
                editor.open_script(None, window, cx);
            }))
            .on_action(
                cx.listener(|editor, action: &OpenRecentScript, window, cx| {
                    editor.open_script(Some(action.path.clone()), window, cx);
                }),
            )
            .on_action(cx.listener(|editor, _: &SaveScript, window, cx| {
                editor.save_script(save::SaveMode::Save, None, window, cx);
            }))
            .on_action(cx.listener(|editor, _: &SaveScriptAs, window, cx| {
                editor.save_script(save::SaveMode::SaveAs, None, window, cx);
            }))
            .on_action(cx.listener(|editor, _: &SaveScriptCopyAs, window, cx| {
                editor.save_script(save::SaveMode::CopyAs, None, window, cx);
            }))
            .on_action(cx.listener(|editor, _: &ToolbarWindow, _, cx| {
                editor.toolbar_hidden = !editor.toolbar_hidden;
                cx.notify();
            }))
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
            .on_action(cx.listener(|editor, _: &FocusScriptFilter, window, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.focus_filter(window, cx));
            }))
            .on_action(cx.listener(|editor, _: &Cut, window, cx| {
                editor.script_panel.update(cx, |panel, cx| {
                    panel.run_clipboard(ClipboardCommand::Cut, window, cx);
                });
            }))
            .on_action(cx.listener(|editor, _: &Copy, window, cx| {
                editor.script_panel.update(cx, |panel, cx| {
                    panel.run_clipboard(ClipboardCommand::Copy, window, cx);
                });
            }))
            .on_action(cx.listener(|editor, _: &Paste, window, cx| {
                editor.script_panel.update(cx, |panel, cx| {
                    panel.run_clipboard(ClipboardCommand::Paste, window, cx);
                });
            }))
            .on_action(cx.listener(|editor, _: &Duplicate, window, cx| {
                editor.script_panel.update(cx, |panel, cx| {
                    panel.run_clipboard(ClipboardCommand::Duplicate, window, cx);
                });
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
            .on_action(cx.listener(|editor, _: &DeleteAction, window, cx| {
                editor
                    .script_panel
                    .update(cx, |panel, cx| panel.delete_selected_actions(window, cx));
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
            .on_action(
                cx.listener(|editor, _: &OpenKeyboardShortcuts, window, cx| {
                    editor
                        .shortcut_dialog
                        .update(cx, |dialog, cx| dialog.open(window, cx));
                }),
            )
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
            .when(!self.toolbar_hidden, |editor| {
                editor.child(CommandToolbar {
                    menu_bar: self.menu_bar.clone(),
                    editor_focus: self.focus.clone(),
                })
            })
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .capture_any_mouse_down(cx.listener(
                        |editor, event: &MouseDownEvent, window, cx| {
                            if editor.script_panel.read(cx).contains_point(event.position)
                                && !editor
                                    .parameters_panel
                                    .update(cx, |panel, cx| panel.commit(window, cx))
                            {
                                cx.stop_propagation();
                                window.prevent_default();
                            }
                        },
                    ))
                    .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
                    .child(StatusBar::new().left(self.file_status(cx)).flex_shrink_0()),
            )
    }
}

impl Editor {
    const fn file_commands_available(&self) -> bool {
        !self.opening && !self.unsaved_prompt_open && self.pending_save.is_none()
    }

    fn on_quit(&mut self, _action: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirm_close(window, cx) {
            cx.quit();
        }
    }

    pub fn close_settings(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let dialog = editor.read(cx).settings_dialog.clone();
        dialog.update(cx, |dialog, cx| dialog.close(window, cx));
    }

    pub fn collect_state(&self, window: &Window, cx: &App) -> EditorState {
        EditorState {
            toolbar_hidden: self.toolbar_hidden,
            window_bounds: Some(window.window_bounds().into()),
            script_columns: self.script_panel.read(cx).collect_column_layout(cx),
            recent_files: self.recent.read(cx).paths.clone(),
        }
    }

    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        settings_saver: EditorSettingsSaver,
        state: EditorState,
        script: Script,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let actions = cx.new(|cx| ActionListPanel::new(window, cx));
        cx.subscribe_in(
            &actions,
            window,
            |editor, _, event: &ActionActivated, window, cx| {
                if editor.commit_edit(window, cx) {
                    editor.script_panel.update(cx, |panel, cx| {
                        panel.append_action(event.0, window, cx);
                    });
                }
            },
        )
        .detach();
        let (undo_history_limit, recent_limit) = settings_saver
            .editor
            .with(|settings| (settings.undo_history_limit, settings.max_recent_files));
        let recent = cx.new(|_| RecentScripts::new(state.recent_files, recent_limit));
        let script_panel = cx.new(|cx| {
            ScriptPanel::new(
                window,
                cx,
                script.actions().clone(),
                &state.script_columns,
                undo_history_limit,
            )
        });
        cx.observe_in(&script_panel, window, |editor, _, window, cx| {
            editor.update_title(window, cx);
            cx.notify();
        })
        .detach();
        cx.observe_global_in::<Translations>(window, |editor, window, cx| {
            editor.update_title(window, cx);
            cx.notify();
        })
        .detach();
        let shortcut_dialog =
            cx.new(|cx| ShortcutDialog::new(settings_saver.editor.clone(), window, cx));
        let settings_dialog = cx.new(|cx| SettingsDialog::new(settings_saver, window, cx));
        cx.subscribe(
            &settings_dialog,
            |editor, _, event: &LimitChanged, cx| match *event {
                LimitChanged::UndoHistory(limit) => editor
                    .script_panel
                    .update(cx, |panel, cx| panel.set_undo_history_limit(limit, cx)),
                LimitChanged::RecentFiles(limit) => editor
                    .recent
                    .update(cx, |recent, _| recent.set_limit(limit)),
            },
        )
        .detach();
        let menu_editor = cx.weak_entity();
        let menu_recent = recent.clone();
        let menu_script_panel = script_panel.clone();
        let menu_bar = MenuBar::new(window, cx, move |translations| {
            Self::menu_entries(
                translations,
                &menu_script_panel,
                menu_recent.clone(),
                menu_editor.clone(),
            )
        });
        let command_palette = cx.new(|_| CommandPalette::new(menu_bar.clone(), focus.clone()));
        let parameters_panel = cx.new(|cx| ParametersPanel::new(script_panel.clone(), window, cx));
        let (dock_area, _) = DockSkin::dock_area("actiona-editor", None, window, cx);
        dock_area.update(cx, |area, cx| {
            let center = DockLayout::tabs().panel_view(panel_handle(script_panel.clone()), cx);
            let left = DockLayout::tabs().panel_view(panel_handle(actions), cx);

            let right = DockLayout::tabs().panel_view(panel_handle(parameters_panel.clone()), cx);
            area.set_center(center, window, cx);
            area.set_dock(DockPlacement::Right, right, window, cx);
            area.set_dock_size(DockPlacement::Right, px(416.), window, cx);
            area.set_dock(DockPlacement::Left, left, window, cx);
            area.set_dock_size(DockPlacement::Left, px(256.), window, cx);
        });

        let editor = Self {
            menu_bar,
            toolbar_hidden: state.toolbar_hidden,
            focus,
            settings_dialog,
            shortcut_dialog,
            command_palette,
            script_panel,
            parameters_panel,
            dock_area,
            script,
            recent,
            saved_revision: 0,
            pending_save: None,
            opening: false,
            unsaved_prompt_open: false,
        };
        editor.update_title(window, cx);
        editor
    }

    fn menu_entries(
        translations: &Translations,
        script_panel: &Entity<ScriptPanel>,
        recent: Entity<RecentScripts>,
        editor: WeakEntity<Self>,
    ) -> Vec<MenuBarEntry> {
        let file_editor = editor.clone();
        let file_enabled = move |cx: &App| {
            file_editor
                .upgrade()
                .is_some_and(|editor| editor.read(cx).file_commands_available())
        };
        let clipboard_item = |item: MenuBarItem, command| {
            let panel = script_panel.clone();
            item.with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                .enabled_when(move |cx| panel.read(cx).can_run_clipboard(command, cx))
                .in_palette()
        };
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
                        .enabled_when(file_enabled.clone())
                        .in_toolbar()
                        .in_palette(),
                    MenuBarItem::new("editor-menu-file-open", translations, OpenScript)
                        .with_icon(IconName::FolderOpen)
                        .enabled_when(file_enabled.clone())
                        .in_toolbar()
                        .in_palette(),
                    MenuBarItem::submenu("editor-menu-file-recent", translations, move |cx| {
                        recent.read(cx).menu_items(cx)
                    }),
                    MenuBarItem::new("editor-menu-file-save", translations, SaveScript)
                        .with_icon(IconName::Save)
                        .enabled_when(file_enabled.clone())
                        .in_toolbar()
                        .in_palette(),
                    MenuBarItem::new("editor-menu-file-save-as", translations, SaveScriptAs)
                        .with_icon(IconName::Save)
                        .enabled_when(file_enabled.clone())
                        .in_palette(),
                    MenuBarItem::new(
                        "editor-menu-file-save-copy-as",
                        translations,
                        SaveScriptCopyAs,
                    )
                    .with_icon(IconName::Save)
                    .enabled_when(file_enabled)
                    .in_palette(),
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
                        .in_toolbar()
                        .in_palette(),
                    MenuBarItem::new("editor-menu-edit-redo", translations, Redo)
                        .with_icon(IconName::Redo)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .with_dynamic_label(move |cx| {
                            redo_label_panel.read(cx).history_label(true, cx)
                        })
                        .enabled_when(move |cx| redo_panel.read(cx).can_redo(cx))
                        .in_toolbar()
                        .in_palette(),
                    MenuBarItem::separator(),
                    clipboard_item(
                        MenuBarItem::new("editor-menu-edit-cut", translations, Cut)
                            .with_icon(IconName::Scissors),
                        ClipboardCommand::Cut,
                    ),
                    clipboard_item(
                        MenuBarItem::new("editor-menu-edit-copy", translations, Copy)
                            .with_icon(IconName::Copy),
                        ClipboardCommand::Copy,
                    ),
                    clipboard_item(
                        MenuBarItem::new("editor-menu-edit-paste", translations, Paste)
                            .with_icon(IconName::ClipboardPaste),
                        ClipboardCommand::Paste,
                    ),
                    clipboard_item(
                        MenuBarItem::new("editor-menu-edit-duplicate", translations, Duplicate)
                            .with_icon(IconName::CopyPlus),
                        ClipboardCommand::Duplicate,
                    ),
                    MenuBarItem::separator(),
                    MenuBarItem::new("editor-menu-edit-filter", translations, FocusScriptFilter)
                        .with_icon(IconName::Search)
                        .with_shortcut_context(ScriptPanel::KEY_CONTEXT)
                        .in_palette(),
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
                    MenuBarItem::new(
                        "editor-menu-tools-keyboard-shortcuts",
                        translations,
                        OpenKeyboardShortcuts,
                    )
                    .with_icon(IconName::Keyboard)
                    .in_palette(),
                    MenuBarItem::new("editor-menu-tools-settings", translations, Settings)
                        .in_palette(),
                ],
            ),
            MenuBarEntry::new("editor-menu-script", translations, []),
            MenuBarEntry::new(
                "editor-menu-window",
                translations,
                [
                    MenuBarItem::new("editor-menu-window-toolbar", translations, ToolbarWindow)
                        .checked_when(move |cx| {
                            editor
                                .upgrade()
                                .is_some_and(|editor| !editor.read(cx).toolbar_hidden)
                        })
                        .in_palette(),
                ],
            ),
            MenuBarEntry::new("editor-menu-help", translations, []),
        ]
    }
}

#[cfg(test)]
mod tests;

#![allow(clippy::derive_partial_eq_without_eq)] // due to gpui_kit::actions!

use std::path::{Path, PathBuf};

use file_format::database::ReadWriteDatabase;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyBinding, ModifiersChangedEvent, ParentElement as _, PromptButton, PromptLevel, Render,
    Styled as _, TaskExt, Window,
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
    menubar::{MenuBar, MenuBarEntry, MenuBarItem},
    script_panel::ScriptPanel,
    settings::{EditorSettingsSaver, dialog::SettingsDialog},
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
        Execute,
        ExecuteSelection,
        Delete,
        MoveUp,
        MoveDown,
        // Tools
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
            .on_action(cx.listener(|editor, _: &Settings, window, cx| {
                SettingsDialog::open(editor.settings_dialog.clone(), window, cx);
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
            .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
            .child(
                StatusBar::new()
                    .left(cx.global::<Translations>().text("editor-status-sample"))
                    .flex_shrink_0(),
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

            match answer {
                Ok(0) => {
                    // Await the save here. Quit only after it succeeds.
                }
                Ok(1) => task_cx.update(|app| app.quit()),
                _ => {}
            }
        })
        .detach();
        false
    }

    pub fn close_settings(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let dialog = editor.read(cx).settings_dialog.clone();
        dialog.update(cx, |dialog, cx| dialog.close(window, cx));
    }

    pub fn new(window: &mut Window, cx: &mut App, settings_saver: EditorSettingsSaver) -> Self {
        cx.bind_keys([
            KeyBinding::new("ctrl-n", NewScript, None),
            KeyBinding::new("ctrl-o", OpenScript, None),
            KeyBinding::new("ctrl-s", SaveScript, None),
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("ctrl-z", Undo, None),
            KeyBinding::new("ctrl-y", Redo, None),
            KeyBinding::new("ctrl-,", Settings, None),
        ]);

        let menu_bar = MenuBar::new(window, cx, Self::menu_entries);
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let actions = cx.new(|cx| ActionListPanel::new(window, cx));
        let script_panel = cx.new(|cx| ScriptPanel::new(cx));
        let (dock_area, _) = DockSkin::dock_area("actiona-editor", None, window, cx);
        dock_area.update(cx, |area, cx| {
            let center = DockLayout::tabs().panel_view(panel_handle(script_panel), cx);
            let left = DockLayout::tabs().panel_view(panel_handle(actions), cx);

            area.set_center(center, window, cx);
            area.set_dock(DockPlacement::Left, left, window, cx);
            area.set_dock_size(DockPlacement::Left, px(256.), window, cx);
        });

        Self {
            menu_bar,
            focus,
            settings_dialog: cx.new(|cx| SettingsDialog::new(settings_saver, window, cx)),
            dock_area,
            edited: false,
            close_prompt_open: false,
        }
    }

    fn menu_entries(translations: &Translations) -> Vec<MenuBarEntry> {
        vec![
            MenuBarEntry::new(
                "editor-menu-file",
                translations,
                [
                    MenuBarItem::new("editor-menu-file-new", translations, NewScript)
                        .with_icon(IconName::FilePlus),
                    MenuBarItem::new("editor-menu-file-open", translations, OpenScript)
                        .with_icon(IconName::FolderOpen),
                    MenuBarItem::submenu("editor-menu-file-recent", translations, |_| vec![]),
                    MenuBarItem::new("editor-menu-file-save", translations, SaveScript)
                        .with_icon(IconName::Save),
                    MenuBarItem::new("editor-menu-file-save-as", translations, SaveScriptAs)
                        .with_icon(IconName::Save),
                    MenuBarItem::separator(),
                    MenuBarItem::new("editor-menu-file-quit", translations, Quit)
                        .with_icon(IconName::LogOut),
                ],
            ),
            MenuBarEntry::new(
                "editor-menu-edit",
                translations,
                [
                    MenuBarItem::new("editor-menu-edit-undo", translations, Undo)
                        .with_icon(IconName::Undo),
                    MenuBarItem::new("editor-menu-edit-redo", translations, Redo)
                        .with_icon(IconName::Redo),
                ],
            ),
            MenuBarEntry::new(
                "editor-menu-tools",
                translations,
                [MenuBarItem::new(
                    "editor-menu-tools-settings",
                    translations,
                    Settings,
                )],
            ),
            MenuBarEntry::new("editor-menu-script", translations, []),
            MenuBarEntry::new("editor-menu-window", translations, []),
            MenuBarEntry::new("editor-menu-help", translations, []),
        ]
    }
}

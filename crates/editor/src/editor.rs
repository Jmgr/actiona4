#![allow(clippy::derive_partial_eq_without_eq)] // due to gpui_kit::actions!

use std::path::PathBuf;

use file_format::database::ReadWriteDatabase;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyBinding, ModifiersChangedEvent, ParentElement as _, Render, Styled as _, Window,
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
    pub fn close_settings(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let dialog = editor.read(cx).settings_dialog.clone();
        dialog.update(cx, |dialog, cx| dialog.close(window, cx));
    }

    pub fn new(window: &mut Window, cx: &mut App, settings_saver: EditorSettingsSaver) -> Self {
        cx.on_action(|_: &NewScript, _| println!("New script"));
        cx.on_action(|_: &Quit, cx| cx.quit());

        cx.bind_keys([
            KeyBinding::new("ctrl-n", NewScript, None),
            KeyBinding::new("ctrl-o", OpenScript, None),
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

mod ai;
mod general;
mod layout;
mod updates;

use gpui_kit::{
    AsyncApp, Context, EventEmitter, IntoElement, ParentElement as _, Render, Styled as _, Window,
    base::StyledExt as _,
    component::{ActiveTheme as _, WindowExt as _},
    div,
    prelude::FluentBuilder as _,
    px,
};
use strum::EnumIs;

use self::{
    general::{LimitInput, LimitSetting},
    layout::{Navigation, Page, Row},
    updates::UpdateCheckStatus,
};
use crate::{
    settings::{EditorSettingsSaver, SaveTask},
    translations::Translations,
};

#[derive(Default, EnumIs)]
enum SaveStatus {
    #[default]
    Idle,
    Saving,
    Failed,
}

pub struct SettingsDialog {
    navigation: Navigation,
    settings_saver: EditorSettingsSaver,
    recent_files: LimitInput,
    undo_history: LimitInput,
    is_open: bool,
    ai_save: SaveStatus,
    update_check_save: SaveStatus,
    update_check_status: UpdateCheckStatus,
    language_save: SaveStatus,
    theme_save: SaveStatus,
}

pub enum LimitChanged {
    RecentFiles(usize),
    UndoHistory(usize),
}

impl EventEmitter<LimitChanged> for SettingsDialog {}

impl SettingsDialog {
    pub fn new(
        settings_saver: EditorSettingsSaver,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            navigation: Navigation::new(window, cx),
            recent_files: LimitInput::new(LimitSetting::RecentFiles, &settings_saver, window, cx),
            undo_history: LimitInput::new(LimitSetting::UndoHistory, &settings_saver, window, cx),
            settings_saver,
            is_open: false,
            ai_save: SaveStatus::default(),
            update_check_save: SaveStatus::default(),
            update_check_status: UpdateCheckStatus::default(),
            language_save: SaveStatus::default(),
            theme_save: SaveStatus::default(),
        }
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }

        self.is_open = true;
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let close_view = view.clone();
            let view = view.clone();
            dialog
                .title(cx.global::<Translations>().text("editor-settings-title"))
                .centered()
                .width(px(760.))
                // Let Enter reach the focused button. Settings has no default submit action.
                .on_ok(|_, _, cx| {
                    cx.propagate();
                    false
                })
                .on_close(move |_, window, cx| {
                    close_view.update(cx, |view, cx| view.close(window, cx));
                })
                .content(move |content, window, _| {
                    let height = (window.viewport_size().height - px(100.)).clamp(px(0.), px(420.));
                    content.h(height).child(view.clone())
                })
        });
        self.navigation.open(window, cx);
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open {
            self.is_open = false;
            self.commit_limits(window, cx);
        }
    }

    fn commit_limits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_limit(LimitSetting::RecentFiles, window, cx);
        self.commit_limit(LimitSetting::UndoHistory, window, cx);
    }

    fn observe_save(
        &mut self,
        save: SaveTask,
        status: fn(&mut Self) -> &mut SaveStatus,
        cx: &mut Context<Self>,
    ) {
        self.observe_save_with(save, status, |_| {}, cx);
    }

    fn observe_save_with(
        &mut self,
        save: SaveTask,
        status: fn(&mut Self) -> &mut SaveStatus,
        on_saved: impl FnOnce(&mut AsyncApp) + 'static,
        cx: &mut Context<Self>,
    ) {
        *status(self) = SaveStatus::Saving;
        cx.notify();
        cx.spawn(async move |dialog, cx| {
            let saved = save.await;
            let _ = dialog.update(cx, |dialog, cx| {
                *status(dialog) = if saved {
                    SaveStatus::Idle
                } else {
                    SaveStatus::Failed
                };
                cx.notify();
            });
            if saved {
                on_saved(cx);
            }
        })
        .detach();
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = vec![
            self.general_page(window, cx),
            self.ai_page(cx),
            self.updates_page(cx),
        ];
        let content = self.navigation.render(pages, window, cx);
        let translations = cx.global::<Translations>();
        div()
            .v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(content))
            .when(
                self.recent_files.save.is_failed()
                    || self.undo_history.save.is_failed()
                    || self.ai_save.is_failed()
                    || self.update_check_save.is_failed()
                    || self.language_save.is_failed()
                    || self.theme_save.is_failed(),
                |view| {
                    view.child(
                        div()
                            .px_3()
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .child(translations.text("editor-settings-save-failed")),
                    )
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use config::Store;
    use gpui_kit::{
        AppContext as _, Empty, TestAppContext, VisualTestContext, WindowOptions,
        test::TestWindowExt as _,
    };
    use tempfile::tempdir;

    use super::*;
    use crate::theme::ThemePreference;

    #[gpui_kit::test]
    fn settings_controls_accept_keyboard_edits(cx: &TestAppContext) {
        let home = tempdir().unwrap();
        let saver = EditorSettingsSaver::new(
            Store::new(home.path().to_owned(), "editor-settings.toml"),
            Store::new(home.path().to_owned(), "settings.toml"),
        );
        cx.background_executor.allow_parking();
        let (window, _) = cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
            cx.set_global(Translations::load(Some("en-US")).unwrap());
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Empty)).unwrap()
        });
        let mut cx = VisualTestContext::from_window(window, cx);
        let dialog = cx.update(|window, cx| {
            let dialog = cx.new(|cx| SettingsDialog::new(saver.clone(), window, cx));
            dialog.update(cx, |dialog, cx| dialog.open(window, cx));
            dialog
        });
        cx.run_until_parked();
        let wait_for_save = |cx: &VisualTestContext| {
            cx.run_until_parked();
            cx.cx
                .foreground_executor()
                .block_test(cx.cx.clone().condition(&dialog, |dialog, _| {
                    !dialog.recent_files.save.is_saving()
                        && !dialog.theme_save.is_saving()
                        && !dialog.update_check_save.is_saving()
                }));
        };

        // Move from search through the sidebar to the first numeric setting.
        cx.simulate_keystrokes("tab tab ctrl-a");
        cx.update(|window, cx| {
            window.input("7", cx);
            window.press("ctrl-tab", cx);
        });
        wait_for_save(&cx);
        assert_eq!(saver.editor.with(|s| s.max_recent_files), 7);

        let previous = saver.common.with(|s| s.update_check);
        cx.update(|window, cx| {
            window.press("end", cx);
            window.press("tab", cx);
            window.press("space", cx);
        });
        wait_for_save(&cx);
        assert_ne!(saver.common.with(|s| s.update_check), previous);

        cx.update(|window, cx| {
            window.press("ctrl-tab", cx);
            window.press("shift-tab", cx);
            window.input("theme", cx);
            window.press("tab", cx);
            window.press("tab", cx);
            assert_eq!(window.find("settings-theme").focused(), Some(true));
            window.press("enter", cx);
            window.press("down", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        wait_for_save(&cx);
        assert_ne!(saver.editor.with(|s| s.theme), ThemePreference::System);
    }
}

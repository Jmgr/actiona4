mod general;
mod updates;

use gpui_kit::{
    AsyncApp, Context, EventEmitter, IntoElement, ParentElement as _, Render, Styled as _, Window,
    base::StyledExt as _,
    component::{ActiveTheme as _, WindowExt as _, setting::Settings},
    div,
    prelude::FluentBuilder as _,
    px,
};
use strum::EnumIs;

use self::{
    general::{LimitInput, LimitSetting},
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
    settings_saver: EditorSettingsSaver,
    recent_files: LimitInput,
    undo_history: LimitInput,
    is_open: bool,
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
            recent_files: LimitInput::new(LimitSetting::RecentFiles, &settings_saver, window, cx),
            undo_history: LimitInput::new(LimitSetting::UndoHistory, &settings_saver, window, cx),
            settings_saver,
            is_open: false,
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
                .on_ok(|_, _, _| false)
                .on_close(move |_, window, cx| {
                    close_view.update(cx, |view, cx| view.close(window, cx));
                })
                .content(move |content, window, _| {
                    let height = (window.viewport_size().height - px(100.)).clamp(px(0.), px(420.));
                    content.h(height).child(view.clone())
                })
        });
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open {
            self.is_open = false;
            self.commit_limit(LimitSetting::RecentFiles, window, cx);
            self.commit_limit(LimitSetting::UndoHistory, window, cx);
        }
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
        let translations = cx.global::<Translations>();
        div()
            .v_flex()
            .size_full()
            .child(
                div().flex_1().min_h_0().child(
                    Settings::new("editor-settings")
                        .sidebar_width(px(180.))
                        .page(self.general_page(window, cx))
                        .page(self.updates_page(cx)),
                ),
            )
            .when(
                self.recent_files.save.is_failed()
                    || self.undo_history.save.is_failed()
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

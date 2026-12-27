use std::time::Duration;

use async_compat::Compat;
use color_eyre::{Result, eyre::OptionExt as _};
use config::CommonConfig;
use gpui_kit::{
    Context, ParentElement as _, SharedString, Styled as _,
    assets::IconName,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Disableable as _, button::Button, progress::ProgressCircle,
        switch::Switch,
    },
    div,
    prelude::FluentBuilder as _,
};
use strum::EnumIs;
use tokio::time::timeout;
use updater::Updater;
use versions::SemVer;

use super::{Page, Row, SettingsDialog};
use crate::{built_info, translations::Translations};

#[derive(Default, EnumIs)]
pub(super) enum UpdateCheckStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(SemVer),
    Failed,
}

impl SettingsDialog {
    pub(super) fn updates_page(&self, cx: &Context<Self>) -> Page {
        let translations = cx.global::<Translations>();
        let label = translations.text("editor-settings-update-check");
        let update_check = Switch::new("settings-update-check")
            .accessibility_label(label.clone())
            .checked(
                self.settings_saver
                    .common
                    .with(|settings| settings.update_check),
            )
            .disabled(self.update_check_save.is_saving())
            .on_click(cx.listener(|dialog, &enabled, _, cx| {
                let save = dialog
                    .settings_saver
                    .common
                    .edit(move |settings| settings.update_check = enabled);
                dialog.observe_save(save, |dialog| &mut dialog.update_check_save, cx);
            }));
        Page {
            id: "editor-settings-updates",
            icon: IconName::Recycle.into(),
            rows: vec![
                Row::new(label, update_check)
                    .description(translations.text("editor-settings-update-check-help")),
                self.manual_update_check(cx),
            ],
        }
    }

    fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_check_status.is_checking() {
            return;
        }

        self.update_check_status = UpdateCheckStatus::Checking;
        cx.notify();
        cx.spawn(async move |dialog, cx| {
            let result = Compat::new(async {
                timeout(Duration::from_secs(20), check_actiona_release()).await?
            })
            .await;
            let status = match result {
                Ok(Some(version)) => UpdateCheckStatus::Available(version),
                Ok(None) => UpdateCheckStatus::UpToDate,
                Err(error) => {
                    eprintln!("Failed to check for Actiona updates: {error:#}");
                    UpdateCheckStatus::Failed
                }
            };
            let _ = dialog.update(cx, |dialog, cx| {
                dialog.update_check_status = status;
                cx.notify();
            });
        })
        .detach();
    }

    fn manual_update_check(&self, cx: &Context<Self>) -> Row {
        let translations = cx.global::<Translations>();
        let search_keyword = translations.text("editor-settings-update-check-now");
        let checking = self.update_check_status.is_checking();
        let button_label = if checking {
            translations.text("editor-settings-update-checking")
        } else {
            search_keyword.clone()
        };
        let status: Option<SharedString> = match &self.update_check_status {
            UpdateCheckStatus::Idle | UpdateCheckStatus::Checking => None,
            UpdateCheckStatus::UpToDate => {
                Some(translations.text("editor-settings-update-current"))
            }
            UpdateCheckStatus::Available(version) => {
                let label = translations.text("editor-settings-update-available");
                Some(format!("{label} ({version})").into())
            }
            UpdateCheckStatus::Failed => Some(translations.text("editor-settings-update-failed")),
        };
        let failed = self.update_check_status.is_failed();

        let action = div()
            .w_full()
            .h_flex()
            .justify_end()
            .gap_3()
            .when_some(status, |row, status| {
                let color = if failed {
                    cx.theme().danger
                } else {
                    cx.theme().muted_foreground
                };
                row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(color)
                        .child(status),
                )
            })
            .child(
                Button::new("check-for-updates-now")
                    .label(button_label)
                    .outline()
                    .loading(checking)
                    .when(checking, |button| {
                        button.icon(
                            ProgressCircle::new("update-check-progress")
                                .color(cx.theme().foreground)
                                .loading(true),
                        )
                    })
                    .on_click(cx.listener(|dialog, _, _, cx| dialog.check_for_updates(cx))),
            );
        Row::new(search_keyword, action).unlabeled()
    }
}

async fn check_actiona_release() -> Result<Option<SemVer>> {
    let version = SemVer::new(built_info::PKG_VERSION).ok_or_eyre("invalid editor version")?;
    let config = CommonConfig::new().await?;
    // The editor and runner ship together at the workspace version. The
    // update server currently publishes their shared release under actiona-run.
    let update = Updater::check_once(
        &config,
        "actiona-editor",
        version.clone(),
        built_info::PKG_NAME,
    )
    .await?;
    Ok(update
        .map(|info| info.version)
        .filter(|latest| latest > &version))
}

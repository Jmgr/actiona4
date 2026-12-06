use std::time::Duration;

use async_compat::Compat;
use color_eyre::{Result, eyre::OptionExt as _};
use config::CommonConfig;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window,
    assets::IconName,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
        button::Button,
        input::{InputEvent, InputState, NumberInput, NumberInputEvent, StepAction},
        progress::ProgressCircle,
        setting::{SettingField, SettingGroup, SettingItem, SettingPage, Settings},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use strum::{EnumIs, IntoEnumIterator as _};
use tokio::time::timeout;
use updater::Updater;
use versions::SemVer;

use crate::{
    built_info,
    settings::{EditorSettingsSaver, SaveTask},
    theme::ThemePreference,
    translations::{BUNDLED_LOCALES, Translations, bundled_locale},
};

#[derive(Default, EnumIs)]
enum SaveStatus {
    #[default]
    Idle,
    Saving,
    Failed,
}

#[derive(Default, EnumIs)]
enum UpdateCheckStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(SemVer),
    Failed,
}

pub struct SettingsDialog {
    settings_saver: EditorSettingsSaver,
    recent_files: Entity<InputState>,
    is_open: bool,
    recent_files_save: SaveStatus,
    update_check_save: SaveStatus,
    update_check_status: UpdateCheckStatus,
    language_save: SaveStatus,
    theme_save: SaveStatus,
    _recent_files_subscriptions: [Subscription; 2],
}

impl SettingsDialog {
    pub fn new(
        settings_saver: EditorSettingsSaver,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = settings_saver
            .editor
            .with(|settings| settings.max_recent_files.to_string());
        let recent_files = cx.new(|cx| {
            let mut input = InputState::new(window, cx)
                .default_value(value)
                .validate(|value, _| value.is_empty() || recent_file_limit(value).is_some());
            // Ask NumberInput to emit step events so we can use integer arithmetic.
            input.set_step(None, window, cx);
            input
        });
        let subscription = cx.subscribe_in(
            &recent_files,
            window,
            |dialog, _, event: &InputEvent, window, cx| {
                if dialog.is_open
                    && matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                {
                    dialog.commit_recent_file_limit(window, cx);
                }
            },
        );
        let step_subscription = cx.subscribe_in(
            &recent_files,
            window,
            |dialog, _, event: &NumberInputEvent, window, cx| {
                let NumberInputEvent::Step(action) = event;
                dialog.step_recent_file_limit(*action, window, cx);
            },
        );

        Self {
            settings_saver,
            recent_files,
            is_open: false,
            recent_files_save: SaveStatus::default(),
            update_check_save: SaveStatus::default(),
            update_check_status: UpdateCheckStatus::default(),
            language_save: SaveStatus::default(),
            theme_save: SaveStatus::default(),
            _recent_files_subscriptions: [subscription, step_subscription],
        }
    }

    pub fn open(view: Entity<Self>, window: &mut Window, cx: &mut App) {
        if window.has_active_dialog(cx) {
            return;
        }

        view.update(cx, |view, _| view.is_open = true);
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
            self.commit_recent_file_limit(window, cx);
        }
    }

    fn step_recent_file_limit(
        &mut self,
        action: StepAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_open || self.recent_files_save.is_saving() {
            return;
        }

        let value = self.recent_files.read(cx).value();
        let current = recent_file_limit(&value).unwrap_or_else(|| {
            self.settings_saver
                .editor
                .with(|settings| settings.max_recent_files)
        });
        // Keep steps exact across the full range supported by the integer validator.
        let next = match action {
            StepAction::Increment => current
                .checked_add(1)
                .filter(|&limit| i64::try_from(limit).is_ok()),
            StepAction::Decrement => current.checked_sub(1),
        };
        if let Some(next) = next {
            self.recent_files.update(cx, |input, cx| {
                input.replace_all(next.to_string(), window, cx);
            });
            self.commit_recent_file_limit(window, cx);
        }
    }

    fn commit_recent_file_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recent_files_save.is_saving() {
            return;
        }

        if self.recent_files_save.is_failed() {
            self.recent_files_save = SaveStatus::Idle;
            cx.notify();
        }

        let editor = &self.settings_saver.editor;
        let value = self.recent_files.read(cx).value();
        if value.is_empty() {
            let saved = editor.with(|settings| settings.max_recent_files.to_string());
            self.recent_files
                .update(cx, |input, cx| input.set_value(saved, window, cx));
            return;
        }

        let Some(limit) = recent_file_limit(&value) else {
            return;
        };
        if editor.with(|settings| settings.max_recent_files == limit) {
            return;
        }

        let save = editor.edit(move |settings| settings.max_recent_files = limit);
        self.recent_files
            .update(cx, |input, cx| input.set_disabled(true, cx));
        self.observe_save(save, |dialog| &mut dialog.recent_files_save, cx);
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

    fn manual_update_check(&self, cx: &Context<Self>) -> SettingItem {
        let dialog = cx.weak_entity();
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

        SettingItem::render(move |options, _, cx| {
            let dialog = dialog.clone();
            div()
                .h_flex()
                .justify_end()
                .gap_3()
                .when_some(status.clone(), |row, status| {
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
                        .label(button_label.clone())
                        .outline()
                        .with_size(options.size())
                        .loading(checking)
                        .when(checking, |button| {
                            button.icon(
                                ProgressCircle::new("update-check-progress")
                                    .color(cx.theme().foreground)
                                    .loading(true),
                            )
                        })
                        .on_click(move |_, _, cx| {
                            let _ = dialog.update(cx, Self::check_for_updates);
                        }),
                )
        })
        .keywords([search_keyword])
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let translations = cx.global::<Translations>();
        let label = translations.text("editor-settings-recent-files");
        let input_label = label.clone();
        let input = self.recent_files.clone();
        let saving = self.recent_files_save.is_saving();
        let recent_files = SettingField::render(move |options, _, _| {
            NumberInput::new(&input)
                .accessibility_label(input_label.clone())
                .with_size(options.size())
                .disabled(options.is_disabled() || saving)
                .w_48()
                .max_w_full()
        });
        let common = self.settings_saver.common.clone();
        let dialog = cx.weak_entity();
        let update_check = SettingField::switch(
            move |_| common.with(|settings| settings.update_check),
            move |enabled, cx| {
                let _ = dialog.update(cx, |dialog, cx| {
                    if dialog.update_check_save.is_saving() {
                        return;
                    }
                    let save = dialog
                        .settings_saver
                        .common
                        .edit(move |settings| settings.update_check = enabled);
                    dialog.observe_save(save, |dialog| &mut dialog.update_check_save, cx);
                });
            },
        );
        let mut languages = vec![(
            SharedString::default(),
            translations.text("editor-settings-language-system"),
        )];
        languages.extend(
            BUNDLED_LOCALES
                .iter()
                .map(|locale| (locale.id.to_string().into(), locale.name.into())),
        );
        let editor = self.settings_saver.editor.clone();
        let dialog = cx.weak_entity();
        let language = SettingField::dropdown(
            languages,
            move |_| {
                editor.with(|settings| {
                    settings
                        .language
                        .as_deref()
                        .and_then(bundled_locale)
                        .map_or_else(SharedString::default, |locale| locale.id.to_string().into())
                })
            },
            move |value, cx| {
                let language = if value.is_empty() {
                    None
                } else {
                    let Some(locale) = bundled_locale(&value) else {
                        return;
                    };
                    Some(locale.id.to_string())
                };
                let _ = dialog.update(cx, |dialog, cx| {
                    if dialog.language_save.is_saving() {
                        return;
                    }
                    let translations = match Translations::load(language.as_deref()) {
                        Ok(translations) => translations,
                        Err(error) => {
                            eprintln!("Failed to load editor translations: {error:#}");
                            dialog.language_save = SaveStatus::Failed;
                            cx.notify();
                            return;
                        }
                    };
                    let save = dialog
                        .settings_saver
                        .editor
                        .edit(move |settings| settings.language = language);
                    dialog.observe_save_with(
                        save,
                        |dialog| &mut dialog.language_save,
                        move |cx| {
                            cx.update(|cx| {
                                cx.set_global(translations);
                                cx.refresh_windows();
                            });
                        },
                        cx,
                    );
                });
            },
        );
        let editor = self.settings_saver.editor.clone();
        let dialog = cx.weak_entity();
        let window = window.window_handle();
        let theme = SettingField::dropdown(
            ThemePreference::iter()
                .map(|theme| (<&str>::from(theme).into(), translations.text(theme.label())))
                .collect(),
            move |_| editor.with(|settings| <&str>::from(settings.theme).into()),
            move |value, cx| {
                let Ok(theme) = value.parse::<ThemePreference>() else {
                    return;
                };
                let _ = dialog.update(cx, |dialog, cx| {
                    if dialog.theme_save.is_saving() {
                        return;
                    }
                    let save = dialog
                        .settings_saver
                        .editor
                        .edit(move |settings| settings.theme = theme);
                    dialog.observe_save_with(
                        save,
                        |dialog| &mut dialog.theme_save,
                        move |cx| {
                            let _ = window.update(cx, |_, window, cx| theme.apply(window, cx));
                        },
                        cx,
                    );
                });
            },
        );
        let page = SettingPage::new(translations.text("editor-settings-general"))
            .icon(IconName::Settings)
            .group(
                SettingGroup::new()
                    .item(
                        SettingItem::new(label, recent_files)
                            .description(translations.text("editor-settings-recent-files-help")),
                    )
                    .item(
                        SettingItem::new(
                            translations.text("editor-settings-update-check"),
                            update_check,
                        )
                        .description(translations.text("editor-settings-update-check-help"))
                        .disabled(self.update_check_save.is_saving()),
                    )
                    .item(self.manual_update_check(cx))
                    .item(
                        SettingItem::new(translations.text("editor-settings-theme"), theme)
                            .disabled(self.theme_save.is_saving()),
                    )
                    .item(
                        SettingItem::new(translations.text("editor-settings-language"), language)
                            .disabled(self.language_save.is_saving()),
                    ),
            );

        div()
            .v_flex()
            .size_full()
            .child(
                div().flex_1().min_h_0().child(
                    Settings::new("editor-settings")
                        .sidebar_width(px(180.))
                        .page(page),
                ),
            )
            .when(
                self.recent_files_save.is_failed()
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

fn recent_file_limit(value: &str) -> Option<usize> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    // TOML integers are signed 64-bit, while the editor stores the limit as a usize.
    usize::try_from(value.parse::<i64>().ok()?).ok()
}

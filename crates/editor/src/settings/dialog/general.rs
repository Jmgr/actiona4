use gpui_kit::{
    AppContext as _, Context, Entity, SharedString, Styled as _, Subscription, Window,
    assets::IconName,
    component::{
        Disableable as _, Sizable as _,
        input::{InputEvent, InputState, NumberInput, NumberInputEvent, StepAction},
        setting::{SettingField, SettingGroup, SettingItem, SettingPage},
    },
};
use strum::IntoEnumIterator as _;

use super::{SaveStatus, SettingsDialog};
use crate::{
    settings::EditorSettingsSaver,
    theme::ThemePreference,
    translations::{BUNDLED_LOCALES, Translations, bundled_locale},
};

impl SettingsDialog {
    pub(super) fn general_page(&self, window: &Window, cx: &Context<Self>) -> SettingPage {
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
        SettingPage::new(translations.text("editor-settings-general"))
            .icon(IconName::Settings)
            .group(
                SettingGroup::new()
                    .item(
                        SettingItem::new(label, recent_files)
                            .description(translations.text("editor-settings-recent-files-help")),
                    )
                    .item(
                        SettingItem::new(translations.text("editor-settings-theme"), theme)
                            .disabled(self.theme_save.is_saving()),
                    )
                    .item(
                        SettingItem::new(translations.text("editor-settings-language"), language)
                            .disabled(self.language_save.is_saving()),
                    ),
            )
    }

    pub(super) fn new_recent_files_input(
        settings_saver: &EditorSettingsSaver,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, [Subscription; 2]) {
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

        (recent_files, [subscription, step_subscription])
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

    pub(super) fn commit_recent_file_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
}

fn recent_file_limit(value: &str) -> Option<usize> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    // TOML integers are signed 64-bit, while the editor stores the limit as a usize.
    usize::try_from(value.parse::<i64>().ok()?).ok()
}

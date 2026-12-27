use gpui_kit::{
    Anchor, App, AppContext as _, Context, Entity, SharedString, Styled as _, Subscription, Window,
    assets::IconName,
    component::{
        Disableable as _,
        button::Button,
        input::{InputEvent, InputState, NumberInput, NumberInputEvent, StepAction},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
};
use strum::IntoEnumIterator as _;

use super::{LimitChanged, Page, Row, SaveStatus, SettingsDialog};
use crate::{
    settings::{EditorSettings, EditorSettingsSaver},
    theme::ThemePreference,
    translations::{BUNDLED_LOCALES, Translations, bundled_locale},
};

#[derive(Clone, Copy)]
pub(super) enum LimitSetting {
    RecentFiles,
    UndoHistory,
}

impl LimitSetting {
    const fn get(self, settings: &EditorSettings) -> usize {
        match self {
            Self::RecentFiles => settings.max_recent_files,
            Self::UndoHistory => settings.undo_history_limit,
        }
    }

    const fn set(self, settings: &mut EditorSettings, limit: usize) {
        match self {
            Self::RecentFiles => settings.max_recent_files = limit,
            Self::UndoHistory => settings.undo_history_limit = limit,
        }
    }

    fn save_status(self) -> fn(&mut SettingsDialog) -> &mut SaveStatus {
        match self {
            Self::RecentFiles => |dialog| &mut dialog.recent_files.save,
            Self::UndoHistory => |dialog| &mut dialog.undo_history.save,
        }
    }
}

pub(super) struct LimitInput {
    input: Entity<InputState>,
    pub(super) save: SaveStatus,
    _subscriptions: [Subscription; 2],
}

impl LimitInput {
    fn item(&self, label: SharedString, description: SharedString) -> Row {
        let input = NumberInput::new(&self.input)
            .accessibility_label(label.clone())
            .disabled(self.save.is_saving())
            .w_48()
            .max_w_full();
        Row::new(label, input).description(description)
    }
}

fn dropdown(
    id: &'static str,
    label: SharedString,
    items: Vec<(SharedString, SharedString)>,
    selected: &SharedString,
    saving: bool,
    on_change: impl Fn(SharedString, &mut App) + Clone + 'static,
) -> Row {
    let value = items
        .iter()
        .find(|(id, _)| id == selected)
        .map_or_else(|| selected.clone(), |(_, name)| name.clone());
    let selected = selected.clone();
    let control = Button::new(id)
        .accessibility_label(format!("{label} — {value}"))
        .label(value)
        .dropdown_caret(true)
        .outline()
        .disabled(saving)
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            items.iter().fold(menu, |menu, (value, name)| {
                let on_change = on_change.clone();
                let value = value.clone();
                menu.item(
                    PopupMenuItem::new(name.clone())
                        .checked(value == selected)
                        .on_click(move |_, _, cx| on_change(value.clone(), cx)),
                )
            })
        });
    Row::new(label, control)
}

impl SettingsDialog {
    pub(super) fn general_page(&self, window: &Window, cx: &Context<Self>) -> Page {
        let translations = cx.global::<Translations>();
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
        let language = dropdown(
            "settings-language",
            translations.text("editor-settings-language"),
            languages,
            &editor.with(|settings| {
                settings
                    .language
                    .as_deref()
                    .and_then(bundled_locale)
                    .map_or_else(SharedString::default, |locale| locale.id.to_string().into())
            }),
            self.language_save.is_saving(),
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
        let theme = dropdown(
            "settings-theme",
            translations.text("editor-settings-theme"),
            ThemePreference::iter()
                .map(|theme| (<&str>::from(theme).into(), translations.text(theme.label())))
                .collect(),
            &editor.with(|settings| <&str>::from(settings.theme).into()),
            self.theme_save.is_saving(),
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
        Page {
            id: "editor-settings-general",
            icon: IconName::Settings.into(),
            rows: vec![
                self.recent_files.item(
                    translations.text("editor-settings-recent-files"),
                    translations.text("editor-settings-recent-files-help"),
                ),
                self.undo_history.item(
                    translations.text("editor-settings-undo-history-limit"),
                    translations.text("editor-settings-undo-history-limit-help"),
                ),
                theme,
                language,
            ],
        }
    }
}

impl LimitInput {
    pub(super) fn new(
        setting: LimitSetting,
        settings_saver: &EditorSettingsSaver,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) -> Self {
        let value = settings_saver
            .editor
            .with(|settings| setting.get(settings).to_string());
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx)
                .default_value(value)
                .validate(|value, _| value.is_empty() || limit_value(value).is_some());
            // Ask NumberInput to emit step events so we can use integer arithmetic.
            input.set_step(None, window, cx);
            input
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            move |dialog, _, event: &InputEvent, window, cx| {
                if dialog.is_open
                    && matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                {
                    dialog.commit_limit(setting, window, cx);
                }
            },
        );
        let step_subscription = cx.subscribe_in(
            &input,
            window,
            move |dialog, _, event: &NumberInputEvent, window, cx| {
                let NumberInputEvent::Step(action) = event;
                dialog.step_limit(setting, *action, window, cx);
            },
        );

        Self {
            input,
            save: SaveStatus::default(),
            _subscriptions: [subscription, step_subscription],
        }
    }
}

impl SettingsDialog {
    const fn limit_input(&self, setting: LimitSetting) -> &LimitInput {
        match setting {
            LimitSetting::RecentFiles => &self.recent_files,
            LimitSetting::UndoHistory => &self.undo_history,
        }
    }

    fn step_limit(
        &mut self,
        setting: LimitSetting,
        action: StepAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.limit_input(setting);
        if !self.is_open || field.save.is_saving() {
            return;
        }

        let value = field.input.read(cx).value();
        let current = limit_value(&value).unwrap_or_else(|| {
            self.settings_saver
                .editor
                .with(|settings| setting.get(settings))
        });
        // Keep steps exact across the full range supported by the integer validator.
        let next = match action {
            StepAction::Increment => current
                .checked_add(1)
                .filter(|&limit| i64::try_from(limit).is_ok()),
            StepAction::Decrement => current.checked_sub(1),
        };
        if let Some(next) = next {
            field.input.update(cx, |input, cx| {
                input.replace_all(next.to_string(), window, cx);
            });
            self.commit_limit(setting, window, cx);
        }
    }

    pub(super) fn commit_limit(
        &mut self,
        setting: LimitSetting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let status = setting.save_status();
        if status(self).is_saving() {
            return;
        }

        if status(self).is_failed() {
            *status(self) = SaveStatus::Idle;
            cx.notify();
        }

        let editor = &self.settings_saver.editor;
        let input = &self.limit_input(setting).input;
        let value = input.read(cx).value();
        if value.is_empty() {
            let saved = editor.with(|settings| setting.get(settings).to_string());
            input.update(cx, |input, cx| input.set_value(saved, window, cx));
            return;
        }

        let Some(limit) = limit_value(&value) else {
            return;
        };
        if editor.with(|settings| setting.get(settings) == limit) {
            return;
        }

        let save = editor.edit(move |settings| setting.set(settings, limit));
        input.update(cx, |input, cx| input.set_disabled(true, cx));
        let dialog = cx.weak_entity();
        self.observe_save_with(
            save,
            status,
            move |cx| {
                let event = match setting {
                    LimitSetting::RecentFiles => LimitChanged::RecentFiles(limit),
                    LimitSetting::UndoHistory => LimitChanged::UndoHistory(limit),
                };
                let _ = dialog.update(cx, |_, cx| cx.emit(event));
            },
            cx,
        );
    }
}

fn limit_value(value: &str) -> Option<usize> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    // TOML integers are signed 64-bit, while the editor stores the limit as a usize.
    usize::try_from(value.parse::<i64>().ok()?).ok()
}

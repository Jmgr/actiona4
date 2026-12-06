use gpui_kit::{
    App, Window, WindowAppearance,
    component::{ActiveTheme as _, Theme, ThemeMode},
};
use serde::{Deserialize, Serialize};
use strum::{EnumIter, EnumString, IntoStaticStr};

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Deserialize,
    EnumIter,
    EnumString,
    Eq,
    IntoStaticStr,
    PartialEq,
    Serialize,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "editor-settings-theme-system",
            Self::Light => "editor-settings-theme-light",
            Self::Dark => "editor-settings-theme-dark",
        }
    }

    pub fn apply(self, window: &Window, cx: &mut App) {
        // GPUI can match native window chrome to the selected theme on macOS.
        cx.set_window_appearance(match self {
            Self::System => None,
            Self::Light => Some(WindowAppearance::Light),
            Self::Dark => Some(WindowAppearance::Dark),
        });
        self.update_palette(window, cx);
    }

    pub fn update_palette(self, window: &Window, cx: &mut App) {
        let mode = self.mode(window.appearance());
        if cx.theme().mode != mode {
            Theme::change(mode, None, cx);
        }
    }

    fn mode(self, appearance: WindowAppearance) -> ThemeMode {
        match self {
            Self::System => appearance.into(),
            Self::Light => ThemeMode::Light,
            Self::Dark => ThemeMode::Dark,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ThemeMode, ThemePreference, WindowAppearance};

    #[test]
    fn resolves_system_and_explicit_modes() {
        for (appearance, mode) in [
            (WindowAppearance::Light, ThemeMode::Light),
            (WindowAppearance::VibrantLight, ThemeMode::Light),
            (WindowAppearance::Dark, ThemeMode::Dark),
            (WindowAppearance::VibrantDark, ThemeMode::Dark),
        ] {
            assert_eq!(ThemePreference::System.mode(appearance), mode);
            assert_eq!(ThemePreference::Light.mode(appearance), ThemeMode::Light);
            assert_eq!(ThemePreference::Dark.mode(appearance), ThemeMode::Dark);
        }
    }
}

use std::fs;

use color_eyre::Result;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::store::Store;

pub const DEFAULT_AI_ENABLED: bool = true;
pub const DEFAULT_UPDATE_CHECK: bool = true;
pub const DEFAULT_TELEMETRY: bool = false;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct CommonSettings {
    /// Preferred UI language tag. Unset follows the system language.
    pub language: Option<String>,
    /// Controls all AI features, including local providers and the editor’s connection manager.
    pub ai_enabled: bool,
    pub update_check: bool,
    pub telemetry: Option<Uuid>,
    /// Global hotkey that stops running scripts, e.g. `Ctrl+Alt+Shift+Q`, or `none` to disable
    /// it. Unset means the built-in default.
    pub stop_hotkey: Option<String>,
}

impl Default for CommonSettings {
    fn default() -> Self {
        let mut settings = Self {
            language: None,
            ai_enabled: DEFAULT_AI_ENABLED,
            update_check: DEFAULT_UPDATE_CHECK,
            telemetry: None,
            stop_hotkey: None,
        };

        settings.set_telemetry(DEFAULT_TELEMETRY);

        settings
    }
}

impl CommonSettings {
    pub const FILENAME: &'static str = "settings.toml";

    pub fn new_store() -> Result<Store<Self>> {
        crate::settings_store(Self::FILENAME)
    }

    /// Best-effort language lookup for early startup and processes without an async runtime.
    /// The normal settings loader reports any errors when the application loads its settings.
    #[must_use]
    pub fn preferred_language() -> Option<String> {
        let path = Self::new_store().ok()?.path();
        let contents = fs::read_to_string(path).ok()?;
        toml::from_str::<Self>(&contents).ok()?.language
    }

    pub fn set_telemetry(&mut self, enabled: bool) {
        if enabled {
            if self.telemetry.is_none() {
                self.telemetry = Some(Uuid::new_v4());
            }
        } else {
            self.telemetry = None;
        }
    }
}

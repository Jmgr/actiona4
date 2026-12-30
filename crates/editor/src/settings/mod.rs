use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
};

use async_compat::Compat;
use color_eyre::Result;
use config::{CommonSettings, Store, settings_store, state_store};
use futures::{
    FutureExt as _,
    future::{BoxFuture, Shared},
};
use gpui_kit::{Bounds, Pixels, WindowBounds as GpuiWindowBounds};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{shortcuts::ShortcutOverrides, theme::ThemePreference};

pub mod ai;
pub mod dialog;

pub struct AiEnabled(pub bool);
impl gpui_kit::Global for AiEnabled {}

pub fn ai_enabled(cx: &gpui_kit::App) -> bool {
    cx.try_global::<AiEnabled>().is_none_or(|setting| setting.0)
}

/// Represents the status of how a window should be opened.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum WindowBounds {
    /// Indicates that the window should open in a windowed state with the given bounds.
    Windowed(Bounds<Pixels>),
    /// Indicates that the window should open in a maximized state.
    /// The bounds provided here represent the restore size of the window.
    Maximized(Bounds<Pixels>),
    /// Indicates that the window should open in fullscreen mode.
    /// The bounds provided here represent the restore size of the window.
    Fullscreen(Bounds<Pixels>),
}

impl From<GpuiWindowBounds> for WindowBounds {
    fn from(value: GpuiWindowBounds) -> Self {
        match value {
            GpuiWindowBounds::Windowed(bounds) => Self::Windowed(bounds),
            GpuiWindowBounds::Maximized(bounds) => Self::Maximized(bounds),
            GpuiWindowBounds::Fullscreen(bounds) => Self::Fullscreen(bounds),
        }
    }
}

impl From<WindowBounds> for GpuiWindowBounds {
    fn from(value: WindowBounds) -> Self {
        match value {
            WindowBounds::Windowed(bounds) => Self::Windowed(bounds),
            WindowBounds::Maximized(bounds) => Self::Maximized(bounds),
            WindowBounds::Fullscreen(bounds) => Self::Fullscreen(bounds),
        }
    }
}

const EDITOR_SETTINGS_FILE: &str = "editor-settings.toml";
const EDITOR_STATE_FILE: &str = "editor-state.toml";
const DEFAULT_RECENT_FILE_LIMIT: usize = 10;
pub const DEFAULT_UNDO_HISTORY_LIMIT: usize = 50;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct EditorSettings {
    pub max_recent_files: usize,
    pub undo_history_limit: usize,
    pub theme: ThemePreference,
    #[serde(skip_serializing_if = "ShortcutOverrides::is_empty")]
    pub keyboard_shortcuts: ShortcutOverrides,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            max_recent_files: DEFAULT_RECENT_FILE_LIMIT,
            undo_history_limit: DEFAULT_UNDO_HISTORY_LIMIT,
            theme: ThemePreference::System,
            keyboard_shortcuts: ShortcutOverrides::new(),
        }
    }
}

type SaveTask = Shared<BoxFuture<'static, bool>>;

#[derive(Clone)]
pub struct EditorSettingsSaver {
    pub editor: SettingsSaver<EditorSettings>,
    pub common: SettingsSaver<CommonSettings>,
}

impl EditorSettingsSaver {
    pub fn new(editor: Store<EditorSettings>, common: Store<CommonSettings>) -> Self {
        Self {
            editor: SettingsSaver::new(editor),
            common: SettingsSaver::new(common),
        }
    }

    /// Waits for outstanding writes after the UI event loop ends.
    pub async fn finish(&self) {
        self.editor.finish().await;
        self.common.finish().await;
    }
}

#[derive(Clone)]
pub struct SettingsSaver<T> {
    store: Store<T>,
    last_save: Rc<Cell<Option<SaveTask>>>,
}

impl<T> SettingsSaver<T>
where
    T: Clone + Default + DeserializeOwned + PartialEq + Send + Serialize + Sync + 'static,
{
    fn new(store: Store<T>) -> Self {
        Self {
            store,
            last_save: Rc::default(),
        }
    }

    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        self.store.with(read)
    }

    /// Applies an edit after the preceding write, using the latest settings on disk.
    pub fn edit(&self, edit: impl FnOnce(&mut T) + Send + 'static) -> SaveTask {
        let previous = self.last_save.take();
        let store = self.store.clone();
        let path = store.path();
        let write = async move {
            if let Some(previous) = previous {
                previous.await;
            }
            // Another Actiona process may have changed the file since startup.
            store.load().await?;
            let mut settings = store.with(Clone::clone);
            edit(&mut settings);
            if store.with(|saved| *saved != settings) {
                store.replace(settings).await?;
            }
            Ok(())
        };
        let save = Compat::new(write)
            .map(move |result: Result<()>| match result {
                Ok(()) => true,
                Err(error) => {
                    eprintln!("Failed to save settings ({}): {error:#}", path.display());
                    false
                }
            })
            .boxed()
            .shared();
        self.last_save.set(Some(save.clone()));
        save
    }

    async fn finish(&self) {
        if let Some(save) = self.last_save.take() {
            save.await;
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum PanelKind {
    Actions,
    Script,
    Parameters,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct EditorState {
    pub toolbar_hidden: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_panels: BTreeSet<PanelKind>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub detached_panels: BTreeMap<PanelKind, WindowBounds>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_files: Vec<PathBuf>,
    pub window_bounds: Option<WindowBounds>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub script_columns: Vec<ScriptColumnLayout>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScriptColumnLayout {
    pub key: String,
    pub width: f32,
}

#[derive(Clone, Debug)]
pub struct EditorConfig {
    pub common: Store<CommonSettings>,
    pub editor: Store<EditorSettings>,
    pub state: Store<EditorState>,
}

impl EditorConfig {
    pub async fn load() -> Result<Self> {
        let common = CommonSettings::new_store()?;
        common.load().await?;
        let editor = settings_store(EDITOR_SETTINGS_FILE)?;
        editor.load().await?;
        let state = state_store(EDITOR_STATE_FILE)?;
        state.load().await?;

        Ok(Self {
            common,
            editor,
            state,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use async_compat::Compat;
    use config::{CommonSettings, Store};
    use futures::executor::block_on;
    use tempfile::tempdir;

    use super::{
        DEFAULT_UNDO_HISTORY_LIMIT, EDITOR_SETTINGS_FILE, EDITOR_STATE_FILE, EditorSettings,
        EditorSettingsSaver, EditorState,
    };
    use crate::{shortcuts::ShortcutOverrides, theme::ThemePreference};

    #[test]
    fn loads_editor_settings_and_state_with_obsolete_fields() {
        let directory = tempdir().expect("settings directory");
        let settings =
            Store::<EditorSettings>::new(directory.path().to_owned(), EDITOR_SETTINGS_FILE);
        let state = Store::<EditorState>::new(directory.path().to_owned(), EDITOR_STATE_FILE);
        fs::write(settings.path(), "max_recent_files = 5\nobsolete = 1").expect("write settings");
        fs::write(
            state.path(),
            "old_panel = true\n[[script_columns]]\nkey = 'action'\nwidth = 80\nvisible = true",
        )
        .expect("write state");

        block_on(Compat::new(async {
            settings.load().await.expect("load settings");
            state.load().await.expect("load state");
        }));
        settings.with(|settings| {
            assert_eq!(settings.max_recent_files, 5);
            assert_eq!(settings.undo_history_limit, DEFAULT_UNDO_HISTORY_LIMIT);
        });
        state.with(|state| {
            assert_eq!(state.script_columns[0].key, "action");
            assert!(state.hidden_panels.is_empty());
        });
    }

    #[test]
    fn editor_state_omits_empty_collections_and_restores_their_defaults() {
        let directory = tempdir().expect("create state directory");
        let store = Store::<EditorState>::new(directory.path().to_owned(), EDITOR_STATE_FILE);
        block_on(Compat::new(async {
            store
                .with_mut(|state| state.toolbar_hidden = true)
                .await
                .expect("save state");
            let contents = fs::read_to_string(store.path()).expect("read state");
            assert_eq!(contents.trim(), "toolbar_hidden = true");

            let restored =
                Store::<EditorState>::new(directory.path().to_owned(), EDITOR_STATE_FILE);
            restored.load().await.expect("reload state");
            restored.with(|state| {
                assert!(state.toolbar_hidden);
                assert!(state.hidden_panels.is_empty());
                assert!(state.detached_panels.is_empty());
                assert!(state.recent_files.is_empty());
                assert!(state.script_columns.is_empty());
            });
        }));
    }

    #[test]
    fn shortcut_overrides_round_trip_with_other_editor_settings() {
        let directory = tempdir().expect("create settings directory");
        let path = directory.path();
        fs::write(path.join(EDITOR_SETTINGS_FILE), "max_recent_files = 15")
            .expect("write settings without shortcuts");
        let editor = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let reloaded = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let saver = EditorSettingsSaver::new(
            editor.clone(),
            Store::new(path.to_path_buf(), "settings.toml"),
        );

        block_on(Compat::new(async {
            editor.load().await.expect("load existing editor settings");
            assert!(editor.with(|settings| settings.keyboard_shortcuts.is_empty()));
            let overrides = [
                ("editor::SaveScript".to_owned(), "ctrl-alt-s".to_owned()),
                ("editor::MoveUp".to_owned(), String::new()),
            ]
            .into_iter()
            .collect::<ShortcutOverrides>();
            let replacement = overrides.clone();
            assert!(
                saver
                    .editor
                    .edit(move |settings| settings.keyboard_shortcuts = replacement)
                    .await
            );
            reloaded.load().await.expect("reload persisted settings");
            reloaded.with(|settings| {
                assert_eq!(settings.keyboard_shortcuts, overrides);
                assert_eq!(settings.max_recent_files, 15);
            });
        }));
    }
    #[test]
    fn undo_history_limit_defaults_and_round_trips() {
        let directory = tempdir().expect("create settings directory");
        let path = directory.path();
        fs::write(path.join(EDITOR_SETTINGS_FILE), "max_recent_files = 15")
            .expect("write settings without a history limit");
        let editor = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let reloaded = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let common = Store::new(path.to_path_buf(), "settings.toml");
        let saver = EditorSettingsSaver::new(editor.clone(), common);

        block_on(Compat::new(async {
            editor.load().await.expect("load existing editor settings");
            assert_eq!(
                editor.with(|settings| settings.undo_history_limit),
                DEFAULT_UNDO_HISTORY_LIMIT
            );
            assert!(
                saver
                    .editor
                    .edit(|settings| settings.undo_history_limit = 0)
                    .await
            );
            reloaded.load().await.expect("reload persisted settings");
            assert_eq!(reloaded.with(|settings| settings.undo_history_limit), 0);
            assert_eq!(reloaded.with(|settings| settings.max_recent_files), 15);
        }));
    }

    #[test]
    fn theme_defaults_to_system_and_round_trips() {
        let directory = tempdir().expect("create settings directory");
        let path = directory.path();
        fs::write(path.join(EDITOR_SETTINGS_FILE), "max_recent_files = 15")
            .expect("write settings without a theme");
        let editor = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let reloaded = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let common = Store::new(path.to_path_buf(), "settings.toml");
        let saver = EditorSettingsSaver::new(editor.clone(), common);

        block_on(Compat::new(async {
            editor.load().await.expect("load existing editor settings");
            assert_eq!(
                saver.editor.with(|settings| settings.theme),
                ThemePreference::System
            );

            for theme in [
                ThemePreference::Light,
                ThemePreference::Dark,
                ThemePreference::System,
            ] {
                assert!(
                    saver
                        .editor
                        .edit(move |settings| settings.theme = theme)
                        .await
                );
                reloaded.load().await.expect("reload persisted theme");
                assert_eq!(reloaded.with(|settings| settings.theme), theme);
                assert_eq!(reloaded.with(|settings| settings.max_recent_files), 15);
            }
        }));
    }

    #[test]
    fn recent_file_limit_save_and_retry() {
        let directory = tempdir().expect("create temporary settings directory");
        let filename = EDITOR_SETTINGS_FILE;
        let store = Store::<EditorSettings>::new(directory.path().to_path_buf(), filename);
        let reloaded = Store::<EditorSettings>::new(directory.path().to_path_buf(), filename);
        let common = Store::new(directory.path().to_path_buf(), "settings.toml");
        let saver = EditorSettingsSaver::new(store, common);

        let result = saver
            .editor
            .edit(|settings| settings.max_recent_files = 250);
        block_on(Compat::new(async {
            assert!(result.await);
            reloaded.load().await.expect("reload initial save");
            assert_eq!(reloaded.with(|settings| settings.max_recent_files), 250);

            let temporary_path = directory.path().join(format!("{filename}.tmp"));
            fs::create_dir(&temporary_path).expect("block settings writes");
            // An unchanged value succeeds even when the file cannot be written.
            assert!(
                saver
                    .editor
                    .edit(|settings| settings.max_recent_files = 250)
                    .await
            );
            let result = saver.editor.edit(|settings| settings.max_recent_files = 0);
            let retry = saver.editor.edit(|settings| settings.max_recent_files = 0);
            assert!(!result.await);
            assert_eq!(saver.editor.with(|settings| settings.max_recent_files), 250);
            reloaded.load().await.expect("reload after failed save");
            assert_eq!(reloaded.with(|settings| settings.max_recent_files), 250);

            fs::remove_dir(temporary_path).expect("allow settings writes again");
            drop(retry);
            saver.finish().await;
            reloaded.load().await.expect("reload successful retry");
            assert_eq!(reloaded.with(|settings| settings.max_recent_files), 0);
        }));
    }

    #[test]
    fn drains_editor_and_shared_settings_edits_on_shutdown() {
        let directory = tempdir().expect("create temporary settings directory");
        let path = directory.path();
        let editor = Store::<EditorSettings>::new(path.to_path_buf(), EDITOR_SETTINGS_FILE);
        let common = Store::<CommonSettings>::new(path.to_path_buf(), "settings.toml");
        let saver = EditorSettingsSaver::new(editor.clone(), common);
        let external = Store::<CommonSettings>::new(path.to_path_buf(), "settings.toml");

        block_on(Compat::new(async {
            let recent_files = saver.editor.edit(|settings| settings.max_recent_files = 25);
            let enabled = !saver.common.with(|settings| settings.update_check);
            let update_check = saver
                .common
                .edit(move |settings| settings.update_check = enabled);
            let telemetry = saver.common.edit(|settings| settings.set_telemetry(true));
            let language = saver
                .common
                .edit(|settings| settings.language = Some("fr-FR".into()));

            external
                .with_mut(|settings| settings.stop_hotkey = Some("none".to_owned()))
                .await
                .expect("change a shared setting from another store");
            // Shutdown still owns the writes if the UI stops waiting.
            drop((recent_files, update_check, telemetry, language));
            saver.finish().await;
            editor.load().await.expect("reload editor settings");
            external.load().await.expect("reload shared settings");
            assert_eq!(editor.with(|settings| settings.max_recent_files), 25);
            assert_eq!(external.with(|settings| settings.update_check), enabled);
            assert!(external.with(|settings| settings.telemetry.is_some()));
            assert!(external.with(|settings| settings.language.as_deref() == Some("fr-FR")));
            assert!(external.with(|settings| settings.stop_hotkey.as_deref() == Some("none")));
        }));
    }
}

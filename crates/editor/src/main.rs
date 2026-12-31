#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{cell::Cell, env, future::ready, path::PathBuf, rc::Rc};

use actiona_common::sentry::setup_crash_reporting;
use async_compat::Compat;
use color_eyre::{Result, eyre::eyre};
use execution::ExecutionManager;
use file_format::Script;
use futures::executor::block_on;
use gpui_kit::{
    App, AppContext as _, TitlebarOptions, WindowBounds, WindowOptions, application,
    assets::AllAssets, init,
};
#[cfg(target_os = "linux")]
use gpui_kit::{Bounds, Pixels, Window};
use tokio::sync::oneshot;

use crate::{
    editor::Editor,
    settings::{EditorConfig, EditorSettingsSaver, EditorState},
    theme::ThemePreference,
    translations::Translations,
};

mod action_drag_preview;
mod action_icons;
mod action_list;
mod command_palette;
mod description_tooltip;
mod editor;
mod menubar;
mod model_picker;
mod parameters_panel;
mod platform_badges;
mod script;
mod script_panel;
mod settings;
mod shortcuts;
mod startup;
mod theme;
mod translations;
#[cfg(unix)]
mod x11;

#[allow(clippy::needless_raw_strings)]
pub(crate) mod built_info {
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

#[cfg(target_os = "linux")]
fn restore_x11_position(window: &Window, bounds: Bounds<Pixels>) -> Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let native_handle = HasWindowHandle::window_handle(window)
        .map_err(|err| eyre!("failed to get native window handle ({err})"))?;

    let RawWindowHandle::Xcb(handle) = native_handle.as_raw() else {
        return Ok(());
    };

    let origin = bounds.to_device_pixels(window.scale_factor()).origin;
    x11::Window::connect(handle.window.get())?.move_to(origin.x.0, origin.y.0)
}

#[cfg(target_os = "linux")]
fn restore_window_position(window: &Window, input_bounds: Option<WindowBounds>) {
    // Workaround GPUI bug #64447 -- https://github.com/zed-industries/zed/issues/64447
    if let Some(WindowBounds::Windowed(bounds)) = input_bounds {
        let mut pending_bounds = Some(bounds);

        window
            .observe_window_visibility(move |visibility, window, _| {
                if visibility.is_visible()
                    && let Some(bounds) = pending_bounds.take()
                    && let Err(err) = restore_x11_position(window, bounds)
                {
                    eprintln!("Failed to restore window position ({err})");
                }
            })
            .detach();
    }
}

fn run(
    cx: &mut App,
    output_state: Rc<Cell<Option<EditorState>>>,
    shutdown: Rc<Cell<ExecutionManager>>,
    state: EditorState,
    settings_saver: EditorSettingsSaver,
    document: Option<PathBuf>,
) -> Result<()> {
    let input_bounds = state.window_bounds.map(WindowBounds::from);
    let close_state = output_state.clone();
    let (window, editor) = gpui_kit::open_window(
        WindowOptions {
            window_bounds: input_bounds,
            titlebar: Some(TitlebarOptions {
                title: Some("Actiona 4".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        cx,
        move |window, cx| {
            #[cfg(target_os = "linux")]
            restore_window_position(window, input_bounds);
            let editor_settings = settings_saver.editor.clone();
            editor_settings
                .with(|settings| settings.theme)
                .apply(window, cx);
            window
                .observe_window_appearance(move |window, cx| {
                    if editor_settings.with(|settings| settings.theme == ThemePreference::System) {
                        ThemePreference::System.apply(window, cx);
                    }
                })
                .detach();

            let editor = cx.new(|cx| Editor::new(window, cx, settings_saver, state, Script::new()));
            editor.update(cx, |editor, cx| {
                Editor::watch_interrupts(window, cx);
                editor.start_interactive(window, cx);
                if let Some(path) = document {
                    // The open workflow checks for dialogs on the window's root,
                    // which GPUI Kit installs after this builder returns.
                    cx.defer_in(window, move |editor, window, cx| {
                        editor.open_script(Some(path), window, cx);
                    });
                }
            });
            let close_editor = editor.clone();
            window.on_window_should_close(cx, move |window, cx| {
                if !close_editor.update(cx, |editor, cx| editor.confirm_close(window, cx)) {
                    return false;
                }

                Editor::close_settings(&close_editor, window, cx);
                close_editor.update(cx, |editor, cx| {
                    close_state.set(Some(editor.collect_state(window, cx)));
                    editor.close_panels(cx);
                });
                true
            });

            editor
        },
    )
    .map_err(|err| eyre!("failed to open editor window: {err}"))?;

    // App-wide quit can bypass the window's close callback.
    cx.on_app_quit(move |cx| {
        shutdown.set(editor.update(cx, |editor, _| editor.take_manager()));
        if let Ok(state) = window.update(cx, |_, window, cx| {
            Editor::close_settings(&editor, window, cx);
            editor.update(cx, |editor, cx| editor.collect_state(window, cx))
        }) {
            output_state.set(Some(state));
        }
        ready(())
    })
    .detach();

    Ok(())
}

fn main() -> Result<()> {
    let _guard = setup_crash_reporting(built_info::PKG_NAME)?;

    let document = match startup::parse(env::args_os().skip(1))? {
        startup::Mode::ScriptUi(key) => return script_ui::run(key),
        #[cfg(target_os = "linux")]
        startup::Mode::Text(path) => return startup::open_text(&path),
        startup::Mode::Editor(document) => document,
    };
    let config = block_on(Compat::new(EditorConfig::load()))?;
    let state = config.state.with(Clone::clone);

    let (startup_tx, mut startup_rx) = oneshot::channel::<Result<()>>();
    let output_state = Rc::new(Cell::new(None));

    let translations = config
        .common
        .with(|settings| Translations::load(settings.language.as_deref()))?;

    let local_output_state = output_state.clone();
    let shutdown = Rc::new(Cell::new(ExecutionManager::default()));
    let on_quit = shutdown.clone();
    let settings_saver = EditorSettingsSaver::new(config.editor, config.common);
    let window_settings_saver = settings_saver.clone();
    application().with_assets(AllAssets).run(move |cx| {
        init(cx);
        window_settings_saver.editor.with(|settings| {
            shortcuts::KeyboardShortcuts::load(&settings.keyboard_shortcuts, cx).install(cx);
        });

        cx.set_global(settings::AiEnabled(
            window_settings_saver.common.with(|s| s.ai_enabled),
        ));
        cx.set_global(translations);

        let result = run(
            cx,
            local_output_state,
            on_quit,
            state,
            window_settings_saver,
            document,
        );

        if result.is_err() {
            cx.spawn(async |cx| cx.update(|app| app.quit())).detach();
        }

        let _ = startup_tx.send(result);
    });

    startup_rx.try_recv()??;
    block_on(Compat::new(async {
        // GPUI limits quit callbacks. Wait outside the event loop so a busy
        // worker still gets its full graceful shutdown interval.
        shutdown.take().shutdown().await;
        settings_saver.finish().await;
        if let Some(window_state) = output_state.take() {
            config.state.replace(window_state).await?;
        }
        Ok(())
    }))
}

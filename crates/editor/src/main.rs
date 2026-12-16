#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{cell::Cell, future::ready, rc::Rc};

use actiona_common::sentry::setup_crash_reporting;
use async_compat::Compat;
use color_eyre::{Result, eyre::eyre};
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
    settings::{EditorConfig, EditorSettingsSaver, ScriptColumnLayout},
    theme::ThemePreference,
    translations::Translations,
};

mod action_drag_preview;
mod action_icons;
mod action_list;
mod command_palette;
mod editor;
mod menubar;
mod script;
mod script_panel;
mod settings;
mod shortcuts;
mod theme;
mod translations;

#[allow(clippy::needless_raw_strings)]
pub(crate) mod built_info {
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

#[cfg(target_os = "linux")]
fn restore_x11_position(window: &Window, bounds: Bounds<Pixels>) -> Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask, Gravity};

    let native_handle = HasWindowHandle::window_handle(window)
        .map_err(|err| eyre!("failed to get native window handle ({err})"))?;

    let RawWindowHandle::Xcb(handle) = native_handle.as_raw() else {
        return Ok(());
    };

    let (connection, _) = x11rb::connect(None)?;
    let window_id = handle.window.get();
    let root = connection.get_geometry(window_id)?.reply()?.root;
    let message_type = connection
        .intern_atom(false, b"_NET_MOVERESIZE_WINDOW")?
        .reply()?
        .atom;

    let origin = bounds.to_device_pixels(window.scale_factor()).origin;
    // Bits 8 and 9 mark X and Y as present. Bit 12 identifies the application.
    let flags = u32::from(Gravity::STATIC) | (1 << 8) | (1 << 9) | (1 << 12);
    let data = [
        flags,
        origin.x.0.cast_unsigned(),
        origin.y.0.cast_unsigned(),
        0,
        0,
    ];

    connection
        .send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ClientMessageEvent::new(32, window_id, message_type, data),
        )?
        .check()?;

    Ok(())
}

struct WindowState {
    bounds: WindowBounds,
    script_columns: Vec<ScriptColumnLayout>,
}

fn run(
    cx: &mut App,
    output_state: Rc<Cell<Option<WindowState>>>,
    input_bounds: Option<WindowBounds>,
    script_columns: Vec<ScriptColumnLayout>,
    settings_saver: EditorSettingsSaver,
) -> Result<()> {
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
            // Workaround GPUI bug #64447 -- https://github.com/zed-industries/zed/issues/64447
            #[cfg(target_os = "linux")]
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

            let editor = cx.new(|cx| Editor::new(window, cx, settings_saver, &script_columns));
            let close_editor = editor.clone();
            window.on_window_should_close(cx, move |window, cx| {
                if !close_editor.update(cx, |editor, cx| editor.confirm_close(window, cx)) {
                    return false;
                }

                Editor::close_settings(&close_editor, window, cx);
                close_state.set(Some(WindowState {
                    bounds: window.window_bounds(),
                    script_columns: close_editor.read(cx).collect_script_column_layout(cx),
                }));
                true
            });

            editor
        },
    )
    .map_err(|err| eyre!("failed to open editor window: {err}"))?;

    // App-wide quit can bypass the window's close callback.
    cx.on_app_quit(move |cx| {
        if let Ok(state) = window.update(cx, |_, window, cx| {
            Editor::close_settings(&editor, window, cx);
            WindowState {
                bounds: window.window_bounds(),
                script_columns: editor.read(cx).collect_script_column_layout(cx),
            }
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

    let config = block_on(Compat::new(EditorConfig::load()))?;
    let (window_bounds, script_columns) = config
        .state
        .with(|state| (state.window_bounds, state.script_columns.clone()));

    let (startup_tx, mut startup_rx) = oneshot::channel::<Result<()>>();
    let output_state = Rc::new(Cell::new(None));

    let translations = config
        .editor
        .with(|settings| Translations::load(settings.language.as_deref()))?;

    let local_output_state = output_state.clone();
    let settings_saver = EditorSettingsSaver::new(config.editor, config.common);
    let window_settings_saver = settings_saver.clone();
    application().with_assets(AllAssets).run(move |cx| {
        init(cx);
        window_settings_saver.editor.with(|settings| {
            shortcuts::KeyboardShortcuts::load(&settings.keyboard_shortcuts, cx).install(cx);
        });

        cx.set_global(translations);

        let result = run(
            cx,
            local_output_state,
            window_bounds.map(WindowBounds::from),
            script_columns,
            window_settings_saver,
        );

        if result.is_err() {
            cx.spawn(async |cx| cx.update(|app| app.quit())).detach();
        }

        let _ = startup_tx.send(result);
    });

    startup_rx.try_recv()??;
    block_on(Compat::new(async {
        settings_saver.finish().await;
        if let Some(window_state) = output_state.take() {
            config
                .state
                .with_mut(|state| {
                    state.window_bounds = Some(window_state.bounds.into());
                    state.script_columns = window_state.script_columns;
                })
                .await?;
        }
        Ok(())
    }))
}

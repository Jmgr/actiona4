#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{cell::Cell, collections::HashMap, env, rc::Rc, sync::Arc, time::Duration};

use actiona_common::sentry::setup_crash_reporting;
use color_eyre::{
    Result,
    eyre::{OptionExt as _, eyre},
};
use extension::{
    Extension,
    protocols::ui::{UiProtocol, UiProtocolExtension, WindowDescription},
};
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Entity, QuitMode, Render, TitlebarOptions, Window, WindowBounds,
    WindowId, WindowKind, WindowOptions, application, assets::AllAssets, component::Theme,
};
use tokio::{
    runtime::Builder,
    sync::{mpsc, oneshot},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use ui_types::MessageBoxResult;
use uuid::Uuid;

mod dialog;
mod message_box;
mod translations;
mod viewer;

use translations::Translations;

struct OpenWindow {
    handle: AnyWindowHandle,
    answer: Rc<Cell<MessageBoxResult>>,
}

fn open(description: WindowDescription, cx: &mut App) -> Result<OpenWindow> {
    match description {
        WindowDescription::Show { title, content } => Ok(OpenWindow {
            handle: viewer::open(title, content, cx)?,
            answer: Rc::new(Cell::new(MessageBoxResult::Ok)),
        }),
        WindowDescription::MessageBox(options) => message_box::open(options, cx),
    }
}

fn open_window<V: Render>(
    title: String,
    layout: dialog::Layout,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> Result<AnyWindowHandle> {
    let title = if title.is_empty() {
        "Actiona".to_owned()
    } else {
        title
    };
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            layout.initial,
            cx,
        ))),
        window_min_size: Some(layout.minimum),
        // GPUI makes a dialog modal to the focused window. Concurrent
        // script windows must remain independently interactive.
        kind: if cx.active_window().is_none() {
            WindowKind::Dialog
        } else {
            WindowKind::Normal
        },
        is_minimizable: false,
        is_resizable: layout.resizable,
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        #[cfg(target_os = "linux")]
        if !window.is_resizable()
            && let Err(error) = dialog::fix_x11_size(window)
        {
            eprintln!("Could not configure dialog decorations: {error}");
        }
        Theme::change(window.appearance(), None, cx);
        window
            .observe_window_appearance(|window, cx| Theme::change(window.appearance(), None, cx))
            .detach();
        build(window, cx)
    })
    .map(|(handle, _)| handle)
    .map_err(|error| eyre!("Could not open window: {error}"))
}

#[cfg(test)]
fn init_test(cx: &mut App) {
    gpui_kit::init(cx);
    cx.set_global(Translations::load(Some("en-US")).unwrap());
}

enum Command {
    Open(Uuid, WindowDescription, oneshot::Sender<Result<()>>),
    Close(Uuid, oneshot::Sender<()>),
    Closed(WindowId),
    Quit,
}

struct Bridge(mpsc::UnboundedSender<Command>);

impl UiProtocolExtension for Bridge {
    async fn open(&self, id: Uuid, description: WindowDescription) -> Result<Result<(), String>> {
        let (reply, result) = oneshot::channel();
        self.0
            .send(Command::Open(id, description, reply))
            .map_err(|_| eyre!("UI stopped"))?;
        Ok(result.await?.map_err(|error| error.to_string()))
    }

    async fn close(&self, id: Uuid) -> Result<()> {
        let (reply, result) = oneshot::channel();
        self.0
            .send(Command::Close(id, reply))
            .map_err(|_| eyre!("UI stopped"))?;
        Ok(result.await?)
    }
}

fn main() -> Result<()> {
    let _guard = setup_crash_reporting(env!("CARGO_PKG_NAME"))?;
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let translations = Translations::configured();
    let tracker = TaskTracker::new();
    let token = CancellationToken::new();
    let (commands, mut incoming) = mpsc::unbounded_channel();
    let extension = Arc::new(Extension::<UiProtocol>::with_handler_impl(
        env::args().nth(1).ok_or_eyre("expected a key")?.into(),
        tracker.clone(),
        token.clone(),
        Duration::from_secs(30),
        Bridge(commands.clone()),
    ));
    let handle = runtime.handle().clone();
    let shutdown = token.clone();
    let tasks = tracker.clone();
    application()
        .with_quit_mode(QuitMode::Explicit)
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_global(translations);
            let connection = Arc::clone(&extension);
            let quit = commands.clone();
            tasks.spawn_on(
                async move {
                    if let Err(error) = connection.run().await {
                        eprintln!("UI extension stopped: {error}");
                    }
                    let _ = quit.send(Command::Quit);
                },
                &handle,
            );
            cx.on_window_closed(move |_, id| {
                let _ = commands.send(Command::Closed(id));
            })
            .detach();

            cx.spawn(async move |cx| {
                let mut windows = HashMap::<Uuid, OpenWindow>::new();
                while let Some(command) = incoming.recv().await {
                    match command {
                        Command::Open(id, description, reply) => {
                            let result = cx.update(|cx| open(description, cx));
                            let _ = reply.send(result.map(|window| {
                                windows.insert(id, window);
                            }));
                        }
                        Command::Close(id, reply) => {
                            if let Some(window) = windows.remove(&id) {
                                let _ = window
                                    .handle
                                    .update(cx, |_, window, _| window.remove_window());
                            }
                            let _ = reply.send(());
                        }
                        Command::Closed(window_id) => {
                            // Programmatically closed windows were already removed.
                            if let Some((&id, window)) = windows
                                .iter()
                                .find(|(_, w)| w.handle.window_id() == window_id)
                            {
                                let result = window.answer.get();
                                windows.remove(&id);
                                let connection = extension.clone();
                                let stop = shutdown.clone();
                                tasks.spawn_on(
                                    async move {
                                        if connection.dismissed(id, result).await.is_err() {
                                            stop.cancel();
                                        }
                                    },
                                    &handle,
                                );
                            }
                        }
                        Command::Quit => {
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
        });
    token.cancel();
    tracker.close();
    runtime.block_on(tracker.wait());
    Ok(())
}

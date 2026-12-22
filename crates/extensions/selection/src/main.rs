#![cfg_attr(windows, windows_subsystem = "console")]

#[cfg(not(windows))]
use std::sync::Arc;
use std::{env, time::Duration};

use actiona_common::sentry::setup_crash_reporting;
use color_eyre::{
    Result,
    eyre::{OptionExt, eyre},
};
use extension::{
    Extension,
    protocols::selection::{SelectionProtocol, SelectionProtocolExtension},
};
use parking_lot::Mutex;
#[cfg(not(windows))]
use tokio::sync::Notify;
use tokio::{
    runtime::Builder,
    sync::{oneshot, watch},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use types::{Point, Rect};
use uuid::Uuid;
use winit::event_loop::{EventLoop, EventLoopProxy};

use crate::{app::App, events::AppEvent, screenshot::capture_screenshot};

mod app;
#[cfg(not(windows))]
mod cursor_tracker;
mod events;
mod magnifier;
mod picker;
mod screenshot;
mod text;

#[allow(clippy::needless_raw_strings)]
mod built_info {
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

struct SelectionExtension {
    #[cfg(not(windows))]
    request_overlay: Arc<Notify>,
    overlay: watch::Receiver<Option<EventLoopProxy<AppEvent>>>,
    shutdown: CancellationToken,
    pick: Mutex<Option<(Uuid, CancellationToken)>>,
}

impl SelectionProtocolExtension for SelectionExtension {
    async fn select_rect(&self) -> Result<Option<Rect>> {
        let proxy = self.overlay().await?;
        let screenshot = capture_screenshot().await?;
        let (response, selection) = oneshot::channel();
        proxy
            .send_event(AppEvent::SelectRect {
                screenshot,
                response,
            })
            .map_err(|_| eyre!("selection event loop is not available"))?;
        selection
            .await
            .map_err(|_| eyre!("selection request was cancelled"))
    }

    async fn select_position(&self) -> Result<Option<Point>> {
        let proxy = self.overlay().await?;
        let screenshot = capture_screenshot().await?;
        let (response, selection) = oneshot::channel();
        proxy
            .send_event(AppEvent::SelectPosition {
                held: None,
                screenshot,
                response,
            })
            .map_err(|_| eyre!("selection event loop is not available"))?;
        selection
            .await
            .map_err(|_| eyre!("selection request was cancelled"))
    }

    async fn pick_position(&self, id: Uuid) -> Result<Option<Point>> {
        let stop = self.pick_token(id);
        if stop.is_cancelled() {
            return Ok(None);
        }
        #[cfg(not(windows))]
        return picker::pick(&stop).await;
        #[cfg(windows)]
        picker::pick(&self.overlay().await?, &stop).await
    }

    async fn cancel_pick(&self, id: Uuid) -> Result<()> {
        self.pick_token(id).cancel();
        Ok(())
    }
}

impl SelectionExtension {
    async fn overlay(&self) -> Result<EventLoopProxy<AppEvent>> {
        let mut ready = self.overlay.clone();
        #[cfg(not(windows))]
        if ready.borrow().is_none() {
            self.request_overlay.notify_one();
        }
        let proxy = ready.wait_for(Option::is_some).await?;
        proxy
            .clone()
            .ok_or_eyre("selection event loop is not available")
    }

    // RPC handlers can be scheduled in either order. The worker allows one
    // outstanding pick and awaits both replies before starting another.
    fn pick_token(&self, id: Uuid) -> CancellationToken {
        let mut active = self.pick.lock();
        if let Some((other, token)) = active.as_ref()
            && *other == id
        {
            return token.clone();
        }
        let token = self.shutdown.child_token();
        *active = Some((id, token.clone()));
        token
    }
}

fn main() -> Result<()> {
    let _guard = setup_crash_reporting(built_info::PKG_NAME)?;
    let runtime = Builder::new_multi_thread().enable_all().build()?;
    let task_tracker = TaskTracker::new();
    let cancellation_token = CancellationToken::new();

    #[cfg(not(windows))]
    let request_overlay = Arc::new(Notify::new());
    let (publish_overlay, overlay) = watch::channel(None);
    // Windows uses winit for the drag picker as well, and needs its DPI
    // setup before capturing the desktop.
    #[cfg(windows)]
    let event_loop = EventLoop::<AppEvent>::with_user_event().build()?;

    let extension = Extension::<SelectionProtocol>::with_handler_impl(
        env::args().nth(1).ok_or_eyre("expected a key")?.into(),
        task_tracker.clone(),
        cancellation_token.clone(),
        Duration::from_mins(1),
        SelectionExtension {
            #[cfg(not(windows))]
            request_overlay: request_overlay.clone(),
            overlay: overlay.clone(),
            shutdown: cancellation_token.clone(),
            pick: Mutex::default(),
        },
    );

    let extension_task =
        task_tracker.spawn_on(async move { extension.run().await }, runtime.handle());
    let shutdown_token = cancellation_token.clone();
    let shutdown_task = task_tracker.spawn_on(
        async move {
            match extension_task.await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("selection extension stopped: {error:?}"),
                Err(error) => eprintln!("selection extension task failed: {error}"),
            }
            shutdown_token.cancel();
            if let Some(proxy) = overlay.borrow().as_ref() {
                let _ = proxy.send_event(AppEvent::Shutdown);
            }
        },
        runtime.handle(),
    );

    // The X11 drag picker uses x11rb for both input and rendering. Leave
    // winit and its XInput device listener unloaded until a script requests
    // a full-screen overlay. Only the main thread may create the event loop.
    #[cfg(not(windows))]
    runtime.block_on(async {
        tokio::select! {
            () = request_overlay.notified() => (),
            () = cancellation_token.cancelled() => (),
        }
    });

    if !cancellation_token.is_cancelled() {
        #[cfg(not(windows))]
        let event_loop = EventLoop::<AppEvent>::with_user_event().build()?;
        let proxy = event_loop.create_proxy();
        let mut app = App::new(&proxy, &task_tracker);
        publish_overlay.send_replace(Some(proxy));
        // Shutdown can race with building the loop. Once published, the
        // shutdown task can wake it directly.
        if !cancellation_token.is_cancelled() {
            let _entered = runtime.enter();
            event_loop.run_app(&mut app)?;
        }
    }

    drop(publish_overlay);
    cancellation_token.cancel();
    task_tracker.close();
    runtime.block_on(async {
        let _ = shutdown_task.await;
        task_tracker.wait().await;
    });

    Ok(())
}

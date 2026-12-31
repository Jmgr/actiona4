use std::{
    collections::HashMap, env::consts::EXE_EXTENSION, path::PathBuf, sync::Arc, time::Duration,
};

use color_eyre::{
    Result,
    eyre::{ensure, eyre},
};
use extension::{
    Host,
    host::ProcessGroup,
    protocols::ui::{MessageBody, ShowContent, UiProtocol, UiProtocolHost, WindowDescription},
};
use parking_lot::Mutex;
use tokio::{
    sync::{Mutex as AsyncMutex, oneshot},
    time::timeout,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use ui_types::{MessageBoxOptions, MessageBoxResult};
use uuid::Uuid;

// Only startup and short control RPCs have a deadline. Viewing time is unlimited.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const RPC_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default)]
struct Pending(Arc<Mutex<HashMap<Uuid, oneshot::Sender<MessageBoxResult>>>>);

impl UiProtocolHost for Pending {
    async fn dismissed(&self, id: Uuid, result: MessageBoxResult) -> Result<()> {
        let sender = self.0.lock().remove(&id);
        if let Some(sender) = sender {
            let _ = sender.send(result);
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Session {
    tracker: TaskTracker,
    host: Arc<Host<UiProtocol>>,
    pending: Pending,
    stopped: CancellationToken,
}

#[derive(Debug)]
pub struct UiClient {
    directory: PathBuf,
    tracker: TaskTracker,
    shutdown: CancellationToken,
    group: ProcessGroup,
    session: AsyncMutex<Option<Arc<Session>>>,
}

impl UiClient {
    pub(super) const fn new(
        directory: PathBuf,
        tracker: TaskTracker,
        shutdown: CancellationToken,
        group: ProcessGroup,
    ) -> Self {
        Self {
            directory,
            tracker,
            shutdown,
            group,
            session: AsyncMutex::const_new(None),
        }
    }

    pub async fn show(&self, content: ShowContent, title: Option<String>) -> Result<()> {
        self.session()
            .await?
            .open(WindowDescription::Show {
                title: title.unwrap_or_default(),
                content,
            })
            .await?;
        Ok(())
    }

    pub async fn message_box(
        &self,
        options: MessageBoxOptions<MessageBody>,
    ) -> Result<MessageBoxResult> {
        self.session()
            .await?
            .open(WindowDescription::MessageBox(options))
            .await
    }

    async fn session(&self) -> Result<Arc<Session>> {
        let mut slot = self.session.lock().await;
        if let Some(session) = slot.as_ref().filter(|s| !s.stopped.is_cancelled()) {
            return Ok(Arc::clone(session));
        }
        let path = self
            .directory
            .join("actiona-editor")
            .with_extension(EXE_EXTENSION);
        ensure!(path.is_file(), "Script UI requires {}", path.display());
        let stopped = self.shutdown.child_token();
        // An interrupted startup must also terminate the half-started child.
        let guard = stopped.clone().drop_guard();
        let pending = Pending::default();
        let host = Arc::new(
            Host::<UiProtocol>::with_handler_impl(
                &path,
                self.tracker.clone(),
                stopped.clone(),
                RPC_TIMEOUT,
                pending.clone(),
            )
            .await?
            .with_arguments(&["--script-ui"])
            .with_process_group(self.group),
        );
        let (ready, connected) = oneshot::channel();
        let supervisor = Arc::clone(&host);
        let lifetime = stopped.clone().drop_guard();
        self.tracker.spawn(async move {
            let _lifetime = lifetime;
            if let Err(error) = supervisor.run_once(ready).await {
                tracing::warn!("Script UI stopped: {error}");
            }
        });
        timeout(CONNECT_TIMEOUT, connected)
            .await
            .map_err(|_| eyre!("Script UI startup timed out"))?
            .map_err(|_| eyre!("Script UI could not start. Check the graphical display."))?;
        let session = Arc::new(Session {
            tracker: self.tracker.clone(),
            host,
            pending,
            stopped: guard.disarm(),
        });
        *slot = Some(Arc::clone(&session));
        Ok(session)
    }
}

impl Session {
    async fn open(self: &Arc<Self>, description: WindowDescription) -> Result<MessageBoxResult> {
        let session = Arc::clone(self);
        let (mut reply, result) = oneshot::channel();
        // The worker outlives a dropped caller. Waiting for the open ACK before
        // closing prevents a cancel racing ahead of creation on the IPC thread.
        self.tracker.spawn(async move {
            if reply.is_closed() {
                return;
            }
            let id = Uuid::new_v4();
            let (sender, dismissed) = oneshot::channel();
            session.pending.0.lock().insert(id, sender);
            let outcome = tokio::select! {
                () = session.stopped.cancelled() => Err(eyre!("Script UI disconnected")),
                opened = session.host.open(id, description) => opened,
            };
            match outcome {
                Err(error) => {
                    // A transport timeout can leave an unacknowledged window.
                    session.stopped.cancel();
                    let _ = reply.send(Err(error));
                }
                Ok(Err(message)) => {
                    let _ = reply.send(Err(eyre!(message)));
                }
                Ok(Ok(())) => tokio::select! {
                    () = session.stopped.cancelled() => {
                        let _ = reply.send(Err(eyre!("Script UI disconnected")));
                    }
                    result = dismissed => {
                        let _ = reply.send(result.map_err(|_| eyre!("UI window lost")));
                    }
                    () = reply.closed() => {
                        if session.host.close(id).await.is_err() { session.stopped.cancel(); }
                    }
                },
            }
            session.pending.0.lock().remove(&id);
        });
        result.await.map_err(|_| eyre!("Script UI disconnected"))?
    }
}

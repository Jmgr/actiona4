use std::{path::Path, process::Stdio, sync::Arc, time::Duration};

use color_eyre::{
    Result,
    eyre::{Context, bail, ensure, eyre},
};
#[cfg(windows)]
use extension::host::job;
use extension::{IpcExtension, IpcHost};
use file_format::script::SnapshotResources;
use tokio::{
    process::{Child, Command},
    select,
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use super::{
    Event, EventReply, ExecutionId, Input, Outcome, PROTOCOL_VERSION, RPC_TIMEOUT, Reply, Request,
    Worker, WorkerRole, interactive::Requests,
};

pub const GRACE: Duration = Duration::from_secs(3);
const STARTUP: Duration = Duration::from_secs(30);

/// One execution. Dropping the handle requests cancellation. Await completion
/// before starting a replacement or shutting down the supervising Tokio runtime.
pub struct WorkerProcess {
    pub id: ExecutionId,
    stop: CancellationToken,
    task: JoinHandle<Result<Outcome>>,
}

impl WorkerProcess {
    /// The returned receiver fires after the script loads, immediately before dispatch.
    pub async fn spawn(
        runner: &Path,
        script: &Path,
        tasks: &TaskTracker,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        Self::spawn_with(
            runner,
            ExecutionId::default(),
            Input::File(script.to_owned()),
            None,
            CancellationToken::new(),
            tasks,
        )
        .await
    }

    pub(super) async fn spawn_with(
        runner: &Path,
        id: ExecutionId,
        input: Input,
        resources: Option<SnapshotResources>,
        stop: CancellationToken,
        tasks: &TaskTracker,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        let process = Process::spawn(
            runner,
            WorkerRole::Execution,
            resources.map(|r| (id, r)),
            tasks,
        )
        .await?;
        let (started, on_started) = oneshot::channel();
        let session = Session::Execution { id, input, started };
        let task = tasks.spawn(process.supervise(session, stop.clone()));
        Ok((Self { id, stop, task }, on_started))
    }

    /// Clone before awaiting completion to retain an independent Stop control.
    #[must_use]
    pub fn cancellation_token(&self) -> CancellationToken {
        self.stop.clone()
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    /// Returns process and transport failures as errors, and script outcomes
    /// only after the child has been reaped.
    pub async fn wait(mut self) -> Result<Outcome> {
        (&mut self.task).await?
    }
}

impl Drop for WorkerProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct Process {
    child: Child,
    host: IpcHost<Worker>,
    events: mpsc::UnboundedReceiver<Event>,
}

impl Process {
    pub(super) async fn spawn(
        runner: &Path,
        role: WorkerRole,
        resources: Option<(ExecutionId, SnapshotResources)>,
        tasks: &TaskTracker,
    ) -> Result<Self> {
        let (tx, events) = mpsc::unbounded_channel();
        let host = worker_host(resources, tx, tasks.clone()).await?;
        let mut command = Command::new(runner);
        command
            .arg("editor-worker")
            .arg(host.key().to_string())
            .stdin(Stdio::null())
            .kill_on_drop(true);
        if role == WorkerRole::Interactive {
            command.arg("--interactive");
        }
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                release_listener(&host).await;
                return Err(error).wrap_err_with(|| format!("starting {}", runner.display()));
            }
        };
        Ok(Self {
            child,
            host,
            events,
        })
    }
}

async fn worker_host(
    resources: Option<(ExecutionId, SnapshotResources)>,
    events: mpsc::UnboundedSender<Event>,
    tasks: TaskTracker,
) -> Result<IpcHost<Worker>> {
    let resources = resources.map(|(id, source)| (id, Arc::new(source)));
    IpcHost::<Worker>::with_handler(RPC_TIMEOUT, move |event| {
        let resources = resources.clone();
        let events = events.clone();
        let tasks = tasks.clone();
        async move {
            Some(match event {
                Event::AttachmentChunk(other, attachment, index) => {
                    let Some((_, source)) = resources.filter(|(id, _)| other == *id) else {
                        return Some(Err("unknown snapshot".into()));
                    };
                    tasks
                        .spawn_blocking(move || source.chunk(attachment, index))
                        .await
                        .map_err(|error| error.to_string())
                        .and_then(|result| result.map_err(|error| error.to_string()))
                        .map(EventReply::AttachmentChunk)
                }
                event => {
                    // Lifecycle confirmations are sent when the supervisor consumes
                    // the event. Interactive notifications need no confirmation.
                    let _ = events.send(event);
                    return None;
                }
            })
        }
    })
    .await
}

// ipc-rpc blocks a thread in accept until its one-shot server gets a client.
// If the child never connected, let that thread finish before dropping the host.
async fn release_listener(host: &IpcHost<Worker>) {
    if timeout(Duration::ZERO, host.wait_for_client_to_connect())
        .await
        .is_err()
    {
        let _ = IpcExtension::<Worker>::new(host.key(), RPC_TIMEOUT).await;
    }
}

pub enum Session<'a> {
    Execution {
        id: ExecutionId,
        input: Input,
        started: oneshot::Sender<()>,
    },
    Interactive(&'a mut Requests),
}

async fn handshake(events: &mut mpsc::UnboundedReceiver<Event>, role: WorkerRole) -> Result<()> {
    let ready = timeout(STARTUP, events.recv())
        .await
        .context("worker readiness timed out")?;
    ensure!(
        matches!(ready, Some(Event::Ready(PROTOCOL_VERSION, other)) if other == role),
        "unexpected worker handshake: {ready:?}"
    );
    Ok(())
}

impl Session<'_> {
    async fn run(
        self,
        host: &IpcHost<Worker>,
        events: &mut mpsc::UnboundedReceiver<Event>,
        stop: &CancellationToken,
        pid: u32,
    ) -> Result<Outcome> {
        let (id, script, started) = match self {
            Self::Interactive(requests) => {
                handshake(events, WorkerRole::Interactive).await?;
                host.notify(Request::EventReceived)?;
                return requests.serve(pid, host, events).await;
            }
            Self::Execution { id, input, started } => (id, input, started),
        };
        handshake(events, WorkerRole::Execution).await?;
        host.notify(Request::EventReceived)?;
        if stop.is_cancelled() {
            return Ok(Outcome::Cancelled);
        }
        let reply = host
            .send(Request::Execute(id, script))
            .await?
            .map_err(|s| eyre!(s))?;
        ensure!(
            matches!(reply, Reply::Accepted(other) if other == id),
            "wrong worker acknowledgement"
        );
        let mut started = Some(started);
        loop {
            match events.recv().await {
                Some(Event::Started(other)) if other == id => {
                    let signal = started
                        .take()
                        .ok_or_else(|| eyre!("duplicate Started event"))?;
                    let _ = signal.send(());
                    host.notify(Request::EventReceived)?;
                }
                Some(Event::Finished(other, outcome)) if other == id => {
                    ensure!(
                        started.is_none() || !matches!(outcome, Outcome::Succeeded),
                        "worker finished without starting"
                    );
                    host.notify(Request::EventReceived)?;
                    return Ok(outcome);
                }
                event => bail!("unexpected worker event: {event:?}"),
            }
        }
    }
}
impl Process {
    pub(super) async fn supervise(
        self,
        session: Session<'_>,
        stop: CancellationToken,
    ) -> Result<Outcome> {
        let Self {
            mut child,
            host,
            mut events,
        } = self;
        let pid = child
            .id()
            .ok_or_else(|| eyre!("worker missing process ID"))?;
        let shutdown = match &session {
            Session::Execution { id, .. } => Request::Stop(*id),
            Session::Interactive(_) => Request::Shutdown,
        };
        #[cfg(unix)]
        let group = i32::try_from(pid).ok();
        #[cfg(windows)]
        let _job = match job::confine(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill().await;
                release_listener(&host).await;
                return Err(error);
            }
        };
        let result = select! {
            biased;
            () = stop.cancelled() => Ok(Outcome::Cancelled),
            result = session.run(&host, &mut events, &stop, pid) => result,
            status = child.wait() => Err(eyre!("worker exited without completion: {}",status?)),
            _ = host.wait_for_client_to_disconnect() => Err(eyre!("worker disconnected")),
        };
        let cancelled = matches!(result, Ok(Outcome::Cancelled));
        // Keep the receiver alive throughout cancellation. The worker must still
        // be able to acknowledge readiness and report completion during teardown.
        let status = timeout(GRACE, async {
            if stop.is_cancelled() || result.is_err() {
                let request = if cancelled {
                    shutdown
                } else {
                    Request::Shutdown
                };
                let signal = async {
                    if host.wait_for_client_to_connect().await.is_ok() {
                        let _ = host.send(request).await;
                    }
                };
                select! {
                    status = child.wait() => return status,
                    () = signal => (),
                }
            }
            child.wait().await
        })
        .await;

        #[cfg(unix)]
        if !matches!(&status, Ok(Ok(exit)) if exit.success())
            && let Some(pid) = group
        {
            // SAFETY: this worker leads its own group including its managed extensions.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
        let status = if let Ok(status) = status {
            status?
        } else {
            let _ = child.start_kill();
            child.wait().await?;
            release_listener(&host).await;
            if cancelled {
                return Ok(Outcome::ForcedStop);
            }
            bail!("worker failed to exit")
        };
        release_listener(&host).await;
        if !status.success() {
            bail!("worker failed: {status}")
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    #[cfg(unix)]
    use std::time::Duration;

    use tokio::sync::mpsc;
    #[cfg(unix)]
    use tokio::time::timeout;
    use tokio_util::task::TaskTracker;

    use super::{
        Event, ExecutionId, PROTOCOL_VERSION, RPC_TIMEOUT, Worker, WorkerProcess, WorkerRole,
        handshake,
    };

    #[tokio::test]
    async fn worker_reads_only_its_own_snapshot_chunks() {
        use file_format::{
            Script,
            database::Database,
            script::{FORMAT_VERSION, ScriptContent},
        };
        use serde_json::json;

        use super::{EventReply, IpcExtension, worker_host};
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("resources.actiona");
        let database = Database::create(&path).unwrap();
        let data = vec![42; 256 * 1024];
        let attachment = database
            .write_attachment(data.as_slice(), None::<&fn(u64)>)
            .unwrap();
        database
            .set_document(&json!({
                "format_version": FORMAT_VERSION,
                "metadata": {"program":"test","version":"1","monitors":[],
                    "environment":{"os_name":"test","os_arch":"test"}},
                "content": {
                    "actions": ScriptContent::default().actions,
                    "attachments": {(attachment.to_string()): {"name":"raw","kind":"Raw"}}
                }
            }))
            .unwrap();
        drop(database);
        let script = Script::load(&path, None).await.unwrap();
        let (_, resources) = script
            .execution_snapshot(script.actions().clone())
            .unwrap()
            .encode()
            .unwrap();
        let id = ExecutionId::default();
        let host = worker_host(
            Some((id, resources)),
            mpsc::unbounded_channel().0,
            TaskTracker::new(),
        )
        .await
        .unwrap();
        let worker = IpcExtension::<Worker>::new(host.key(), RPC_TIMEOUT)
            .await
            .unwrap();
        let read = async |id, index| {
            worker
                .send(Event::AttachmentChunk(id, attachment, index))
                .await
                .unwrap()
        };
        assert!(read(ExecutionId::default(), 0).await.is_err());
        assert!(
            matches!(read(id, 0).await.unwrap(), EventReply::AttachmentChunk(Some(bytes)) if bytes == data)
        );
        assert!(matches!(
            read(id, 1).await.unwrap(),
            EventReply::AttachmentChunk(None)
        ));
    }

    #[tokio::test]
    async fn incompatible_worker_never_receives_execute() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        tx.send(Event::Ready(PROTOCOL_VERSION + 1, WorkerRole::Execution))
            .unwrap();
        let error = handshake(&mut rx, WorkerRole::Execution).await.unwrap_err();
        tx.send(Event::Ready(PROTOCOL_VERSION, WorkerRole::Interactive))
            .unwrap();
        assert!(handshake(&mut rx, WorkerRole::Execution).await.is_err());
        assert!(error.to_string().contains("handshake"));
    }

    #[tokio::test]
    async fn missing_runner_fails_at_spawn() {
        let missing = Path::new("missing-runner/actiona-run");
        assert!(
            WorkerProcess::spawn(missing, Path::new("script.actiona"), &TaskTracker::new())
                .await
                .is_err()
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn exit_before_ready_is_a_worker_failure() {
        let (worker, started) = WorkerProcess::spawn(
            Path::new("/bin/false"),
            Path::new("script.actiona"),
            &TaskTracker::new(),
        )
        .await
        .unwrap();
        assert!(
            timeout(Duration::from_secs(5), worker.wait())
                .await
                .unwrap()
                .is_err()
        );
        assert!(started.await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unresponsive_worker_is_killed_and_reaped() {
        use std::{fs, io, os::unix::fs::PermissionsExt};

        use crate::Outcome;
        let dir = tempfile::tempdir().unwrap();
        let runner = dir.path().join("runner");
        fs::write(&runner, "#!/bin/sh\necho $$ > \"$0.pid\"\nexec sleep 60\n").unwrap();
        fs::set_permissions(&runner, fs::Permissions::from_mode(0o700)).unwrap();
        let (worker, started) =
            WorkerProcess::spawn(&runner, Path::new("unused"), &TaskTracker::new())
                .await
                .unwrap();
        worker.stop();
        let outcome = timeout(Duration::from_secs(10), worker.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(outcome, Outcome::ForcedStop));
        assert!(started.await.is_err());
        let pid = fs::read_to_string(runner.with_extension("pid"))
            .unwrap()
            .trim()
            .parse::<i32>()
            .unwrap();
        // SAFETY: signal zero checks existence without sending a signal.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
    }
}

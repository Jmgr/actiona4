use std::path::PathBuf;

use color_eyre::{
    Result,
    eyre::{ensure, eyre},
};
use file_format::script::ExecutionSnapshot;
use tokio::{runtime::Handle, select, sync::watch};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use uuid::Uuid;

use super::{
    ExecutionId, Input, InteractiveRequest, InteractiveState, InteractiveTask, Outcome,
    WorkerProcess, interactive::Interactive,
};

/// Allocate once per opened document, including untitled documents. Save As
/// preserves this identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DocumentId(Uuid);

impl Default for DocumentId {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}

#[derive(Clone, Debug)]
pub enum Phase {
    Starting,
    Running,
    Stopping,
    Finished(Outcome),
    WorkerFailed(String),
}

impl Phase {
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Finished(_) | Self::WorkerFailed(_))
    }
}

#[derive(Clone, Debug)]
pub struct Execution {
    pub document: DocumentId,
    pub id: ExecutionId,
    pub revision: u64,
    pub phase: Phase,
}

struct Active {
    stop: CancellationToken,
    state: watch::Receiver<Execution>,
}

#[derive(Default)]
pub struct ExecutionManager {
    active: Option<Active>,
    interactive: Option<Interactive>,
    tasks: TaskTracker,
}

impl ExecutionManager {
    /// Start one persistent worker. Its state is independent of the script slot.
    pub fn start_interactive(
        &mut self,
        runner: PathBuf,
    ) -> Result<watch::Receiver<InteractiveState>> {
        ensure!(
            self.interactive.is_none(),
            "interactive worker already started"
        );
        let interactive = Interactive::start(runner, &self.tasks)?;
        let state = interactive.subscribe();
        self.interactive = Some(interactive);
        Ok(state)
    }

    /// Reserve the tool slot immediately, rejecting requests while busy or recovering.
    /// Release any borrowed watch state before calling this method.
    pub fn submit(&self, request: InteractiveRequest) -> Result<InteractiveTask> {
        self.interactive
            .as_ref()
            .ok_or_else(|| eyre!("interactive worker not started"))?
            .submit(request)
    }

    /// Reserve the slot synchronously, including while encoding the snapshot.
    /// The caller must enter a Tokio runtime and keep it alive through shutdown.
    pub fn start(
        &mut self,
        runner: PathBuf,
        document: DocumentId,
        revision: u64,
        snapshot: ExecutionSnapshot,
    ) -> Result<watch::Receiver<Execution>> {
        ensure!(!self.is_active(), "an execution is already active");
        let runtime = Handle::try_current()?;
        let id = ExecutionId::default();
        let stop = CancellationToken::new();
        let (tx, state) = watch::channel(Execution {
            document,
            revision,
            id,
            phase: Phase::Starting,
        });
        self.active = Some(Active {
            stop: stop.clone(),
            state: state.clone(),
        });
        // A manager can be reused after a previous shutdown has drained its tasks.
        self.tasks.reopen();
        let tasks = self.tasks.clone();
        self.tasks.spawn_on(
            async move {
                let result = execute(runner, snapshot, id, &stop, &tx, &tasks).await;
                tx.send_modify(|current| {
                    current.phase = match result {
                        Ok(outcome) => Phase::Finished(outcome),
                        Err(error) => Phase::WorkerFailed(format!("{error:#}")),
                    };
                });
            },
            &runtime,
        );
        Ok(state)
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| !active.state.borrow().phase.is_terminal())
    }

    pub fn stop(&self) {
        if let Some(active) = &self.active {
            active.stop.cancel();
        }
    }

    /// Begin editor shutdown, including cancellation of any pending restart.
    pub fn stop_all(&self) {
        self.stop();
        if let Some(interactive) = &self.interactive {
            interactive.stop();
        }
    }

    pub async fn shutdown(&mut self) {
        self.stop_all();
        self.interactive.take();
        self.tasks.close();
        self.tasks.wait().await;
    }
}

impl Drop for ExecutionManager {
    fn drop(&mut self) {
        self.stop_all();
    }
}

async fn execute(
    runner: PathBuf,
    snapshot: ExecutionSnapshot,
    id: ExecutionId,
    stop: &CancellationToken,
    tx: &watch::Sender<Execution>,
    tasks: &TaskTracker,
) -> Result<Outcome> {
    let (bytes, resources) = tasks.spawn_blocking(move || snapshot.encode()).await??;
    if stop.is_cancelled() {
        return Ok(Outcome::Cancelled);
    }
    let (worker, mut started) = WorkerProcess::spawn_with(
        &runner,
        id,
        Input::Snapshot(bytes),
        Some(resources),
        stop.child_token(),
        tasks,
    )
    .await?;
    let wait = worker.wait();
    tokio::pin!(wait);
    let mut starting = true;
    loop {
        select! {
            biased;
            () = stop.cancelled() => {
                tx.send_modify(|state| state.phase = Phase::Stopping);
                return wait.await;
            }
            result = &mut started, if starting => {
                starting = false;
                if result.is_ok() {
                    tx.send_modify(|state| state.phase = Phase::Running);
                }
            }
            outcome = &mut wait => return outcome,
        }
    }
}

#[cfg(test)]
mod tests {
    use file_format::Script;

    use super::{DocumentId, ExecutionManager, Outcome, Phase};

    #[cfg(unix)]
    #[tokio::test]
    async fn shutdown_waits_for_a_dropped_worker_handle() {
        use std::{path::Path, time::Duration};

        use tokio::time::timeout;

        use super::WorkerProcess;

        let mut manager = ExecutionManager::default();
        let (worker, _) =
            WorkerProcess::spawn(Path::new("/bin/false"), Path::new("unused"), &manager.tasks)
                .await
                .unwrap();
        // Dropping the handle detaches the supervisor while it reaps the child.
        drop(worker);
        assert!(!manager.tasks.is_empty());
        timeout(Duration::from_secs(5), manager.shutdown())
            .await
            .unwrap();
        assert!(manager.tasks.is_empty());
    }

    #[tokio::test]
    async fn shutdown_before_spawn_and_failed_start_both_release_the_slot() {
        let mut manager = ExecutionManager::default();
        let script = Script::new();
        let snapshot = || script.execution_snapshot(script.actions().clone()).unwrap();
        let missing = "missing-runner/actiona-run";
        let cancelled = manager
            .start(missing.into(), DocumentId::default(), 0, snapshot())
            .unwrap();
        manager.shutdown().await;
        assert!(matches!(
            cancelled.borrow().phase,
            Phase::Finished(Outcome::Cancelled)
        ));
        assert!(!manager.is_active());

        let mut failed = manager
            .start(missing.into(), DocumentId::default(), 0, snapshot())
            .unwrap();
        let terminal = failed
            .wait_for(|state| state.phase.is_terminal())
            .await
            .unwrap();
        assert!(matches!(terminal.phase, Phase::WorkerFailed(_)));
        assert_ne!(terminal.document, cancelled.borrow().document);
        assert!(!manager.is_active());
    }
}

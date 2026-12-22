use std::{path::PathBuf, time::Duration};

use color_eyre::{
    Result,
    eyre::{Context, ContextCompat, bail, ensure, eyre},
};
use extension::IpcHost;
use tokio::{
    runtime::Handle,
    select,
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep, timeout},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use super::{
    Event, InteractiveRequest, InteractiveRequestId, InteractiveResult, Outcome, RPC_TIMEOUT,
    Reply, Request, Worker, WorkerRole,
    process::{GRACE, Process, Session},
};

const FIRST_RETRY: Duration = Duration::from_millis(500);
const MAX_RETRY: Duration = Duration::from_secs(30);
const STABLE: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InteractiveState {
    Starting,
    Ready { pid: u32, picker: bool },
    Busy { pid: u32, id: InteractiveRequestId },
    Restarting(String),
    Stopped,
}

/// Dropping a pending request cancels only that request.
pub struct InteractiveTask {
    pub id: InteractiveRequestId,
    stop: CancellationToken,
    result: oneshot::Receiver<InteractiveResult>,
}

impl InteractiveTask {
    /// Retain the ability to cancel after moving the task into `wait`.
    #[must_use]
    pub fn cancellation_token(&self) -> CancellationToken {
        self.stop.clone()
    }

    pub fn cancel(&self) {
        self.stop.cancel();
    }

    pub async fn wait(mut self) -> Result<InteractiveResult> {
        (&mut self.result)
            .await
            .context("interactive worker stopped before completing the request")
    }
}

impl Drop for InteractiveTask {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct Job {
    id: InteractiveRequestId,
    request: InteractiveRequest,
    stop: CancellationToken,
    result: oneshot::Sender<InteractiveResult>,
}

pub struct Interactive {
    stop: CancellationToken,
    state: watch::Sender<InteractiveState>,
    jobs: mpsc::Sender<Job>,
}

impl Interactive {
    pub fn start(runner: PathBuf, tasks: &TaskTracker) -> Result<Self> {
        let runtime = Handle::try_current()?;
        let (jobs, rx) = mpsc::channel(1);
        let (state, _) = watch::channel(InteractiveState::Starting);
        let stop = CancellationToken::new();
        let requests = Requests {
            jobs: rx,
            state: state.clone(),
            ready_since: None,
        };
        tasks.reopen();
        tasks.spawn_on(requests.run(runner, tasks.clone(), stop.clone()), &runtime);
        Ok(Self { stop, state, jobs })
    }

    pub fn subscribe(&self) -> watch::Receiver<InteractiveState> {
        self.state.subscribe()
    }

    pub fn submit(&self, request: InteractiveRequest) -> Result<InteractiveTask> {
        let id = InteractiveRequestId::default();
        let stop = self.stop.child_token();
        let (result, rx) = oneshot::channel();
        let job = Job {
            id,
            request,
            stop: stop.clone(),
            result,
        };
        // Reserve the slot and enqueue under the same lock as the transition to
        // Restarting. No request can slip into the queue after it is drained.
        let accepted = self.state.send_if_modified(|state| {
            let InteractiveState::Ready { pid, picker } = *state else {
                return false;
            };
            if (request == InteractiveRequest::PickPosition && !picker)
                || self.stop.is_cancelled()
                || self.jobs.try_send(job).is_err()
            {
                return false;
            }
            *state = InteractiveState::Busy { pid, id };
            true
        });
        ensure!(accepted, "interactive worker is not ready");
        Ok(InteractiveTask {
            id,
            stop,
            result: rx,
        })
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }
}

pub struct Requests {
    jobs: mpsc::Receiver<Job>,
    state: watch::Sender<InteractiveState>,
    ready_since: Option<Instant>,
}

impl Requests {
    async fn run(mut self, runner: PathBuf, tasks: TaskTracker, stop: CancellationToken) {
        let mut delay = FIRST_RETRY;
        while !stop.is_cancelled() {
            let result = match Process::spawn(&runner, WorkerRole::Interactive, None, &tasks).await
            {
                Ok(process) => {
                    process
                        .supervise(Session::Interactive(&mut self), stop.clone())
                        .await
                }
                Err(error) => Err(error),
            };
            if stop.is_cancelled() {
                break;
            }
            let message = result.err().map_or_else(
                || "interactive worker exited".to_owned(),
                |err| format!("{err:#}"),
            );
            self.state
                .send_replace(InteractiveState::Restarting(message));
            // A disconnect may win the race with receiving an accepted job.
            // Dropping its reply fails the request instead of replaying it.
            drop(self.jobs.try_recv());
            if self
                .ready_since
                .take()
                .is_some_and(|time| time.elapsed() >= STABLE)
            {
                delay = FIRST_RETRY;
            }
            select! {
                () = stop.cancelled() => break,
                () = sleep(delay) => (),
            }
            delay = (delay * 2).min(MAX_RETRY);
        }
        self.state.send_replace(InteractiveState::Stopped);
    }

    pub async fn serve(
        &mut self,
        pid: u32,
        host: &IpcHost<Worker>,
        events: &mut mpsc::UnboundedReceiver<Event>,
    ) -> Result<Outcome> {
        self.ready_since = Some(Instant::now());
        let mut picker = false;
        self.state
            .send_replace(InteractiveState::Ready { pid, picker });
        loop {
            let job = select! {
                event = events.recv() => match event {
                    Some(Event::PickerAvailable(available)) => {
                        picker = available;
                        // A request may have reserved the slot before this event arrived.
                        self.state.send_modify(|state| {
                            if let InteractiveState::Ready { picker, .. } = state {
                                *picker = available;
                            }
                        });
                        continue;
                    }
                    other => bail!("unexpected idle worker event: {other:?}"),
                },
                job = self.jobs.recv() => job.context("interactive requests closed")?,
            };
            let result = dispatch(&job, host, events, &mut picker).await?;
            self.state
                .send_replace(InteractiveState::Ready { pid, picker });
            let _ = job.result.send(result);
        }
    }
}

async fn dispatch(
    job: &Job,
    host: &IpcHost<Worker>,
    events: &mut mpsc::UnboundedReceiver<Event>,
    picker: &mut bool,
) -> Result<InteractiveResult> {
    if job.stop.is_cancelled() {
        return Ok(InteractiveResult::Cancelled);
    }
    let completed = async {
        loop {
            match events.recv().await {
                Some(Event::PickerAvailable(available)) => *picker = available,
                Some(Event::InteractiveFinished(id, result)) if id == job.id => return Ok(result),
                other => bail!("unexpected tool result: {other:?}"),
            }
        }
    };
    tokio::pin!(completed);
    // Completion and acceptance travel independently. A matching result
    // already proves acceptance, even if the RPC reply is delayed or lost.
    select! {
        biased;
        reply = host.send(Request::Interactive(job.id, job.request)) => {
            let reply = reply?.map_err(|s| eyre!(s))?;
            ensure!(
                matches!(reply, Reply::InteractiveAccepted(id) if id == job.id),
                "wrong interactive acknowledgement"
            );
        }
        result = &mut completed => return result,
    }
    select! {
        result = &mut completed => result,
        () = job.stop.cancelled() => {
            timeout(GRACE, async {
                let reply = host.send(Request::Cancel(job.id)).await?.map_err(|s| eyre!(s))?;
                ensure!(matches!(reply, Reply::Stopping | Reply::AlreadyFinished), "unexpected cancellation reply");
                completed.await
            }).await.context("tool did not stop in time")?
        }
        // Even a hung extension must not strand the editor off screen.
        () = sleep(match job.request {
            InteractiveRequest::CursorPosition => RPC_TIMEOUT,
            InteractiveRequest::PickPosition => Duration::from_secs(65),
        }) => bail!("interactive request timed out"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use extension::{IpcExtension, IpcHost};
    use tokio::{
        sync::{mpsc, oneshot, watch},
        time::timeout,
    };
    use tokio_util::sync::CancellationToken;

    use super::{
        Event, InteractiveRequest, InteractiveRequestId, InteractiveResult, Job, RPC_TIMEOUT,
        Reply, Request, Worker, dispatch,
    };
    use crate::{ExecutionManager, InteractiveState};

    #[tokio::test]
    async fn matching_completion_does_not_wait_for_a_missing_acknowledgement() {
        let host = IpcHost::<Worker>::new(RPC_TIMEOUT).await.unwrap();
        let (tx, mut events) = mpsc::unbounded_channel();
        let _client =
            IpcExtension::<Worker>::with_handler(host.key(), RPC_TIMEOUT, move |request| {
                let Request::Interactive(id, _) = request else {
                    panic!("unexpected request");
                };
                tx.send(Event::InteractiveFinished(id, InteractiveResult::Cancelled))
                    .unwrap();
                async { None }
            })
            .await
            .unwrap();
        let job = Job {
            id: InteractiveRequestId::default(),
            request: InteractiveRequest::PickPosition,
            stop: CancellationToken::new(),
            result: oneshot::channel().0,
        };
        let mut picker = true;
        let result = timeout(
            Duration::from_secs(1),
            dispatch(&job, &host, &mut events, &mut picker),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result, InteractiveResult::Cancelled);
    }

    #[tokio::test]
    async fn cancellation_after_acceptance_waits_for_completion() {
        let host = IpcHost::<Worker>::new(RPC_TIMEOUT).await.unwrap();
        let id = InteractiveRequestId::default();
        let stop = CancellationToken::new();
        let cancel = stop.clone();
        let (tx, mut events) = mpsc::unbounded_channel();
        let _client =
            IpcExtension::<Worker>::with_handler(host.key(), RPC_TIMEOUT, move |request| {
                let reply = match request {
                    Request::Interactive(other, _) if other == id => {
                        cancel.cancel();
                        Reply::InteractiveAccepted(id)
                    }
                    Request::Cancel(other) if other == id => {
                        tx.send(Event::PickerAvailable(false)).unwrap();
                        tx.send(Event::InteractiveFinished(id, InteractiveResult::Cancelled))
                            .unwrap();
                        Reply::Stopping
                    }
                    _ => panic!("unexpected request"),
                };
                async move { Some(Ok(reply)) }
            })
            .await
            .unwrap();
        let job = Job {
            id,
            request: InteractiveRequest::CursorPosition,
            stop,
            result: oneshot::channel().0,
        };
        let mut picker = true;
        assert_eq!(
            dispatch(&job, &host, &mut events, &mut picker)
                .await
                .unwrap(),
            InteractiveResult::Cancelled
        );
        assert!(!picker);
    }

    #[test]
    fn picker_needs_an_available_extension_and_an_idle_worker() {
        let (jobs, _rx) = mpsc::channel(1);
        let (state, _) = watch::channel(InteractiveState::Ready {
            pid: 1,
            picker: false,
        });
        let interactive = super::Interactive {
            state,
            jobs,
            stop: CancellationToken::new(),
        };
        assert!(
            interactive
                .submit(InteractiveRequest::PickPosition)
                .is_err()
        );
        interactive.state.send_replace(InteractiveState::Ready {
            pid: 1,
            picker: true,
        });
        let _task = interactive
            .submit(InteractiveRequest::PickPosition)
            .unwrap();
        assert!(
            interactive
                .submit(InteractiveRequest::PickPosition)
                .is_err()
        );
    }

    #[tokio::test]
    async fn shutdown_interrupts_recovery_and_rejects_pending_work() {
        let mut manager = ExecutionManager::default();
        let missing = "missing-runner/actiona-run";
        let mut state = manager.start_interactive(missing.into()).unwrap();
        assert!(manager.start_interactive(missing.into()).is_err());
        assert!(manager.submit(InteractiveRequest::CursorPosition).is_err());
        timeout(
            Duration::from_secs(5),
            state.wait_for(|s| matches!(s, InteractiveState::Restarting(_))),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(manager.submit(InteractiveRequest::CursorPosition).is_err());
        timeout(Duration::from_millis(400), manager.shutdown())
            .await
            .unwrap();
        assert_eq!(*state.borrow(), InteractiveState::Stopped);
        assert!(!manager.is_active());
        let state = manager.start_interactive(missing.into()).unwrap();
        manager.shutdown().await;
        assert_eq!(*state.borrow(), InteractiveState::Stopped);
    }
}

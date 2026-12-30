use std::{future::pending, sync::Arc};

use actiona_core::{
    runtime::{ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup},
    scripting::Engine,
};
use color_eyre::{Result, eyre::eyre};
use execution::{
    Event, ExecutionId, Input, InteractiveRequest, InteractiveRequestId, InteractiveResult,
    IpcExtension, Outcome, PROTOCOL_VERSION, RPC_TIMEOUT, Reply, Request, Worker, WorkerRole,
};
use file_format::script::ScriptContent;
use parking_lot::Mutex;
use tokio::{
    select,
    sync::{Notify, mpsc},
    time::timeout,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{ScriptCancelled, actiona_script};

enum Work {
    Execute(ExecutionId, Input),
    Interactive(InteractiveRequestId, InteractiveRequest, CancellationToken),
}

enum State {
    Starting,
    Ready,
    Executing(ExecutionId),
    Busy(InteractiveRequestId, CancellationToken),
}

impl State {
    fn handle(
        &mut self,
        role: WorkerRole,
        request: Request,
        stop: &CancellationToken,
        tx: &mpsc::Sender<Work>,
    ) -> Result<Reply, String> {
        match (role, request) {
            (_, Request::Shutdown) => {
                stop.cancel();
                Ok(Reply::Stopping)
            }
            (WorkerRole::Execution, Request::Stop(id)) => {
                if matches!(self, Self::Executing(current) if *current != id) {
                    return Err("wrong execution ID".into());
                }
                stop.cancel();
                Ok(Reply::Stopping)
            }
            (WorkerRole::Interactive, Request::Cancel(id)) => match self {
                Self::Busy(current, token) if *current == id => {
                    token.cancel();
                    Ok(Reply::Stopping)
                }
                // Completion can cross an in-flight cancellation.
                Self::Ready => Ok(Reply::AlreadyFinished),
                _ => Err("wrong interactive request ID".into()),
            },
            _ if !matches!(self, Self::Ready) || stop.is_cancelled() => {
                Err("worker is not ready".into())
            }
            (WorkerRole::Execution, Request::Execute(id, input)) => {
                tx.try_send(Work::Execute(id, input))
                    .map_err(|_| "worker unavailable")?;
                *self = Self::Executing(id);
                Ok(Reply::Accepted(id))
            }
            (WorkerRole::Interactive, Request::Interactive(id, request)) => {
                let token = stop.child_token();
                tx.try_send(Work::Interactive(id, request, token.clone()))
                    .map_err(|_| "worker unavailable")?;
                *self = Self::Busy(id, token);
                Ok(Reply::InteractiveAccepted(id))
            }
            _ => Err("request incompatible with worker role".into()),
        }
    }

    const fn id(&self) -> Option<ExecutionId> {
        if let Self::Executing(id) = self {
            Some(*id)
        } else {
            None
        }
    }
}

// A fast RPC reply can reach ipc-rpc before it registers the pending call.
// Use two one-way messages instead. Only one lifecycle event is in flight,
// and Notify retains the confirmation even if it arrives before we wait.
struct Lifecycle {
    channel: IpcExtension<Worker>,
    received: Arc<Notify>,
    stop: CancellationToken,
}

impl Lifecycle {
    async fn report(&self, event: Event) -> Result<()> {
        self.channel.notify(event)?;
        select! {
            result = timeout(RPC_TIMEOUT, self.received.notified()) => result?,
            () = self.stop.cancelled() => return Err(ScriptCancelled.into()),
            _ = self.channel.wait_for_host_to_disconnect() => return Err(ScriptCancelled.into()),
        }
        Ok(())
    }
}

async fn execute(
    id: ExecutionId,
    input: Input,
    runtime: Arc<Runtime>,
    engine: Engine,
    lifecycle: &Lifecycle,
) -> Result<()> {
    let token = runtime.cancellation_token();
    let script = match input {
        Input::File(path) => actiona_script::load(&path).await?,
        Input::Snapshot(bytes) => {
            runtime
                .task_tracker()
                .spawn_blocking(move || ScriptContent::decode_snapshot(&bytes))
                .await??
        }
    };
    if token.is_cancelled() {
        return Err(ScriptCancelled.into());
    }
    lifecycle.report(Event::Started(id)).await?;
    actiona_script::execute(&script, runtime, engine).await
}

async fn pick_position(runtime: &Runtime, stop: &CancellationToken) -> Result<InteractiveResult> {
    let selection = runtime.extensions().selection().await?;
    let mut connected = selection.connected();
    if !*connected.borrow() {
        return Ok(InteractiveResult::Failed(
            "Selection extension unavailable".into(),
        ));
    }
    let id = Uuid::new_v4();
    let pick = selection.pick_position(id);
    tokio::pin!(pick);
    let point = select! {
        result = &mut pick => result?,
        _ = connected.changed() => return Ok(InteractiveResult::Failed("Selection extension disconnected".into())),
        () = stop.cancelled() => {
            selection.cancel_pick(id).await?;
            // Wait until the overlay and input grabs have actually been released.
            pick.await?;
            return Ok(InteractiveResult::Cancelled);
        }
    };
    Ok(point.map_or(
        InteractiveResult::Cancelled,
        InteractiveResult::CursorPosition,
    ))
}

async fn interactive(
    runtime: &Runtime,
    request: InteractiveRequest,
    stop: &CancellationToken,
) -> Result<InteractiveResult> {
    runtime.set_request_hotkey(Some(stop.clone())).await?;
    let result = if stop.is_cancelled() {
        Ok(InteractiveResult::Cancelled)
    } else {
        match request {
            InteractiveRequest::PickPosition => pick_position(runtime, stop).await,
            InteractiveRequest::CursorPosition => Ok(runtime
                .mouse()
                .and_then(|mouse| mouse.position())
                .map_or_else(
                    |error| InteractiveResult::Failed(format!("{error:#}")),
                    InteractiveResult::CursorPosition,
                )),
        }
    };
    // A failed release must retire this worker before another tool can start.
    runtime.set_request_hotkey(None).await?;
    let result = result?;
    Ok(if stop.is_cancelled() {
        InteractiveResult::Cancelled
    } else {
        result
    })
}

pub async fn run(
    key: &str,
    role: WorkerRole,
    platform: RuntimePlatformSetup,
    mut options: RuntimeOptions,
) -> Result<()> {
    if role == WorkerRole::Interactive {
        options.discover_extensions = ExtensionDiscovery::Selection;
        options.defer_stop_hotkey = true;
    }
    let (tx, mut rx) = mpsc::channel(1);
    let stop = CancellationToken::new();
    let control = stop.clone();
    let shutdown = stop.clone();
    let active = Arc::new(Mutex::new(State::Starting));
    let current = active.clone();
    let state = active.clone();
    let received = Arc::new(Notify::new());
    let receipt = received.clone();
    let channel = IpcExtension::<Worker>::with_handler(key.parse()?, RPC_TIMEOUT, move |request| {
        let response = if matches!(request, Request::EventReceived) {
            receipt.notify_one();
            None
        } else {
            Some(current.lock().handle(role, request, &control, &tx))
        };
        async move { response }
    })
    .await?;
    let lifecycle = Arc::new(Lifecycle {
        channel,
        received,
        stop: stop.clone(),
    });
    let reporting = lifecycle.clone();
    let connection = lifecycle.clone();
    let disconnected = CancellationToken::new();
    let lost = disconnected.clone();
    let result = Runtime::run(
        platform,
        move |runtime, engine| async move {
            let token = runtime.cancellation_token();
            let cancel = token.clone();
            runtime.task_tracker().spawn(async move {
                select! {
                    _ = connection.channel.wait_for_host_to_disconnect() => lost.cancel(),
                    () = stop.cancelled() => (),
                    () = cancel.cancelled() => return,
                }
                cancel.cancel();
            });
            *state.lock() = State::Ready;
            reporting.report(Event::Ready(PROTOCOL_VERSION, role)).await?;
            // The extension can start late or restart independently of the worker.
            let tools = runtime.extensions().clone();
            let events = &reporting.channel;
            let availability = async move {
                if role == WorkerRole::Interactive && let Some(host) = tools.maybe_selection().await? {
                    let mut connected = host.connected();
                    loop {
                        let ready = *connected.borrow_and_update();
                        events.notify(Event::PickerAvailable(ready))?;
                        connected.changed().await?;
                    }
                }
                pending::<Result<()>>().await
            };
            tokio::pin!(availability);
            loop {
                let work = select! {
                    biased;
                    () = token.cancelled() => return Err(ScriptCancelled.into()),
                    result = &mut availability => return result,
                    request = rx.recv() => request.ok_or_else(|| eyre!("worker command channel closed"))?,
                };
                match work {
                    Work::Execute(id, input) => return execute(id, input, runtime, engine, &reporting).await,
                    Work::Interactive(id, request, stop) => {
                        // Full shutdown tears down the platform event loop and all
                        // extensions. Don't race it updating the request hotkey.
                        let outcome = select! {
                            biased;
                            () = shutdown.cancelled() => return Err(ScriptCancelled.into()),
                            () = token.cancelled() => return Err(ScriptCancelled.into()),
                            result = interactive(&runtime, request, &stop) => result?,
                        };
                        *state.lock() = State::Ready;
                        reporting.channel.notify(Event::InteractiveFinished(id, outcome))?;
                    }
                }
            }
        },
        options,
    ).await;
    if disconnected.is_cancelled() {
        return Ok(());
    }
    let id = active.lock().id();
    let Some(id) = id else {
        // Shutdown before Execute has no execution ID to report.
        if result
            .as_ref()
            .is_err_and(|error| error.is::<ScriptCancelled>())
        {
            return Ok(());
        }
        return result.map(|_| ());
    };
    let outcome = match result {
        Ok(errors) => errors.first().map_or(Outcome::Succeeded, |(message, _)| {
            Outcome::ScriptFailed(message.clone())
        }),
        Err(error) if error.is::<ScriptCancelled>() => Outcome::Cancelled,
        Err(error) => Outcome::ScriptFailed(format!("{error:#}")),
    };
    // The supervisor stops consuming events when it requests cancellation.
    match lifecycle.report(Event::Finished(id, outcome)).await {
        Err(error) if error.is::<ScriptCancelled>() => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use execution::{
        ExecutionId, Input, InteractiveRequest, InteractiveRequestId, Reply, Request, WorkerRole,
    };
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    use super::{State, Work};

    #[test]
    fn interactive_cancellation_is_scoped_to_the_current_request() {
        let (tx, mut rx) = mpsc::channel(1);
        let lifetime = CancellationToken::new();
        let role = WorkerRole::Interactive;
        let mut state = State::Ready;
        let first = InteractiveRequestId::default();
        let second = InteractiveRequestId::default();
        let request = |id| Request::Interactive(id, InteractiveRequest::CursorPosition);
        assert!(
            state
                .handle(
                    role,
                    Request::Execute(ExecutionId::default(), Input::Snapshot(vec![])),
                    &lifetime,
                    &tx
                )
                .is_err()
        );
        assert!(
            state
                .handle(role, Request::Stop(ExecutionId::default()), &lifetime, &tx)
                .is_err()
        );
        assert!(
            state
                .handle(WorkerRole::Execution, request(first), &lifetime, &tx)
                .is_err()
        );
        for (id, stale) in [(first, second), (second, first)] {
            assert!(
                matches!(state.handle(role, request(id), &lifetime, &tx), Ok(Reply::InteractiveAccepted(other)) if other == id)
            );
            let Work::Interactive(_, _, token) = rx.try_recv().unwrap() else {
                panic!("expected tool request")
            };
            assert!(state.handle(role, request(stale), &lifetime, &tx).is_err());
            assert!(
                state
                    .handle(role, Request::Cancel(stale), &lifetime, &tx)
                    .is_err()
            );
            assert!(!token.is_cancelled());
            assert!(matches!(
                state.handle(role, Request::Cancel(id), &lifetime, &tx),
                Ok(Reply::Stopping)
            ));
            assert!(token.is_cancelled());
            assert!(!lifetime.is_cancelled());
            state = State::Ready;
        }
        state
            .handle(role, Request::Shutdown, &lifetime, &tx)
            .unwrap();
        assert!(lifetime.is_cancelled());
        assert!(state.handle(role, request(first), &lifetime, &tx).is_err());
    }
}

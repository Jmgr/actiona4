//! Editor worker protocol and process supervision.
use std::{path::PathBuf, time::Duration};

pub use extension::IpcExtension;
use extension::protocol::Protocol;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

mod interactive;
pub use interactive::{InteractiveState, InteractiveTask};
mod manager;
pub use manager::{DocumentId, Execution, ExecutionManager, Phase};
mod process;
pub use process::WorkerProcess;

pub const PROTOCOL_VERSION: u32 = 1;
pub const RPC_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionId(Uuid);

impl Default for ExecutionId {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum WorkerRole {
    Execution,
    Interactive,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct InteractiveRequestId(Uuid);

impl Default for InteractiveRequestId {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InteractiveRequest {
    CursorPosition,
    PickPosition,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InteractiveResult {
    CursorPosition(types::Point),
    Cancelled,
    Failed(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Input {
    File(PathBuf),
    Snapshot(Vec<u8>),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Request {
    /// One-way confirmation of the worker's single outstanding lifecycle event.
    EventReceived,
    Execute(ExecutionId, Input),
    Stop(ExecutionId),
    Interactive(InteractiveRequestId, InteractiveRequest),
    Cancel(InteractiveRequestId),
    Shutdown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Reply {
    Accepted(ExecutionId),
    InteractiveAccepted(InteractiveRequestId),
    Stopping,
    AlreadyFinished,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Event {
    Ready(u32, WorkerRole),
    PickerAvailable(bool),
    /// One-way notification following InteractiveAccepted.
    InteractiveFinished(InteractiveRequestId, InteractiveResult),
    Started(ExecutionId),
    Finished(ExecutionId, Outcome),
    AttachmentChunk(ExecutionId, Uuid, u64),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum EventReply {
    AttachmentChunk(Option<Vec<u8>>),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Outcome {
    Succeeded,
    Cancelled,
    ForcedStop,
    ScriptFailed(String),
}

#[derive(Clone, Debug)]
pub struct Worker;

impl Protocol for Worker {
    type HostRequest = Request;
    type ExtensionResponse = Reply;
    type ExtensionRequest = Event;
    type HostResponse = EventReply;
}

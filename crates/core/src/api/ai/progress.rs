use std::sync::Arc;

use ai::TextProgress;
use parking_lot::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::js::JsAiProgress;

/// Queue one notification while the JS reader is busy. Any further deltas
/// are appended to that notification until the iterator consumes it.
#[derive(Clone, Default)]
pub(super) struct PendingProgress(Arc<Mutex<Option<TextProgress>>>);

pub(super) fn channel() -> (
    impl FnMut(TextProgress) + Send,
    UnboundedReceiver<PendingProgress>,
) {
    let (tx, rx) = unbounded_channel();
    let pending = PendingProgress::default();
    let send = move |progress: TextProgress| {
        if tx.is_closed() {
            return;
        }
        let mut slot = pending.0.lock();
        if let Some(update) = slot.as_mut() {
            update.delta.push_str(&progress.delta);
            update.elapsed = progress.elapsed;
            update.output_tokens = progress.output_tokens.or(update.output_tokens);
        } else {
            *slot = Some(progress);
            let _ = tx.send(pending.clone());
        }
    };
    (send, rx)
}

impl From<PendingProgress> for JsAiProgress {
    fn from(pending: PendingProgress) -> Self {
        let update = pending
            .0
            .lock()
            .take()
            .expect("queued AI progress has a value");
        Self {
            delta: update.delta,
            elapsed_ms: update.elapsed.as_secs_f64() * 1000.0,
            output_tokens: update.output_tokens,
        }
    }
}

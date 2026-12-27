use std::{mem, sync::Arc, time::Instant};

use futures_util::StreamExt as _;
use rig_core::{
    ErrorKind, ErrorReport,
    completion::CompletionResponse,
    streaming::{CompletionStream, Item, Relayed, StreamEvent},
};

use crate::{Error, Result, TextProgress, TextProgressHandler};

pub(super) struct Preview {
    handler: TextProgressHandler,
    started: Instant,
    output_tokens: Option<u64>,
    pending: String,
}

impl Preview {
    pub(super) fn new(handler: TextProgressHandler, started: Instant) -> Self {
        Self {
            handler,
            started,
            output_tokens: None,
            pending: String::new(),
        }
    }

    pub(super) async fn read(
        &mut self,
        stream: CompletionStream,
        key: &str,
    ) -> Result<CompletionResponse> {
        let mut events = stream.into_relay();
        while let Some(event) = events.next().await {
            match event.map_err(|error| stream_error(&error))? {
                Relayed::Item(Item::Event(StreamEvent::Text { text, .. })) => {
                    self.push(text, key)?;
                }
                Relayed::Usage(usage) => {
                    self.output_tokens = usage.output_tokens.or(self.output_tokens);
                }
                Relayed::Done(response) => return Ok(Arc::unwrap_or_clone(response)),
                _ => {}
            }
        }
        // Rig ends a truncated relay without a Done event.
        Err(Error::InvalidResponse)
    }

    fn push(&mut self, mut text: String, key: &str) -> Result<()> {
        if key.is_empty() {
            self.emit(text);
            return Ok(());
        }
        if !self.pending.is_empty() {
            self.pending.push_str(&text);
            text = mem::take(&mut self.pending);
        }
        if text.contains(key) {
            return Err(Error::InvalidResponse);
        }
        // A reflected credential can cross any number of text events. Hold
        // only the longest suffix that might still turn into the key.
        let held =
            key.char_indices().rev().map(|(i, _)| i).find(|&len| {
                len > 0 && key.get(..len).is_some_and(|prefix| text.ends_with(prefix))
            });
        if let Some(len) = held {
            self.pending = text.split_off(text.len() - len);
        }
        self.emit(text);
        Ok(())
    }

    fn emit(&mut self, delta: String) {
        if !delta.is_empty() {
            (self.handler)(TextProgress {
                delta,
                elapsed: self.started.elapsed(),
                output_tokens: self.output_tokens,
            });
        }
    }

    // Only release a possible key prefix once the final answer passes validation.
    pub(super) fn finish(mut self) {
        let tail = mem::take(&mut self.pending);
        self.emit(tail);
    }
}

// A relay reports its error as data. Never forward its message, body or headers.
fn stream_error(error: &ErrorReport) -> Error {
    if let Some(status) = error.provider_response_status()
        && !status.is_success()
    {
        return super::status_error(status);
    }
    if error.refusal {
        return Error::Refused;
    }
    match error.kind {
        ErrorKind::Timeout => Error::Timeout,
        ErrorKind::Cancelled => Error::Cancelled,
        ErrorKind::Http => Error::Transport,
        _ => Error::InvalidResponse,
    }
}

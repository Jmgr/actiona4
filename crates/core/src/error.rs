use std::{num::TryFromIntError, time::SystemTimeError};

use color_eyre::Report;
use rquickjs::{Ctx, Exception};
use strum::EnumIs;
use thiserror::Error;

use crate::IntoJSError;

#[derive(Debug, EnumIs, Error)]
pub enum CommonError {
    #[error("Unsupported on this platform: {0}")]
    UnsupportedPlatform(String),

    #[error("Unsupported: {0}")]
    Unsupported(String),

    #[error("Unknown error: {0}")]
    Unknown(String),

    #[error("Unexpected error")]
    Unexpected,

    #[error("Cancelled")]
    Cancelled,

    #[error("ArrayBuffer is detached")]
    DetachedArrayBuffer,
}

/// Keep cancellation distinct from failures until the script boundary. API
/// methods should propagate errors without logging them as they return.
#[must_use]
pub fn is_cancelled(error: &Report) -> bool {
    matches!(
        error.downcast_ref::<CommonError>(),
        Some(CommonError::Cancelled)
    )
}

// A non-enumerable marker preserves the usual JS Error name and message
// without treating a user-thrown Error("Cancelled") as a stop request.
pub(crate) const CANCELLED_MARKER: &str = "__actionaCancelled";

impl IntoJSError for CommonError {
    fn into_js(self, ctx: &Ctx<'_>) -> rquickjs::Error {
        if !self.is_cancelled() {
            return Exception::throw_message(ctx, &self.to_string());
        }
        let exception = match Exception::from_message(ctx.clone(), &self.to_string()) {
            Ok(exception) => exception,
            Err(error) => return error,
        };
        if let Err(error) = exception.as_object().prop(CANCELLED_MARKER, true) {
            return error;
        }
        exception.throw()
    }
}

impl IntoJSError for TryFromIntError {}

impl IntoJSError for SystemTimeError {}

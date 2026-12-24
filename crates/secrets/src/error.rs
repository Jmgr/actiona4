use std::result::Result as StdResult;

/// Errors deliberately omit backend messages, which may contain sensitive data.
#[derive(Clone, Copy, Debug, Eq, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("the system secret store is unavailable")]
    Unavailable,
    #[error("the secret store is locked or requires user interaction")]
    Locked,
    #[error("the authentication prompt was cancelled")]
    Cancelled,
    #[error("the stored secret is not valid UTF-8")]
    InvalidData,
    #[error("multiple secrets match the same identifier")]
    Ambiguous,
    #[error("secret storage is unsupported on this platform")]
    UnsupportedPlatform,
    #[error("the system secret store operation failed")]
    Backend,
}

pub type Result<T> = StdResult<T, Error>;

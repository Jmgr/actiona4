//! Per-user secret storage shared by Actiona applications.
//!
//! Persist a [`SecretId`] in local connection settings. Keep both that ID and
//! the credential out of portable scripts. Labels are visible in keyring tools
//! and must never contain the credential itself.
//!
//! Linux requires a Secret Service on the session bus. Other platforms return
//! [`Error::UnsupportedPlatform`]. No operation falls back to plaintext storage.
//!
//! ```no_run
//! use secrets::{Secret, SecretId, SecretStore, UnlockPolicy};
//!
//! # async fn save(api_key: String) -> secrets::Result<SecretId> {
//! let store = SecretStore::new(UnlockPolicy::Interactive);
//! let id = SecretId::new();
//! store.set(id, "Personal account", &Secret::new(api_key)).await?;
//! # Ok(id)
//! # }
//! # async fn read(id: SecretId) -> secrets::Result<()> {
//! let runner = SecretStore::new(UnlockPolicy::NonInteractive);
//! if let Some(key) = runner.get(id).await? {
//!     // Pass key.expose() directly to the client that needs it.
//! #   let _ = key.expose();
//! }
//! # Ok(())
//! # }
//! ```
#![deny(unsafe_code)]

use std::{fmt, result::Result as StdResult, str::FromStr};

use serde::{Deserialize, Serialize};
use strum::EnumIs;
use uuid::Uuid;
use zeroize::Zeroizing;

mod error;
#[cfg(target_os = "linux")]
mod linux;

pub use error::{Error, Result};

/// Stable local identifier, independent of the credential and its display name.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct SecretId(Uuid);

impl SecretId {
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SecretId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for SecretId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for SecretId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> StdResult<Self, Self::Err> {
        value.parse().map(Self)
    }
}

/// UTF-8 credential. Its owned buffer is zeroized on drop.
pub struct Secret(Zeroizing<String>);

impl Secret {
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    /// Borrow the plaintext. Callers are responsible for any copies they make.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([REDACTED])")
    }
}

/// Whether the system may ask the user to authorize an operation.
#[derive(Clone, Copy, Debug, EnumIs, Eq, PartialEq)]
pub enum UnlockPolicy {
    Interactive,
    /// Return [`Error::Locked`] when a prompt would be required.
    NonInteractive,
}

/// A lightweight handle. No connection is opened until an operation is requested.
#[derive(Clone, Debug)]
pub struct SecretStore {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    policy: UnlockPolicy,
}

impl SecretStore {
    #[must_use]
    pub const fn new(policy: UnlockPolicy) -> Self {
        Self { policy }
    }

    /// Retrieve a credential, returning `None` if it is absent.
    pub async fn get(&self, id: SecretId) -> Result<Option<Secret>> {
        self.run(id, Operation::Get).await
    }

    /// Save or replace a credential and its public, human-readable label.
    pub async fn set(&self, id: SecretId, label: &str, secret: &Secret) -> Result<()> {
        self.run(id, Operation::Set { label, secret }).await?;
        Ok(())
    }

    /// Remove a credential. Deleting a missing credential succeeds.
    pub async fn delete(&self, id: SecretId) -> Result<()> {
        self.run(id, Operation::Delete).await?;
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    async fn run(&self, _id: SecretId, _operation: Operation<'_>) -> Result<Option<Secret>> {
        Err(Error::UnsupportedPlatform)
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(EnumIs)]
enum Operation<'a> {
    Get,
    Set { label: &'a str, secret: &'a Secret },
    Delete,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_round_trip() {
        let id = SecretId::new();
        assert_ne!(id, SecretId::new());
        assert_eq!(id.0.get_version_num(), 4);
        assert_eq!(id.to_string().parse(), Ok(id));
        assert!("invalid".parse::<SecretId>().is_err());
        let json = serde_json::to_string(&id).expect("serialize ID");
        assert_eq!(json, format!("\"{id}\""));
        assert_eq!(
            serde_json::from_str::<SecretId>(&json).expect("parse ID"),
            id
        );
    }

    #[test]
    fn plaintext_requires_explicit_access() {
        for value in ["", "  clé 🔑\t\n"] {
            let secret = Secret::new(value.to_owned());
            assert_eq!(secret.expose(), value);
            assert_eq!(format!("{secret:?}"), "Secret([REDACTED])");
        }
    }

    #[test]
    fn store_is_shareable() {
        fn check<T: Send + Sync + Clone>() {}
        check::<SecretStore>();
    }

    #[cfg(not(target_os = "linux"))]
    #[tokio::test]
    async fn unsupported_platform() {
        let store = SecretStore::new(UnlockPolicy::NonInteractive);
        let id = SecretId::new();
        assert!(matches!(
            store.get(id).await,
            Err(Error::UnsupportedPlatform)
        ));
        assert_eq!(
            store.set(id, "test", &Secret::new(String::new())).await,
            Err(Error::UnsupportedPlatform)
        );
        assert_eq!(store.delete(id).await, Err(Error::UnsupportedPlatform));
    }
}

//! Offline AI connection management for the editor and runner.
//!
//! Persist only [`ConnectionTarget`] in scripts. [`Connection`] belongs in local
//! settings. Fetch credentials separately, just before using the connection.
//!
//! ```no_run
//! use ai::{Capability, ConnectionScope, ConnectionStore, ConnectionTarget, UnlockPolicy};
//!
//! # async fn example() -> ai::Result<()> {
//! let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
//! let target = ConnectionTarget::Automatic { connection: ConnectionScope::Local };
//! let connection = store.resolve_for(&target, Capability::ImageGeneration)?;
//! let endpoint = connection.effective_endpoint()?;
//! let key = store.credentials(connection.id).await?;
//! # Ok(())
//! # }
//! ```
#![deny(unsafe_code)]

mod capability;
mod connection;
mod error;
mod locality;
mod provider;
mod store;

pub use capability::{Capability, CapabilitySupport};
pub use connection::{
    Connection, ConnectionId, ConnectionRef, ConnectionSelection, CreateConnection,
    CredentialUpdate, UpdateConnection,
};
pub use error::{Error, Result};
pub use locality::{ConnectionScope, ConnectionTarget, Locality};
pub use provider::{Authentication, Provider};
pub use secrets::{Secret, UnlockPolicy};
pub use store::ConnectionStore;
pub use url::Url;

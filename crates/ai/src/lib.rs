//! AI connections, model discovery and generation for the editor and runner.
//! Only [`Client`] performs provider requests. Discovery never runs inference.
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
mod catalogue;
mod client;
mod connection;
mod error;
mod generation;
mod json;
mod locality;
mod model;
mod provider;
mod store;

pub use capability::{Capability, CapabilitySupport};
pub use catalogue::{
    CloudCatalogue, is_dated_model, is_image_suggestion, text_generation_support, token_pricing,
};
#[cfg(feature = "mock-generation")]
pub use client::MOCK_IMAGE_GENERATION;
pub use client::{
    Client, ImageAspectRatio, ImageGenerationRequest, TextGenerationRequest, generate_image,
};
pub use connection::{
    Connection, ConnectionId, ConnectionRef, ConnectionSelection, CreateConnection,
    CredentialUpdate, ModelUpdate, UpdateConnection,
};
pub use error::{Error, Result};
#[cfg(feature = "mock-generation")]
pub use generation::MOCK_GENERATION;
pub use generation::{
    Generation, GenerationMetadata, TextProgress, TextProgressHandler, generate_number,
    generate_text, stream_text,
};
pub use json::{JsonOptions, SchemaError, generate_json, validate_json_schema};
pub use locality::{ConnectionScope, ConnectionTarget, Locality};
pub use model::{Discovery, DiscoveryWarning, ModelInfo, ModelKind};
pub use provider::Provider;
pub use rig_core::{
    catalog::ModelSpec,
    completion::{Cost, Usage},
};
pub use secrets::{Error as SecretError, Secret, UnlockPolicy};
pub use store::ConnectionStore;
pub use url::Url;

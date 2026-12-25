use std::{io, result::Result as StdResult};

use secrets::SecretId;

pub type Result<T> = StdResult<T, Error>;

/// Avoid echoing raw TOML, user-provided URLs or credentials in diagnostics.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("AI features are disabled. Run `actiona-run ai enable` to enable them.")]
    Disabled,
    #[error("cannot read the AI preference from settings.toml")]
    LoadPreference,
    #[error("cannot locate the Actiona settings directory")]
    Directory,
    #[error("cannot read ai-connections.toml, check its permissions and TOML structure")]
    Load,
    #[error("cannot lock ai-connections.toml for editing")]
    Lock(#[source] io::Error),
    #[error("cannot save ai-connections.toml")]
    Save,
    #[error("connection names cannot be empty")]
    EmptyName,
    #[error("connection names must be unique within a provider")]
    DuplicateName,
    #[error("connection IDs and credential IDs must be unique in ai-connections.toml")]
    DuplicateId,
    #[error("the requested AI connection is not configured")]
    MissingConnection,
    #[error(
        "multiple AI connections match this request, choose a capability default for this scope"
    )]
    AmbiguousConnection,
    #[error("the selected AI provider does not support this capability")]
    UnsupportedCapability,
    #[error("the capability default must refer to a compatible connection within its scope")]
    InvalidCapabilityDefault,
    #[error("the default must identify a connection belonging to the provider")]
    InvalidDefault,
    #[error("select a new default before deleting this connection")]
    ReplacementRequired,
    #[error("this provider does not allow a custom endpoint")]
    FixedEndpoint,
    #[error("supply an HTTP or HTTPS endpoint without credentials, query or fragment")]
    InvalidEndpoint,
    #[error("credentials require HTTPS outside the loopback interface")]
    InsecureEndpoint,
    #[error("replace or remove the API key when changing the endpoint")]
    EndpointChanged,
    #[error("a non-empty API key is required")]
    KeyRequired,
    #[error("the connection's API key is missing from the system secret store")]
    MissingCredential,
    #[error(transparent)]
    Secret(#[from] secrets::Error),
    #[error("settings saved but the previous credential {id} could not be removed")]
    Cleanup {
        id: SecretId,
        #[source]
        source: secrets::Error,
    },
    #[error("settings were not saved and the new credential {id} could not be removed")]
    Rollback {
        id: SecretId,
        #[source]
        source: secrets::Error,
    },
}

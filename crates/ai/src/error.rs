use std::{io, result::Result as StdResult};

use secrets::SecretId;

pub type Result<T> = StdResult<T, Error>;

/// Avoid echoing raw TOML, user-provided URLs or credentials in diagnostics.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "AI features are disabled. Uncheck Disable AI in Settings → AI or run `actiona-run ai enable`."
    )]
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
    #[error("the API key is invalid for an HTTP header")]
    InvalidCredential,
    #[error("the provider rejected the credentials (HTTP 401)")]
    Authentication,
    #[error("access to this endpoint is forbidden (HTTP 403)")]
    PermissionDenied,
    #[error("the provider rate limit was reached (HTTP 429)")]
    RateLimited,
    #[error("provider endpoint unavailable (HTTP {0})")]
    Unavailable(u16),
    #[error("the provider redirected the request, check the configured endpoint")]
    Redirect,
    #[error("the provider returned HTTP {0}")]
    Http(u16),
    #[error("cannot communicate with the provider, check the endpoint and network")]
    Transport,
    #[error("the provider request timed out")]
    Timeout,
    #[error("AI request cancelled")]
    Cancelled,
    #[error("the provider returned an invalid response")]
    InvalidResponse,
    #[error("the provider exceeded the response limits")]
    ResponseLimit,
    #[error("the selected provider is unavailable for text generation")]
    UnsupportedTextProvider,
    #[error("choose a model or set the connection default with actiona-run ai edit --text-model")]
    MissingTextModel,
    #[error("the selected provider is unavailable for image generation")]
    UnsupportedImageProvider,
    #[error("choose a model or set the connection default with actiona-run ai edit --image-model")]
    MissingImageModel,
    #[error("the provider returned an invalid or oversized image")]
    InvalidImage,
    #[error(
        "invalid image size for {0}. Use WIDTHxHEIGHT or auto for OpenAI, 512/1K/2K/4K for Gemini or 1K/2K for xAI"
    )]
    InvalidImageSize(&'static str),
    #[error(
        "unsupported image quality for {0}. Use auto/low/medium for xAI, auto/low/medium/high/xhigh/max for OpenAI or omit quality for Gemini"
    )]
    InvalidImageQuality(&'static str),
    #[error(
        "expected the AI response to contain a single finite number without units or other text"
    )]
    InvalidGeneratedNumber,
    #[error("expected a single JSON value from the AI provider (line {line}, column {column})")]
    InvalidGeneratedJson { line: usize, column: usize },
    #[error("invalid JSON Schema (line {line}, column {column})")]
    InvalidSchemaSyntax { line: usize, column: usize },
    #[error("expected a self-contained Draft 2020-12 JSON Schema")]
    InvalidSchema,
    #[error("generated JSON does not match the schema at #{0}")]
    SchemaMismatch(String),
    #[error("native structured output requires a JSON Schema object")]
    NativeSchemaRequired,
    #[error("native structured output is unavailable for this provider")]
    NativeSchemaUnsupported,
    #[error("specify a non-empty model ID valid for this provider")]
    InvalidModel,
    #[error("the prompt cannot be empty")]
    EmptyPrompt,
    #[error("temperature must be finite and nonnegative")]
    InvalidTemperature,
    #[error("the output token limit must be positive")]
    InvalidTokenLimit,
    #[error("cannot encode the requested generation options")]
    InvalidGenerationRequest,
    #[error("the provider stopped at its token limit")]
    Truncated,
    #[error("the provider blocked or refused generation")]
    Refused,
    #[error("the provider returned no usable text or requested a tool")]
    UnexpectedOutput,
    #[error("the provider reported an unsupported completion reason")]
    UnsupportedFinishReason,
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

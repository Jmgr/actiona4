use std::result::Result as StdResult;

use secrets::{Secret, SecretId};
use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};
use url::Url;
use uuid::Uuid;

use crate::{ConnectionScope, ConnectionTarget, Error, Locality, Provider, Result};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ConnectionId(pub(crate) Uuid);

/// Provider-specific portable selection. A script cannot override the destination.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "TargetFields")]
pub struct ConnectionRef {
    pub provider: Provider,
    #[serde(rename = "connection")]
    pub selection: ConnectionSelection,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionSelection {
    #[default]
    Any,
    Named(String),
}

// Read the provider before deciding how to interpret `connection`. Trying
// two untagged variants could turn an invalid provider into an automatic target.
#[derive(Deserialize)]
pub struct TargetFields {
    #[serde(default, deserialize_with = "present")]
    provider: Option<Provider>,
    #[serde(default, deserialize_with = "present")]
    connection: Option<Selector>,
    #[serde(default, deserialize_with = "present")]
    endpoint: Option<IgnoredAny>,
}

// An explicit null is invalid even when the field can be omitted.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    input: D,
) -> StdResult<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Selector {
    Account(ConnectionSelection),
    Scope(ConnectionScope),
}

impl TryFrom<TargetFields> for ConnectionTarget {
    type Error = &'static str;

    fn try_from(fields: TargetFields) -> StdResult<Self, Self::Error> {
        if fields.endpoint.is_some() {
            return Err("a script cannot specify a connection endpoint");
        }
        let connection = fields.connection;
        if let Some(provider) = fields.provider {
            let selection = match connection {
                Some(Selector::Account(selection)) => selection,
                Some(Selector::Scope(_)) => return Err("a provider cannot specify a scope"),
                None => ConnectionSelection::Any,
            };
            return Ok(Self::Provider(ConnectionRef {
                provider,
                selection,
            }));
        }
        match connection {
            Some(Selector::Account(ConnectionSelection::Any)) => Ok(Self::Automatic {
                connection: ConnectionScope::Any,
            }),
            Some(Selector::Scope(connection)) => Ok(Self::Automatic { connection }),
            _ => Err("expected a provider or a connection scope"),
        }
    }
}

impl TryFrom<TargetFields> for ConnectionRef {
    type Error = &'static str;

    fn try_from(fields: TargetFields) -> StdResult<Self, Self::Error> {
        match ConnectionTarget::try_from(fields)? {
            ConnectionTarget::Provider(reference) => Ok(reference),
            ConnectionTarget::Automatic { .. } => Err("expected a provider"),
        }
    }
}

/// Local metadata. The key itself always lives in the system secret store.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Connection {
    pub id: ConnectionId,
    pub name: String,
    pub provider: Provider,
    pub endpoint: Option<Url>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_model: Option<String>,
    pub secret_id: Option<SecretId>,
}

pub struct CreateConnection {
    pub name: String,
    pub provider: Provider,
    pub endpoint: Option<Url>,
    pub text_model: Option<String>,
    pub image_model: Option<String>,
    pub credential: Option<Secret>,
}

/// Complete replacement of editable fields. Use `None` to restore the default URL.
pub struct UpdateConnection {
    pub name: String,
    pub endpoint: Option<Url>,
    pub credential: CredentialUpdate,
    pub text_model: ModelUpdate,
    pub image_model: ModelUpdate,
}

#[derive(Default)]
pub enum ModelUpdate {
    #[default]
    Keep,
    Set(String),
    Clear,
}

#[derive(Default)]
pub enum CredentialUpdate {
    #[default]
    Keep,
    Replace(Secret),
    Remove,
}

impl Connection {
    /// Resolve a provider default or the configured override.
    pub fn effective_endpoint(&self) -> Result<Url> {
        if self.endpoint.is_some() && !self.provider.configurable_endpoint() {
            return Err(Error::FixedEndpoint);
        }
        let url = match &self.endpoint {
            Some(url) => url.clone(),
            None => Url::parse(
                self.provider
                    .default_endpoint()
                    .ok_or(Error::InvalidEndpoint)?,
            )
            .map_err(|_| Error::InvalidEndpoint)?,
        };
        if !matches!(url.scheme(), "http" | "https")
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(Error::InvalidEndpoint);
        }
        if self.secret_id.is_some()
            && url.scheme() != "https"
            && Locality::from_url(&url) != Locality::Local
        {
            return Err(Error::InsecureEndpoint);
        }
        Ok(url)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.name.is_empty() {
            return Err(Error::EmptyName);
        }
        if self.image_model.is_some() && !self.provider.supports_image_generation() {
            return Err(Error::UnsupportedImageProvider);
        }
        if self.provider.requires_api_key() && self.secret_id.is_none() {
            return Err(Error::KeyRequired);
        }
        self.effective_endpoint()?;
        Ok(())
    }
}

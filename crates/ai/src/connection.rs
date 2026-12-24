use secrets::{Secret, SecretId};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::{Error, Locality, Provider, Result};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ConnectionId(pub(crate) Uuid);

/// Provider-specific portable selection. A script cannot override the destination.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionRef {
    pub provider: Provider,
    #[serde(default, rename = "connection")]
    pub selection: ConnectionSelection,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionSelection {
    #[default]
    Any,
    Named(String),
}

/// Local metadata. The key itself always lives in the system secret store.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub id: ConnectionId,
    pub name: String,
    pub provider: Provider,
    pub endpoint: Option<Url>,
    pub secret_id: Option<SecretId>,
}

pub struct CreateConnection {
    pub name: String,
    pub provider: Provider,
    pub endpoint: Option<Url>,
    pub credential: Option<Secret>,
}

/// Complete replacement of editable fields. Use `None` to restore the default URL.
pub struct UpdateConnection {
    pub name: String,
    pub endpoint: Option<Url>,
    pub credential: CredentialUpdate,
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
        if self.provider.authentication().is_api_key_required() && self.secret_id.is_none() {
            return Err(Error::KeyRequired);
        }
        self.effective_endpoint()?;
        Ok(())
    }
}

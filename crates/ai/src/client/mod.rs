use std::time::Duration;

use reqwest::{RequestBuilder, StatusCode, header::HeaderValue, redirect, retry};
use serde::de::DeserializeOwned;

use crate::{ConnectionId, ConnectionStore, Error, Provider, Result, Secret, Url};

mod discovery;
mod generation;
mod image;
mod streaming;

pub use generation::TextGenerationRequest;
#[cfg(feature = "mock-generation")]
pub use image::MOCK_IMAGE_GENERATION;
pub use image::{ImageAspectRatio, ImageGenerationRequest, generate_image};

const MAX_DISCOVERY_BYTES: usize = 8 * 1024 * 1024;

/// Reusable HTTP transport. Credentials and model data are scoped to one operation.
pub struct Client {
    http: reqwest::Client,
    discovery_timeout: Duration,
    #[cfg(test)]
    pub(crate) test_base: Option<Url>,
}

impl Client {
    pub fn new() -> Result<Self> {
        Self::build(Duration::from_secs(30))
    }

    pub(crate) fn build(timeout: Duration) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .redirect(redirect::Policy::none())
            .retry(retry::never())
            .build()
            .map_err(|_| Error::Transport)?;
        Ok(Self {
            http,
            discovery_timeout: timeout,
            #[cfg(test)]
            test_base: None,
        })
    }

    // This request has no provider session, credentials or user-supplied parameters.
    pub(crate) async fn public_catalogue(&self) -> Result<Vec<u8>> {
        let url = "https://models.dev/api.json";
        #[cfg(test)]
        let url = self.test_base.as_ref().map_or(url, Url::as_str);
        read_response(
            self.http.get(url).timeout(self.discovery_timeout),
            32 * 1024 * 1024,
        )
        .await
    }

    async fn session<'a>(
        &'a self,
        store: &'a ConnectionStore,
        id: ConnectionId,
    ) -> Result<Session<'a>> {
        let connection = store.get(id)?;
        let base = connection.effective_endpoint()?;
        #[cfg(test)]
        let base = self.mock_endpoint(base);
        let key = store.credentials(id).await?;
        Ok(self.session_at(store, connection.provider, base, key))
    }

    #[cfg(test)]
    fn mock_endpoint(&self, base: Url) -> Url {
        if let Some(mut mock) = self.test_base.clone() {
            mock.set_path(base.path());
            mock
        } else {
            base
        }
    }

    const fn session_at<'a>(
        &'a self,
        store: &'a ConnectionStore,
        provider: Provider,
        base: Url,
        key: Option<Secret>,
    ) -> Session<'a> {
        Session {
            http: &self.http,
            discovery_timeout: self.discovery_timeout,
            store,
            provider,
            base,
            key,
        }
    }
}

struct Session<'a> {
    http: &'a reqwest::Client,
    discovery_timeout: Duration,
    store: &'a ConnectionStore,
    provider: Provider,
    base: Url,
    key: Option<Secret>,
}

impl Session<'_> {
    fn reflects_key(&self, s: &str) -> bool {
        self.key.as_ref().is_some_and(|k| {
            let key = k.expose();
            s == key || (key.len() >= 8 && s.contains(key))
        })
    }

    // Append segments rather than joining an absolute path, preserving API
    // versions and reverse-proxy prefixes on configurable endpoints.
    fn url(&self, route: &str) -> Result<Url> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| Error::InvalidEndpoint)?
            .pop_if_empty()
            .extend(route.split('/'));
        Ok(url)
    }

    async fn discover<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T> {
        let mut request = request.timeout(self.discovery_timeout);
        // Recheck after credential retrieval and before every provider request.
        self.store.check_enabled().await?;
        if let Some(key) = &self.key {
            request = match self.provider {
                Provider::Anthropic => request
                    .header("anthropic-version", "2023-06-01")
                    .header("x-api-key", sensitive(key)?),
                Provider::Gemini => request.header("x-goog-api-key", sensitive(key)?),
                _ => request.bearer_auth(key.expose()),
            };
        }

        let body = read_response(request, MAX_DISCOVERY_BYTES).await?;
        serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse)
    }
}

async fn read_response(request: RequestBuilder, limit: usize) -> Result<Vec<u8>> {
    let mut response = request.send().await.map_err(|e| transport_error(&e))?;
    if !response.status().is_success() {
        return Err(status_error(response.status()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| transport_error(&e))? {
        if chunk.len() > limit - body.len() {
            return Err(Error::ResponseLimit);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn status_error(status: StatusCode) -> Error {
    match status {
        status if status.is_redirection() => Error::Redirect,
        StatusCode::UNAUTHORIZED => Error::Authentication,
        StatusCode::FORBIDDEN => Error::PermissionDenied,
        StatusCode::TOO_MANY_REQUESTS => Error::RateLimited,
        status if status.is_server_error() || matches!(status.as_u16(), 404 | 405 | 410) => {
            Error::Unavailable(status.as_u16())
        }
        status => Error::Http(status.as_u16()),
    }
}

fn sensitive(key: &Secret) -> Result<HeaderValue> {
    let mut value = HeaderValue::from_str(key.expose()).map_err(|_| Error::InvalidCredential)?;
    value.set_sensitive(true);
    Ok(value)
}

// reqwest errors may contain URLs or response details. Don't retain a raw source.
fn transport_error(error: &reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else if error.is_builder() {
        Error::InvalidCredential
    } else {
        Error::Transport
    }
}

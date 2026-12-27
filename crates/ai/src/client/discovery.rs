//! Live account diagnostics for `ai test` and `ai models`.
//! Rig's normalized listings omit capability flags and OpenAI cursors.
use std::{
    collections::{HashMap, HashSet},
    mem,
};

use futures_util::{StreamExt as _, stream};
use rig_core::providers::{ollama::ListModelEntry, openai::wire::ModelEntry};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{Client, Session};
use crate::{
    Capability, CloudCatalogue, ConnectionId, ConnectionStore, Discovery, DiscoveryWarning, Error,
    ModelInfo, ModelKind, Provider, Result,
};

const MAX_PAGES: usize = 100;
const MAX_MODELS: usize = 50_000;

impl Client {
    /// Check access to just the first catalogue page, including its response shape.
    pub async fn test_connection(
        &self,
        store: &ConnectionStore,
        id: ConnectionId,
        cancel: &CancellationToken,
    ) -> Result<()> {
        cancel
            .run_until_cancelled(async {
                let session = self.session(store, id).await?;
                session.page(None).await?;
                Ok(())
            })
            .await
            .ok_or(Error::Cancelled)?
    }

    /// Return all catalogue pages, optionally enriching individual models.
    pub async fn list_models(
        &self,
        store: &ConnectionStore,
        id: ConnectionId,
        details: bool,
        cancel: &CancellationToken,
    ) -> Result<Discovery> {
        cancel
            .run_until_cancelled(async {
                self.session(store, id).await?.list_models(details).await
            })
            .await
            .ok_or(Error::Cancelled)?
    }

    /// Query a preset text server at its fixed loopback URL before saving an account.
    /// No credentials are loaded and no connection or model is created.
    pub async fn local_models(
        &self,
        store: &ConnectionStore,
        provider: Provider,
    ) -> Result<Discovery> {
        if !provider.has_local_model_discovery() {
            return Err(Error::InvalidEndpoint);
        }
        let base = provider
            .default_endpoint()
            .ok_or(Error::InvalidEndpoint)?
            .parse()
            .map_err(|_| Error::InvalidEndpoint)?;
        #[cfg(test)]
        let base = self.mock_endpoint(base);
        self.session_at(store, provider, base, None)
            .list_models(true)
            .await
    }
}

struct Page {
    models: Vec<ModelInfo>,
    next: Option<String>,
}

impl Session<'_> {
    async fn list_models(&self, details: bool) -> Result<Discovery> {
        let mut result = Discovery::default();
        let mut cursor = None;
        let mut seen = HashSet::new();
        loop {
            let page = self.page(cursor.as_deref()).await?;
            if result.models.len() + page.models.len() > MAX_MODELS {
                return Err(Error::ResponseLimit);
            }
            result.models.extend(page.models);
            let Some(next) = page.next else { break };
            if !seen.insert(next.clone()) {
                return Err(Error::InvalidResponse);
            }
            if seen.len() >= MAX_PAGES {
                return Err(Error::ResponseLimit);
            }
            cursor = Some(next);
        }
        if details && !result.models.is_empty() {
            match self.provider {
                Provider::Ollama => self.ollama_details(&mut result).await?,
                Provider::LmStudio => self.lm_studio_details(&mut result.models).await?,
                _ => {}
            }
        }
        if !self.provider.configurable_endpoint() {
            let catalogue = CloudCatalogue::cached().await;
            for model in &mut result.models {
                catalogue.enrich(self.provider, model);
            }
        }
        Ok(result)
    }

    async fn page(&self, cursor: Option<&str>) -> Result<Page> {
        let page = match self.provider {
            Provider::Gemini => self.gemini_page(cursor).await?,
            Provider::Ollama => {
                #[derive(Deserialize)]
                struct Tags {
                    models: Vec<Tag>,
                }
                let tags: Tags = self.get("api/tags", None).await?;
                Page {
                    models: tags.models.into_iter().map(ModelInfo::from).collect(),
                    next: None,
                }
            }
            Provider::ComfyUi => {
                let files: Vec<String> = self.get("models/checkpoints", None).await?;
                let models = files
                    .into_iter()
                    .map(|name| ModelInfo {
                        kind: ModelKind::Checkpoint,
                        ..ModelInfo::new(name)
                    })
                    .collect();
                Page { models, next: None }
            }
            _ => self.cursor_page(cursor).await?,
        };
        // Never repeat a reflected credential in output or a subsequent URL.
        let reflected = |s: &str| self.reflects_key(s);
        if page.models.iter().any(|m| {
            m.id.trim().is_empty()
                || reflected(&m.id)
                || m.display_name.as_deref().is_some_and(reflected)
        }) || page
            .next
            .as_deref()
            .is_some_and(|s| s.trim().is_empty() || reflected(s))
        {
            return Err(Error::InvalidResponse);
        }
        Ok(page)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        route: &str,
        cursor: Option<(&str, &str)>,
    ) -> Result<T> {
        let mut url = self.url(route)?;
        if let Some((name, value)) = cursor {
            url.query_pairs_mut().append_pair(name, value);
        }
        self.discover(self.http.get(url)).await
    }

    async fn cursor_page(&self, cursor: Option<&str>) -> Result<Page> {
        #[derive(Deserialize)]
        struct Listing {
            data: Vec<Entry>,
            #[serde(default)]
            has_more: bool,
            last_id: Option<String>,
        }
        let path = match self.provider {
            Provider::Anthropic => "v1/models",
            _ => self
                .provider
                .dialect()
                .ok_or(Error::InvalidEndpoint)?
                .quirks
                .models_path
                .trim_start_matches('/'),
        };
        let parameter = if self.provider == Provider::Anthropic {
            "after_id"
        } else {
            "after"
        };
        let page: Listing = self.get(path, cursor.map(|id| (parameter, id))).await?;
        let next = if page.has_more {
            Some(page.last_id.ok_or(Error::InvalidResponse)?)
        } else {
            None
        };
        let models = page
            .data
            .into_iter()
            .map(|entry| entry.into_model(self.provider))
            .collect::<Result<_>>()?;
        Ok(Page { models, next })
    }

    async fn gemini_page(&self, cursor: Option<&str>) -> Result<Page> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Response {
            models: Vec<Model>,
            next_page_token: Option<String>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Model {
            name: String,
            display_name: Option<String>,
            #[serde(default)]
            supported_generation_methods: Vec<String>,
        }

        let response: Response = self
            .get("v1beta/models", cursor.map(|token| ("pageToken", token)))
            .await?;
        let mut models = Vec::with_capacity(response.models.len());
        for model in response.models {
            let id = model
                .name
                .strip_prefix("models/")
                .ok_or(Error::InvalidResponse)?;
            let mut info = ModelInfo::new(id.to_owned());
            info.display_name = model.display_name;
            // generateContent alone does not specify any input or output modality.
            if model
                .supported_generation_methods
                .iter()
                .any(|m| matches!(m.as_str(), "embedContent" | "batchEmbedContents"))
            {
                info.set_supported(Capability::Embeddings, true);
            }
            models.push(info);
        }
        Ok(Page {
            models,
            next: response.next_page_token.filter(|s| !s.is_empty()),
        })
    }

    // LM Studio's native API knows model types. Only annotate IDs advertised
    // by the OpenAI-compatible endpoint, including named loaded instances.
    async fn lm_studio_details(&self, models: &mut [ModelInfo]) -> Result<()> {
        #[derive(Deserialize)]
        struct Listing {
            models: Vec<Model>,
        }
        #[derive(Deserialize)]
        struct Model {
            key: String,
            r#type: String,
            #[serde(default)]
            loaded_instances: Vec<Instance>,
        }
        #[derive(Deserialize)]
        struct Instance {
            id: String,
        }

        // Preserve the configured origin and proxy prefix. Don't guess a
        // sibling route for a custom API base that doesn't end in /v1.
        if !self.base.path().trim_end_matches('/').ends_with("/v1") {
            return Ok(());
        }
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| Error::InvalidEndpoint)?
            .pop_if_empty()
            .pop()
            .extend(["api", "v1", "models"]);
        let listing = match self.discover::<Listing>(self.http.get(url)).await {
            Ok(listing) => listing,
            Err(error @ (Error::Disabled | Error::LoadPreference)) => return Err(error),
            // Older versions and proxies may expose only the compatible API.
            Err(_) => return Ok(()),
        };
        let mut types = HashMap::new();
        for model in &listing.models {
            let kind = model.r#type.as_str();
            types.insert(model.key.as_str(), kind);
            for instance in &model.loaded_instances {
                types.insert(instance.id.as_str(), kind);
            }
        }
        for model in models {
            let Some(&kind) = types.get(model.id.as_str()) else {
                continue;
            };
            match kind {
                "llm" if model.support(Capability::TextGeneration).is_unknown() => {
                    model.set_supported(Capability::TextGeneration, true);
                }
                "embedding" | "decision" => {
                    model.set_supported(Capability::TextGeneration, false);
                    if kind == "embedding" {
                        model.set_supported(Capability::Embeddings, true);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn ollama_details(&self, discovery: &mut Discovery) -> Result<()> {
        #[derive(Deserialize)]
        struct Details {
            capabilities: Vec<String>,
        }

        // Own the rows while the requests are in flight. Keep the catalogue
        // order even when the server finishes requests out of order.
        let url = &self.url("api/show")?;
        let mut lookups = stream::iter(mem::take(&mut discovery.models))
            .map(|model| async move {
                let request = self
                    .http
                    .post(url.clone())
                    .json(&json!({"model": model.id}));
                let result = self.discover::<Details>(request).await;
                (model, result)
            })
            .buffered(4);

        while let Some((mut model, result)) = lookups.next().await {
            match result {
                Ok(details) => {
                    for name in details.capabilities {
                        let capability = match name.as_str() {
                            "completion" => Capability::TextGeneration,
                            "vision" => Capability::ImageUnderstanding,
                            "embedding" => Capability::Embeddings,
                            "image" => Capability::ImageGeneration,
                            "speech" => Capability::SpeechSynthesis,
                            _ => continue,
                        };
                        model.set_supported(capability, true);
                    }
                }
                Err(error @ (Error::Disabled | Error::LoadPreference)) => return Err(error),
                Err(error) => discovery.warnings.push(DiscoveryWarning {
                    model_id: model.id.clone(),
                    error,
                }),
            }
            discovery.models.push(model);
        }
        Ok(())
    }
}

// Both cursor-based APIs use the id/name fields of Rig's model entry.
// Preserve the extra display name and explicit flags returned by the server.
#[derive(Deserialize)]
struct Entry {
    #[serde(flatten)]
    model: ModelEntry,
    display_name: Option<String>,
    capabilities: Option<Value>,
    architecture: Option<Value>,
}

impl Entry {
    fn into_model(self, provider: Provider) -> Result<ModelInfo> {
        let mut info = ModelInfo::new(self.model.id);
        info.display_name = self.display_name.or(self.model.name);
        if provider == Provider::Anthropic {
            if let Some(image) = self
                .capabilities
                .as_ref()
                .and_then(|caps| caps.get("image_input"))
                .filter(|v| !v.is_null())
            {
                let supported = image["supported"].as_bool().ok_or(Error::InvalidResponse)?;
                info.set_supported(Capability::ImageUnderstanding, supported);
            }
            return Ok(info);
        }
        if provider == Provider::Mistral
            && let Some(flags) = &self.capabilities
        {
            for (field, capability) in [
                ("completion_chat", Capability::TextGeneration),
                ("vision", Capability::ImageUnderstanding),
            ] {
                if let Some(value) = flags[field].as_bool() {
                    info.set_supported(capability, value);
                }
            }
        }
        // Some compatible servers extend the basic list response. Only
        // interpret explicit flags that match Actiona's capability names.
        match self.capabilities {
            Some(Value::Object(flags)) => {
                for (name, value) in flags {
                    if let (Ok(capability), Some(supported)) = (name.parse(), value.as_bool()) {
                        info.set_supported(capability, supported);
                    }
                }
            }
            Some(Value::Array(names)) => {
                for name in names {
                    if let Some(capability) = name.as_str().and_then(|s| s.parse().ok()) {
                        info.set_supported(capability, true);
                    }
                }
            }
            _ => {}
        }
        // llama.cpp uses ["text"] as a compatibility fallback, even when
        // generation is unavailable. Only use modalities to rule out text.
        if provider == Provider::LlamaCpp
            && let Some(outputs) = self
                .architecture
                .as_ref()
                .and_then(|arch| arch.get("output_modalities"))
                .and_then(Value::as_array)
            && !outputs.is_empty()
            && outputs.iter().all(|v| v.is_string() && v != "text")
        {
            info.set_supported(Capability::TextGeneration, false);
        }
        Ok(info)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Tag {
    Complete(ListModelEntry),
    // Older servers and proxies may only report one identifier.
    Single {
        #[serde(alias = "model")]
        name: String,
    },
}

impl From<Tag> for ModelInfo {
    fn from(tag: Tag) -> Self {
        match tag {
            Tag::Complete(entry) => {
                let mut info = Self::new(entry.model);
                info.display_name = (info.id != entry.name).then_some(entry.name);
                info
            }
            Tag::Single { name } => Self::new(name),
        }
    }
}

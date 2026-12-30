use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

use config::Store;
use rig_core::catalog::{Catalog, ModelFacts, ModelSpec};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use strum::IntoEnumIterator as _;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::{is_image_suggestion, vendor};
use crate::{
    Capability, Client, ConnectionId, ConnectionStore, Error, ModelInfo, Provider, Result,
    store::check_ai_enabled,
};

static REFRESH: Mutex<()> = Mutex::const_new(());

/// The public catalogue is shared by all accounts. It contains no connection data.
pub struct CloudCatalogue {
    catalog: Catalog,
    fetched: Option<u64>,
}

#[derive(Default, Deserialize, Serialize)]
struct Cache {
    fetched: u64,
    json: String,
}

fn vendors() -> impl Iterator<Item = Provider> {
    Provider::iter().filter(|&provider| vendor(provider).is_some())
}

fn cache() -> Option<Store<Cache>> {
    config::state_store("ai-catalogue.toml").ok()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl CloudCatalogue {
    /// Use the bundled catalogue without any filesystem access.
    #[must_use]
    pub fn bundled() -> Self {
        Self {
            catalog: Catalog::builtin().clone(),
            fetched: None,
        }
    }

    /// Read the last successful refresh, even if stale, or use Rig's built-in data.
    /// This never contacts a server or opens a keyring.
    pub async fn cached() -> Self {
        Self::read(cache().as_ref()).await
    }

    async fn read(file: Option<&Store<Cache>>) -> Self {
        if let Some(file) = file
            && file.load().await.is_ok()
            && let Ok(data) = file.with(|cache| Self::parse(&cache.json, cache.fetched))
        {
            return data;
        }
        Self::bundled()
    }

    pub(crate) fn parse(json: &str, fetched: u64) -> Result<Self> {
        let (update, _) = Catalog::from_models_dev(json).map_err(|_| Error::InvalidResponse)?;
        // Rig skips malformed rows. Don't replace a good cache with an empty
        // response or a feed missing an entire supported provider.
        if !vendors().all(|provider| {
            update
                .iter()
                .any(|spec| Some(spec.provider) == vendor(provider))
        }) {
            return Err(Error::InvalidResponse);
        }
        Ok(Self {
            catalog: Catalog::builtin().with_models_dev(&update),
            fetched: Some(fetched),
        })
    }

    pub(crate) fn pricing_facts(&self, provider: Provider, model: &str) -> Option<ModelFacts> {
        let vendor = vendor(provider)?;
        let pricing = super::token_pricing(self.catalog.get(vendor, model)?.spec)?;
        // Rig uses the same facts to encode and to price a call. A downloaded
        // catalogue can supply rates, but must not change request options.
        let mut spec = Catalog::builtin()
            .get(vendor, model)
            .map_or_else(|| ModelSpec::new(vendor, model), |entry| entry.spec.clone());
        model.clone_into(&mut spec.id);
        Some(ModelFacts::new(spec.with_pricing(pricing)))
    }

    #[must_use]
    pub fn is_fresh(&self) -> bool {
        self.fetched
            .and_then(|time| now().checked_sub(time))
            .is_some_and(|age| age < 86400)
    }

    /// Download the public models.dev feed once per day unless explicitly forced.
    /// On failure the caller can continue using the previous catalogue.
    pub async fn refresh(force: bool) -> Result<Self> {
        Self::refresh_with(cache().as_ref(), force, async || {
            check_ai_enabled().await?;
            Client::new()?.public_catalogue().await
        })
        .await
    }

    async fn refresh_with(
        file: Option<&Store<Cache>>,
        force: bool,
        fetch: impl AsyncFnOnce() -> Result<Vec<u8>>,
    ) -> Result<Self> {
        let _guard = REFRESH.lock().await;
        if !force {
            let previous = Self::read(file).await;
            if previous.is_fresh() {
                return Ok(previous);
            }
        }
        let bytes = fetch().await?;
        // Keep only sections belonging to our supported providers.
        let mut sections: BTreeMap<&str, &RawValue> =
            serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        sections.retain(|name, _| {
            vendors().any(|provider| {
                *name
                    == if provider == Provider::Gemini {
                        "google"
                    } else {
                        provider.id()
                    }
            })
        });
        let json = serde_json::to_string(&sections).map_err(|_| Error::InvalidResponse)?;
        let fetched = now();
        let data = Self::parse(&json, fetched)?;
        if let Some(file) = file {
            // A read-only state directory must not prevent browsing.
            let _ = file.replace(Cache { fetched, json }).await;
        }
        Ok(data)
    }

    pub fn enrich(&self, provider: Provider, model: &mut ModelInfo) {
        model.catalogue = model.lookup(&self.catalog, provider);
    }

    /// Candidates only. Eligibility and access depend on the account used at runtime.
    pub fn models(&self, provider: Provider) -> impl Iterator<Item = &ModelSpec> {
        let key = vendor(provider);
        self.catalog
            .iter()
            .filter(move |spec| Some(spec.provider) == key)
    }
}

impl Client {
    /// Account-specific suggestions for a gap in the public catalogue.
    /// Keep these rows separate from the shared catalogue and its disk cache.
    pub async fn openai_image_suggestions(
        &self,
        store: &ConnectionStore,
        id: ConnectionId,
        catalogue: &CloudCatalogue,
    ) -> Result<Vec<ModelSpec>> {
        if store.get(id)?.provider != Provider::OpenAi
            || catalogue.models(Provider::OpenAi).any(is_image_suggestion)
        {
            return Ok(Vec::new());
        }
        let provider = vendor(Provider::OpenAi).ok_or(Error::InvalidEndpoint)?;
        let discovery = self
            .list_models(store, id, false, &CancellationToken::new())
            .await?;
        let mut suggestions = BTreeMap::new();
        for model in discovery.models {
            // Use this refresh's deprecation status, including for dated aliases.
            if catalogue
                .catalog
                .get(provider, &model.id)
                .is_some_and(|entry| entry.spec.deprecated)
            {
                continue;
            }
            // OpenAI usually supplies IDs alone. Infer only the dedicated GPT
            // Image family, never vision support or arbitrary IDs containing "image".
            let support = model.capabilities[&Capability::ImageGeneration];
            if support.is_unsupported()
                || (support.is_unknown() && !model.id.starts_with("gpt-image-"))
            {
                continue;
            }
            let mut spec = ModelSpec::new(provider, model.id);
            if let Some(name) = model.display_name {
                spec.display_name = name;
            }
            spec.details.kind = Some("image".into());
            suggestions.insert(spec.id.clone(), spec);
        }
        Ok(suggestions.into_values().collect())
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, time::Duration};

    use serde_json::json;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    use super::*;
    use crate::text_generation_support;

    fn feed() -> serde_json::Value {
        let model = json!({
            "name": "New model", "description": "A new release.",
            "limit": {"context": 8192, "output": 2048},
            "modalities": {"input": ["text"], "output": ["text"]},
            "cost": {"input": 1.25, "output": 2.50}
        });
        json!({
            "openai": {"models": {"new-openai": model}},
            "anthropic": {"models": {"new-claude": model}},
            "google": {"models": {"new-gemini": model}},
            "groq": {"models": {"new-groq": model}},
            "deepseek": {"models": {"new-deepseek": model}},
            "xai": {"models": {"new-xai": model}},
            "mistral": {"models": {"new-mistral": model}},
            "openrouter": {"models": {"org/new-router": model}},
            "unrelated": {"models": {"gateway-only": model}}
        })
    }

    #[test]
    fn generation_pricing_uses_cached_rates_and_omits_incomplete_estimates() {
        let mut data = feed();
        data["google"]["models"]["new-gemini"]["cost"] = json!({"input":0, "output":0});
        let catalogue = CloudCatalogue::parse(&data.to_string(), now()).unwrap();
        assert!(
            catalogue
                .pricing_facts(Provider::Gemini, "new-gemini")
                .is_none()
        );
        let facts = catalogue
            .pricing_facts(Provider::OpenAi, "new-openai")
            .unwrap();
        let pricing = facts.spec().unwrap().pricing.unwrap();
        let mut meta = crate::GenerationMetadata {
            provider: Provider::OpenAi,
            model: "new-openai".into(),
            response_model: None,
            response_id: None,
            duration: Duration::ZERO,
            usage: crate::Usage::new()
                .input_tokens(200_000)
                .output_tokens(100_000),
        };
        meta.usage.cost = pricing.cost(&meta.usage);
        assert_eq!(meta.estimated_cost_usd(), Some(0.5));
        meta.usage.cached_input_tokens = Some(20);
        meta.usage.cost = pricing.cost(&meta.usage);
        assert!(
            meta.usage
                .cost
                .as_ref()
                .is_some_and(|cost| !cost.is_complete())
        );
        assert_eq!(meta.estimated_cost_usd(), None);
    }

    #[test]
    fn audio_input_and_mixed_audio_output_have_different_text_support() {
        let mut data = feed();
        data["google"]["models"]["new-gemini"]["modalities"]["output"] = json!(["text", "audio"]);
        data["openai"]["models"]["new-openai"]["modalities"]["input"] = json!(["audio", "text"]);
        data["anthropic"]["models"]["new-claude"]["type"] = json!("music");
        let catalogue = CloudCatalogue::parse(&data.to_string(), now()).unwrap();
        let support = |provider, id: &str| {
            let model = catalogue.models(provider).find(|m| m.id == id).unwrap();
            text_generation_support(model)
        };
        assert!(support(Provider::Gemini, "new-gemini").is_unknown());
        assert!(support(Provider::OpenAi, "new-openai").is_supported());
        assert!(support(Provider::Anthropic, "new-claude").is_unsupported());
    }

    #[tokio::test]
    async fn anonymous_refresh_is_shared_by_clouds_and_preserves_offline_data() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(feed()))
            .expect(1)
            .mount(&server)
            .await;
        let mut client = Client::new().unwrap();
        client.test_base = Some(format!("{}/api.json", server.uri()).parse().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let file = || Store::new(dir.path().to_owned(), "models.toml");
        let fetch = async || client.public_catalogue().await;
        let data = CloudCatalogue::refresh_with(Some(&file()), false, fetch)
            .await
            .unwrap();
        assert!(data.is_fresh());
        let requests = server.received_requests().await.unwrap();
        let request = &requests[0];
        assert!(request.url.query().is_none() && request.body.is_empty());
        for key in ["authorization", "x-api-key", "x-goog-api-key"] {
            assert!(!request.headers.contains_key(key));
        }
        let cached = CloudCatalogue::refresh_with(Some(&file()), false, fetch)
            .await
            .unwrap();
        for (provider, id) in [
            (Provider::OpenAi, "new-openai"),
            (Provider::Anthropic, "new-claude"),
            (Provider::Gemini, "new-gemini"),
            (Provider::Groq, "new-groq"),
            (Provider::DeepSeek, "new-deepseek"),
            (Provider::XAi, "new-xai"),
            (Provider::Mistral, "new-mistral"),
            (Provider::OpenRouter, "org/new-router"),
        ] {
            let model = cached.models(provider).find(|m| m.id == id).unwrap();
            assert!(text_generation_support(model).is_supported());
            assert_eq!(model.display_name, "New model");
            assert_eq!(model.details.description.as_deref(), Some("A new release."));
            assert_eq!(model.context_window, Some(8192));
            assert_eq!(model.pricing.unwrap().input, 1.25);
        }
        assert!(
            cached
                .models(Provider::OpenAi)
                .any(|m| m.id == "gpt-4o-mini")
        );
        assert!(
            !cached
                .models(Provider::OpenAi)
                .any(|m| m.id == "new-gemini")
        );
        assert_eq!(cached.models(Provider::OpenAiCompatible).count(), 0);
        assert!(
            !fs::read_to_string(file().path())
                .unwrap()
                .contains("gateway-only")
        );
    }

    #[tokio::test]
    async fn failed_and_incomplete_updates_leave_the_last_good_catalogue_intact() {
        let dir = tempfile::tempdir().unwrap();
        let file = Store::new(dir.path().to_owned(), "models.toml");
        assert!(!CloudCatalogue::read(Some(&file)).await.is_fresh());
        file.replace(Cache {
            fetched: now() - 86400,
            json: feed().to_string(),
        })
        .await
        .unwrap();
        assert!(
            CloudCatalogue::refresh_with(Some(&file), false, async || Err(Error::Transport))
                .await
                .is_err()
        );
        let mut partial = feed();
        partial["google"]["models"] = json!({});
        for bad in [b"invalid".to_vec(), partial.to_string().into_bytes()] {
            assert!(
                CloudCatalogue::refresh_with(Some(&file), true, async || Ok(bad))
                    .await
                    .is_err()
            );
        }
        let stale = CloudCatalogue::read(Some(&file)).await;
        assert!(!stale.is_fresh());
        assert!(stale.models(Provider::Gemini).any(|m| m.id == "new-gemini"));
        fs::write(file.path(), "broken").unwrap();
        let offline = CloudCatalogue::read(Some(&file)).await;
        assert!(
            offline
                .models(Provider::OpenAi)
                .any(|m| m.id == "gpt-4o-mini")
        );
    }
}

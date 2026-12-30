use ai::{
    Capability, Client, CloudCatalogue, ConnectionId, ConnectionScope, ConnectionStore,
    ConnectionTarget, ModelInfo, ModelSpec, Provider, UnlockPolicy,
};
use strum::IntoEnumIterator as _;
use tokio_util::sync::CancellationToken;

use super::Kind;

pub fn uses_server(target: &ConnectionTarget) -> bool {
    match target {
        ConnectionTarget::Provider(account) => account.provider.configurable_endpoint(),
        ConnectionTarget::Automatic { connection } => *connection == ConnectionScope::Local,
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Load {
    Cached,
    IfStale,
    Force,
}

impl Load {
    async fn catalogue(self) -> ai::Result<CloudCatalogue> {
        if cfg!(test) {
            return Ok(CloudCatalogue::bundled());
        }
        match self {
            Self::Cached => Ok(CloudCatalogue::cached().await),
            Self::IfStale | Self::Force => CloudCatalogue::refresh(self == Self::Force).await,
        }
    }
}

#[derive(Default)]
pub struct Choices {
    catalogue: Option<CloudCatalogue>,
    account_images: Vec<ModelSpec>,
    pub default_id: Option<String>,
    providers: Vec<Provider>,
    pub(super) server: Option<(Provider, Vec<ModelInfo>)>,
}

impl Choices {
    pub async fn local_models(provider: Provider) -> ai::Result<Self> {
        // GPUI tests must not probe the developer's local servers.
        if cfg!(test) {
            let mut model = ModelInfo::new("example".into());
            model
                .capabilities
                .insert(Capability::TextGeneration, ai::CapabilitySupport::Supported);
            return Ok(Self::server(provider, vec![model]));
        }
        let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
        let discovery = Client::new()?.local_models(&store, provider).await?;
        Ok(Self::server(provider, discovery.models))
    }

    fn server(provider: Provider, mut models: Vec<ModelInfo>) -> Self {
        // Ollama reports completion support directly. Compatible servers
        // often return IDs alone, which remain available for manual selection.
        if provider == Provider::Ollama {
            models.retain(|model| model.support(Capability::TextGeneration).is_supported());
        }
        Self {
            server: Some((provider, models)),
            ..Self::default()
        }
    }

    pub fn sole_text_model(&self) -> Option<&str> {
        let (provider, models) = self.server.as_ref()?;
        if !provider.has_local_model_discovery() {
            return None;
        }
        let mut supported = models
            .iter()
            .filter(|model| model.support(Capability::TextGeneration).is_supported());
        let only = supported.next()?;
        supported.next().is_none().then_some(&only.id)
    }

    async fn cloud(
        providers: Vec<Provider>,
        load: Load,
        image_account: Option<(&ConnectionStore, ConnectionId)>,
    ) -> ai::Result<Self> {
        let account = image_account.filter(|_| load == Load::Force);
        let catalogue = match load.catalogue().await {
            Ok(data) => data,
            Err(error) if account.is_some() => {
                // A failed public refresh shouldn't block a saved account if
                // the same gap is present in the last successful catalogue.
                let cached = CloudCatalogue::cached().await;
                if cached.models(Provider::OpenAi).any(ai::is_image_suggestion) {
                    return Err(error);
                }
                cached
            }
            Err(error) => return Err(error),
        };
        let account_images = if let Some((store, id)) = account {
            Client::new()?
                .openai_image_suggestions(store, id, &catalogue)
                .await?
        } else {
            Vec::new()
        };
        Ok(Self {
            catalogue: Some(catalogue),
            providers,
            account_images,
            ..Self::default()
        })
    }

    pub async fn for_form(
        kind: Kind,
        provider: Provider,
        id: Option<ConnectionId>,
        load: Load,
    ) -> ai::Result<Self> {
        if provider.configurable_endpoint() {
            if let (Load::Force, Some(id)) = (load, id) {
                let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
                return Self::from_server(&store, id).await;
            }
            return Ok(Self::default());
        }
        if !cfg!(test)
            && kind == Kind::Image
            && provider == Provider::OpenAi
            && let (Load::Force, Some(id)) = (load, id)
        {
            let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
            return Self::cloud(vec![provider], load, Some((&store, id))).await;
        }
        Self::cloud(vec![provider], load, None).await
    }

    async fn from_server(store: &ConnectionStore, id: ConnectionId) -> ai::Result<Self> {
        let connection = store.get(id)?;
        let provider = connection.provider;
        let models = Client::new()?
            .list_models(
                store,
                id,
                provider.has_local_model_discovery(),
                &CancellationToken::new(),
            )
            .await?
            .models;
        let mut choices = Self::server(provider, models);
        choices.default_id.clone_from(&connection.text_model);
        Ok(choices)
    }

    pub async fn load(kind: Kind, target: &ConnectionTarget, load: Load) -> ai::Result<Self> {
        // Only an explicit refresh may send credentials to a saved server.
        let server = uses_server(target);
        if kind == Kind::Image && server {
            return Ok(Self::default());
        }
        if server && load == Load::Force {
            let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
            let id = store.resolve_for(target, Capability::TextGeneration)?.id;
            return Self::from_server(&store, id).await;
        }
        // A saved default is a label, never a prerequisite for browsing.
        let store = if cfg!(test) {
            None
        } else {
            ConnectionStore::open(UnlockPolicy::NonInteractive)
                .await
                .ok()
        };
        let resolved = store.as_ref().and_then(|store| {
            kind.resolve(store, target)
                .ok()
                .map(|connection| (store, connection))
        });
        let mut choices = if server {
            Self::default()
        } else {
            let providers = Provider::iter()
                .filter(|provider| {
                    !provider.configurable_endpoint()
                        && kind.supports(*provider)
                        && match target {
                            ConnectionTarget::Provider(account) => account.provider == *provider,
                            ConnectionTarget::Automatic { .. } => true,
                        }
                })
                .collect();
            let account = resolved
                .filter(|(_, connection)| {
                    kind == Kind::Image && connection.provider == Provider::OpenAi
                })
                .map(|(store, connection)| (store, connection.id));
            Self::cloud(providers, load, account).await?
        };
        if let Some((_, connection)) = resolved {
            choices.default_id.clone_from(match kind {
                Kind::Text => &connection.text_model,
                Kind::Image => &connection.image_model,
            });
        }
        Ok(choices)
    }

    pub fn server_provider(&self) -> Option<Provider> {
        self.server.as_ref().map(|(provider, _)| *provider)
    }

    pub fn fresh(&self) -> bool {
        self.catalogue.as_ref().is_none_or(CloudCatalogue::is_fresh)
    }

    pub fn models(&self) -> impl Iterator<Item = (Provider, &ModelSpec)> {
        self.catalogue
            .iter()
            .flat_map(|catalogue| {
                self.providers.iter().flat_map(move |&provider| {
                    catalogue.models(provider).map(move |spec| (provider, spec))
                })
            })
            .chain(
                self.account_images
                    .iter()
                    .map(|spec| (Provider::OpenAi, spec)),
            )
    }
}

#[cfg(test)]
mod tests {
    use ai::{ConnectionRef, ConnectionSelection};
    use futures::executor::block_on;

    use super::{Kind, *};

    #[test]
    fn account_images_appear_in_both_image_pickers_and_stay_out_of_text() {
        use gpui_kit::component::searchable_list::SearchableListItem as _;

        use crate::{model_picker::Choice, translations::Translations};

        let tr = Translations::load(Some("en-US")).unwrap();
        let catalogue = CloudCatalogue::bundled();
        let mut spec = catalogue
            .models(Provider::OpenAi)
            .find(|m| ai::is_image_suggestion(m))
            .unwrap()
            .clone();
        spec.id = "gpt-image-new".into();
        let choices = Choices {
            account_images: vec![spec],
            providers: vec![Provider::XAi],
            catalogue: Some(catalogue),
            ..Choices::default()
        };
        for groups in [
            choices.action_groups(Kind::Image, &tr),
            choices.groups(Kind::Image, tr.text("editor-ai-no-model"), &tr),
        ] {
            let rows = &groups[0].items;
            assert!(
                rows.iter()
                    .any(|row| row.value()
                        == &Choice::Model(Provider::OpenAi, "gpt-image-new".into()))
            );
            assert!(
                rows.iter()
                    .any(|row| matches!(row.value(), Choice::Model(Provider::XAi, _)))
            );
        }
        let text = choices.action_groups(Kind::Text, &tr);
        assert!(
            text.iter()
                .flat_map(|group| &group.items)
                .all(|row| !row.matches("gpt-image-new"))
        );
    }

    #[test]
    fn server_lists_keep_their_own_ids_and_do_not_inherit_public_prices() {
        use ai::CapabilitySupport;
        use gpui_kit::component::searchable_list::SearchableListItem as _;

        use crate::translations::Translations;

        let tr = Translations::load(Some("en-US")).unwrap();
        for provider in [
            Provider::OpenAiCompatible,
            Provider::Ollama,
            Provider::LmStudio,
            Provider::LlamaCpp,
        ] {
            let target = ConnectionTarget::Provider(ConnectionRef {
                provider,
                selection: ConnectionSelection::Any,
            });
            assert!(uses_server(&target));
            let choices = block_on(Choices::load(Kind::Text, &target, Load::Cached)).unwrap();
            assert!(choices.fresh());
            assert!(choices.models().next().is_none());
            let mut model = ModelInfo::new("gpt-4o-mini".into());
            model
                .capabilities
                .insert(Capability::TextGeneration, CapabilitySupport::Supported);
            let mut other = ModelInfo::new("embedding".into());
            other
                .capabilities
                .insert(Capability::TextGeneration, CapabilitySupport::Unsupported);
            let models = vec![model, other, ModelInfo::new("unknown".into())];
            let choices = Choices::server(provider, models);
            assert_eq!(
                choices.sole_text_model(),
                provider
                    .has_local_model_discovery()
                    .then_some("gpt-4o-mini")
            );
            let groups = choices.action_groups(Kind::Text, &tr);
            if provider == Provider::Ollama {
                assert_eq!(groups[0].title, "Installed models");
            } else if provider.has_local_model_discovery() {
                assert_eq!(groups[0].title, "Available models");
                assert!(groups[0].items[3].matches("unknown"));
                assert!(groups[0].items[3].matches("Text support unverified"));
            }
            let rows = &groups[0].items;
            assert_eq!(rows.len(), if provider == Provider::Ollama { 3 } else { 4 });
            assert!(rows[2].matches("gpt-4o-mini"));
            assert!(!rows[2].matches("$"));
        }
    }

    #[test]
    fn local_discovery_only_suggests_one_confirmed_model() {
        for provider in [Provider::Ollama, Provider::LmStudio, Provider::LlamaCpp] {
            let models = Choices::server(provider, vec![ModelInfo::new("unknown".into())]);
            assert!(models.sole_text_model().is_none());
            let models = Choices::server(
                provider,
                ["a", "b"]
                    .map(|id| {
                        let mut model = ModelInfo::new(id.into());
                        model
                            .capabilities
                            .insert(Capability::TextGeneration, ai::CapabilitySupport::Supported);
                        model
                    })
                    .into(),
            );
            assert!(models.sole_text_model().is_none());
        }
    }

    #[test]
    fn public_models_follow_the_script_target_without_a_saved_account() {
        let load = |target| {
            block_on(Choices::load(Kind::Text, &target, Load::Cached))
                .unwrap()
                .models()
                .map(|(provider, _)| provider)
                .collect::<Vec<_>>()
        };
        let models = load(ConnectionTarget::Provider(ConnectionRef {
            provider: Provider::Gemini,
            selection: ConnectionSelection::Named("Missing".into()),
        }));
        assert!(!models.is_empty());
        assert!(models.iter().all(|provider| *provider == Provider::Gemini));
        let models = load(ConnectionTarget::Automatic {
            connection: ConnectionScope::Cloud,
        });
        for provider in Provider::iter().filter(|provider| !provider.configurable_endpoint()) {
            assert!(models.contains(&provider), "{provider:?}");
        }
        let local = ConnectionTarget::Automatic {
            connection: ConnectionScope::Local,
        };
        assert!(uses_server(&local));
        assert!(load(local).is_empty());
    }
}

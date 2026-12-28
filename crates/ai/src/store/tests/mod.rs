use std::{collections::HashMap, sync::Arc};

use parking_lot::Mutex;
use serde_json::json;
use tempfile::TempDir;
use wiremock::{MockServer, ResponseTemplate};

use super::*;
use crate::{Capability::*, CapabilitySupport::*, Client, Url};

mod discovery;
mod generation;
mod image;
mod streaming;

fn response(body: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

// Only unit tests can substitute the fixed cloud origins. Configurable
// providers go through the same URL validation and joining as real servers.
async fn setup(
    fixture: &Fixture,
    server: &MockServer,
    provider: Provider,
) -> (ConnectionStore, ConnectionId, Client) {
    let mut store = fixture.open().await;
    let mut client = Client::new().expect("client");
    let mut request = create(provider, "Example");
    if provider.configurable_endpoint() {
        let mut endpoint = url(&server.uri());
        if let Some(default) = provider.default_endpoint() {
            endpoint.set_path(url(default).path());
        }
        request.endpoint = Some(endpoint);
    } else {
        client.test_base = Some(url(&server.uri()));
    }
    let id = store.create(request).await.expect("create");
    (store, id, client)
}

#[derive(Default)]
struct State {
    values: HashMap<SecretId, (String, String)>,
    unavailable: Option<secrets::Error>,
    fail_delete: bool,
}

#[derive(Clone, Default)]
pub(super) struct Memory(Arc<Mutex<State>>);

impl Memory {
    pub(super) fn get(&self, id: SecretId) -> secrets::Result<Option<Secret>> {
        let state = self.0.lock();
        if let Some(error) = state.unavailable {
            return Err(error);
        }
        Ok(state
            .values
            .get(&id)
            .map(|(_, key)| Secret::new(key.clone())))
    }

    pub(super) fn set(&self, id: SecretId, label: &str, value: &Secret) -> secrets::Result<()> {
        let mut state = self.0.lock();
        if let Some(error) = state.unavailable {
            return Err(error);
        }
        state
            .values
            .insert(id, (label.to_owned(), value.expose().to_owned()));
        Ok(())
    }

    pub(super) fn delete(&self, id: SecretId) -> secrets::Result<()> {
        let mut state = self.0.lock();
        if state.fail_delete {
            return Err(secrets::Error::Locked);
        }
        state.values.remove(&id);
        Ok(())
    }
}

struct Fixture {
    directory: TempDir,
    memory: Memory,
}

impl Fixture {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().expect("settings directory"),
            memory: Memory::default(),
        }
    }

    async fn open(&self) -> ConnectionStore {
        ConnectionStore::load(
            Store::new(self.directory.path().to_owned(), FILENAME),
            Vault::Memory(self.memory.clone()),
        )
        .await
        .expect("open store")
    }
}

fn create(provider: Provider, name: &str) -> CreateConnection {
    CreateConnection {
        text_model: None,
        image_model: None,
        name: name.to_owned(),
        provider,
        endpoint: None,
        credential: provider.requires_api_key().then(|| key("original-api-key")),
    }
}

fn key(value: &str) -> Secret {
    Secret::new(value.to_owned())
}

fn update(name: &str, credential: CredentialUpdate) -> UpdateConnection {
    UpdateConnection {
        text_model: crate::ModelUpdate::Keep,
        image_model: crate::ModelUpdate::Keep,
        name: name.to_owned(),
        endpoint: None,
        credential,
    }
}

fn any(provider: Provider) -> ConnectionRef {
    ConnectionRef {
        provider,
        selection: ConnectionSelection::Any,
    }
}

fn url(input: &str) -> Url {
    Url::parse(input).expect("test URL")
}

#[test]
fn providers_and_portable_references() {
    let cases = [
        (Provider::OpenAi, "openai", [Supported; 6]),
        (
            Provider::Anthropic,
            "anthropic",
            [
                Supported,
                Unsupported,
                Supported,
                Unsupported,
                Unsupported,
                Unsupported,
            ],
        ),
        (Provider::Gemini, "gemini", [Supported; 6]),
        (
            Provider::Groq,
            "groq",
            [Supported, Unknown, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::DeepSeek,
            "deepseek",
            [Supported, Unknown, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::XAi,
            "xai",
            [Supported, Supported, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::Mistral,
            "mistral",
            [Supported, Unknown, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::OpenRouter,
            "openrouter",
            [Supported, Unknown, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::OpenAiCompatible,
            "openai-compatible",
            [Unknown; 6],
        ),
        (
            Provider::Ollama,
            "ollama",
            [
                Supported,
                Unknown,
                Supported,
                Unsupported,
                Unsupported,
                Supported,
            ],
        ),
        (
            Provider::LmStudio,
            "lmstudio",
            [Supported, Unknown, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::LlamaCpp,
            "llamacpp",
            [Supported, Unknown, Unknown, Unknown, Unknown, Unknown],
        ),
        (
            Provider::ComfyUi,
            "comfyui",
            [
                Unsupported,
                Supported,
                Unsupported,
                Unsupported,
                Unsupported,
                Unsupported,
            ],
        ),
    ];
    assert!(Provider::iter().eq(cases.iter().map(|(provider, _, _)| *provider)));
    for (provider, id, hints) in cases {
        assert_eq!(provider.id(), id);
        assert_eq!(id.parse::<Provider>().expect("provider ID"), provider);
        assert!(Capability::iter().map(|c| provider.capability(c)).eq(hints));
        assert_eq!(
            json!(any(provider)),
            json!({"provider":id, "connection":"any"})
        );
        assert_eq!(
            serde_json::from_value::<ConnectionRef>(json!({"provider":id})).expect("implicit any"),
            any(provider)
        );
    }
    let named = ConnectionRef {
        provider: Provider::Anthropic,
        selection: ConnectionSelection::Named("Work".to_owned()),
    };
    let expected = json!({"provider":"anthropic","connection":{"named":"Work"}});
    assert_eq!(json!(named), expected);
    assert_eq!(
        serde_json::from_value::<ConnectionRef>(expected).expect("named"),
        named
    );
    assert!(
        serde_json::from_value::<ConnectionRef>(
            json!({"provider":"openai","endpoint":"https://example.org"})
        )
        .is_err()
    );
}

#[tokio::test]
async fn names_and_defaults_are_provider_specific() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let provider = Provider::Anthropic;
    let default = any(provider);
    assert!(matches!(
        store.resolve(&default),
        Err(Error::MissingConnection)
    ));
    let first = store
        .create(create(provider, "  Work  "))
        .await
        .expect("first");
    assert_eq!(store.get(first).expect("trimmed").name, "Work");
    assert!(matches!(
        store.create(create(provider, "work")).await,
        Err(Error::DuplicateName)
    ));
    assert!(matches!(
        store.create(create(provider, " ")).await,
        Err(Error::EmptyName)
    ));
    let other = store
        .create(create(Provider::Gemini, "work"))
        .await
        .expect("different provider");
    let second = store
        .create(create(provider, "Personal"))
        .await
        .expect("second");
    let third = store
        .create(create(provider, "Another"))
        .await
        .expect("third");
    assert_eq!(store.resolve(&default).expect("default").id, first);
    let named = ConnectionRef {
        provider,
        selection: ConnectionSelection::Named("WORK".to_owned()),
    };
    assert_eq!(store.resolve(&named).expect("named").id, first);
    store.set_default(second).await.expect("switch");
    assert!(matches!(
        store.delete(second, None).await,
        Err(Error::ReplacementRequired)
    ));
    assert!(matches!(
        store.delete(second, Some(other)).await,
        Err(Error::InvalidDefault)
    ));
    store
        .delete(second, Some(first))
        .await
        .expect("replaced default");
    store
        .update(first, update("Office", CredentialUpdate::Keep))
        .await
        .expect("rename");
    assert!(matches!(
        store.resolve(&named),
        Err(Error::MissingConnection)
    ));
    assert_eq!(fixture.open().await.default_id(provider), Some(first));
    store
        .delete(first, None)
        .await
        .expect("promote sole remaining");
    assert_eq!(store.default_id(provider), Some(third));
    store.delete(third, None).await.expect("delete last");
    assert_eq!(store.default_id(provider), None);
    assert_eq!(store.default_id(Provider::Gemini), Some(other));
    assert_eq!(fixture.memory.0.lock().values.len(), 1);
}

#[tokio::test]
async fn metadata_needs_no_keyring_and_secrets_stay_out_of_settings() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let id = store
        .create(create(Provider::OpenAi, "Account"))
        .await
        .expect("create");
    let original = store.get(id).expect("connection").secret_id.expect("key");
    let path = store.file.path();
    let contents = fs::read_to_string(path).await.expect("read settings");
    assert!(!contents.contains("original-api-key"));
    assert!(!format!("{:?}", store.list()).contains("original-api-key"));
    assert!(!json!(store.list()).to_string().contains("original-api-key"));
    fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
    let mut reader = fixture.open().await;
    assert_eq!(
        reader.resolve(&any(Provider::OpenAi)).expect("resolve").id,
        id
    );
    reader
        .update(id, update("New name", CredentialUpdate::Keep))
        .await
        .expect("rename");
    assert_eq!(
        reader.get(id).expect("connection").secret_id,
        Some(original)
    );
    assert!(matches!(
        reader.credentials(id).await,
        Err(Error::Secret(secrets::Error::Locked))
    ));
    fixture.memory.0.lock().unavailable = Some(secrets::Error::Unavailable);
    let local = reader
        .create(create(Provider::Ollama, "Offline"))
        .await
        .expect("offline");
    assert!(reader.credentials(local).await.expect("no key").is_none());
    assert!(matches!(
        reader.create(create(Provider::Gemini, "Cloud")).await,
        Err(Error::Secret(secrets::Error::Unavailable))
    ));
    assert_eq!(fixture.open().await.list().len(), 2);
    fixture.memory.0.lock().unavailable = None;
    reader
        .update(
            id,
            update("New name", CredentialUpdate::Replace(key("rotated"))),
        )
        .await
        .expect("rotate");
    let next = reader.get(id).expect("connection").secret_id.expect("key");
    assert_ne!(original, next);
    assert_eq!(fixture.memory.0.lock().values[&next].0, "OpenAI — New name");
    assert!(!fixture.memory.0.lock().values.contains_key(&original));
    assert_eq!(
        reader
            .credentials(id)
            .await
            .expect("read")
            .expect("present")
            .expose(),
        "rotated"
    );
    fixture.memory.0.lock().values.clear();
    assert!(matches!(
        reader.credentials(id).await,
        Err(Error::MissingCredential)
    ));
}

#[tokio::test]
async fn endpoint_and_authentication_validation() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    for provider in [Provider::OpenAi, Provider::Anthropic, Provider::Gemini] {
        let mut request = create(provider, "Cloud");
        request.credential = None;
        assert!(matches!(
            store.create(request).await,
            Err(Error::KeyRequired)
        ));
        let mut request = create(provider, "Cloud");
        request.endpoint = Some(url("https://proxy.example"));
        assert!(matches!(
            store.create(request).await,
            Err(Error::FixedEndpoint)
        ));
    }
    let provider = Provider::OpenAiCompatible;
    assert!(matches!(
        store.create(create(provider, "Local")).await,
        Err(Error::InvalidEndpoint)
    ));
    for endpoint in [
        "file:///tmp",
        "ftp://server",
        "https://user:pass@server",
        "http://host/q?key",
        "https://host/#frag",
    ] {
        let mut request = create(provider, "invalid");
        request.endpoint = Some(url(endpoint));
        assert!(matches!(
            store.create(request).await,
            Err(Error::InvalidEndpoint)
        ));
    }
    for endpoint in ["http://localhost.example", "http://192.168.1.1"] {
        let mut request = create(provider, "remote");
        request.endpoint = Some(url(endpoint));
        request.credential = Some(key("remote"));
        assert!(matches!(
            store.create(request).await,
            Err(Error::InsecureEndpoint)
        ));
    }
    assert!(fixture.memory.0.lock().values.is_empty());
    let mut local = create(Provider::Ollama, "local");
    local.credential = Some(key("  "));
    assert!(matches!(store.create(local).await, Err(Error::KeyRequired)));
    for endpoint in [
        "http://localhost:1234/v1",
        "http://127.0.0.1",
        "http://[::1]",
    ] {
        let mut request = create(provider, endpoint);
        request.endpoint = Some(url(endpoint));
        request.credential = Some(key("original"));
        let id = store.create(request).await.expect("local endpoint");
        let mut edit = update(endpoint, CredentialUpdate::Keep);
        edit.endpoint = Some(url("https://another.example"));
        assert!(matches!(
            store.update(id, edit).await,
            Err(Error::EndpointChanged)
        ));
        let mut edit = update(endpoint, CredentialUpdate::Remove);
        edit.endpoint = Some(url("http://server.local"));
        store.update(id, edit).await.expect("remove and change");
        assert!(store.credentials(id).await.expect("removed").is_none());
    }
    assert!(fixture.memory.0.lock().values.is_empty());
}

#[tokio::test]
async fn concurrent_writers_merge_and_reload() {
    let fixture = Fixture::new();
    let mut first = fixture.open().await;
    let mut second = fixture.open().await;
    let (a, b) = tokio::join!(
        first.create(create(Provider::Ollama, "A")),
        second.create(create(Provider::ComfyUi, "B"))
    );
    first.reload().await.expect("reload");
    assert_eq!(first.list().len(), 2);
    assert_eq!(
        first
            .get(a.expect("a"))
            .expect("A")
            .effective_endpoint()
            .expect("url")
            .port(),
        Some(11434)
    );
    assert_eq!(
        first
            .get(b.expect("b"))
            .expect("B")
            .effective_endpoint()
            .expect("url")
            .port(),
        Some(8188)
    );
}

#[tokio::test]
async fn malformed_files_are_never_overwritten() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let id = store
        .create(create(Provider::Gemini, "A"))
        .await
        .expect("first");
    let mut invalid = store.settings.clone();
    invalid.defaults.insert(Provider::Ollama, id);
    assert!(matches!(invalid.validate(), Err(Error::InvalidDefault)));
    invalid.connections.push(invalid.connections[0].clone());
    assert!(matches!(invalid.validate(), Err(Error::DuplicateId)));
    let path = store.file.path();
    let contents = "broken = [original-api-key";
    fs::write(&path, contents).await.expect("malformed file");
    let error = store.delete(id, None).await.expect_err("cannot load");
    assert!(!format!("{error} {error:?}").contains("original-api-key"));
    assert_eq!(fs::read_to_string(&path).await.expect("original"), contents);
    assert!(store.get(id).is_ok());
    fs::remove_file(path).await.expect("remove test settings");
    store.reload().await.expect("reload empty");
    assert!(store.list().is_empty());
}

#[tokio::test]
async fn failed_save_rolls_back_but_failed_cleanup_preserves_commit() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let id = store
        .create(create(Provider::Gemini, "A"))
        .await
        .expect("first");
    let old = store.get(id).expect("first").secret_id.expect("key");
    let temp = fixture.directory.path().join("ai-connections.toml.tmp");
    fs::create_dir(&temp).await.expect("block temporary file");
    let rotate = || update("B", CredentialUpdate::Replace(key("replacement")));
    assert!(matches!(store.update(id, rotate()).await, Err(Error::Save)));
    assert_eq!(fixture.memory.0.lock().values.len(), 1);
    assert_eq!(
        fixture.open().await.get(id).expect("unchanged").secret_id,
        Some(old)
    );
    fixture.memory.0.lock().fail_delete = true;
    assert!(matches!(
        store.update(id, rotate()).await,
        Err(Error::Rollback { .. })
    ));
    fs::remove_dir(&temp).await.expect("unblock save");
    assert!(
        matches!(store.update(id, rotate()).await, Err(Error::Cleanup { id, .. }) if id == old)
    );
    let reader = fixture.open().await;
    assert_eq!(reader.get(id).expect("updated").name, "B");
    assert_eq!(
        reader
            .credentials(id)
            .await
            .expect("key")
            .expect("present")
            .expose(),
        "replacement"
    );
    assert!(matches!(
        store.delete(id, None).await,
        Err(Error::Cleanup { .. })
    ));
    assert!(fixture.open().await.list().is_empty());
}

#[tokio::test]
async fn deleting_the_last_connection_omits_empty_collections() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let id = store
        .create(create(Provider::Ollama, "Local"))
        .await
        .expect("create connection");
    store.delete(id, None).await.expect("delete connection");

    let contents = fs::read_to_string(store.file.path())
        .await
        .expect("read settings");
    assert!(contents.trim().is_empty(), "{contents}");
    assert!(fixture.open().await.list().is_empty());
}

#[tokio::test]
async fn implicit_default_is_saved_and_shared_key_ids_are_rejected() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let id = store
        .create(create(Provider::OpenAi, "Account"))
        .await
        .expect("create");
    let mut settings = store.settings.clone();
    settings.defaults.clear();
    store
        .file
        .replace(settings.clone())
        .await
        .expect("handwritten settings");
    store.reload().await.expect("infer default");
    assert_eq!(store.default_id(Provider::OpenAi), Some(id));
    store
        .create(create(Provider::Ollama, "Local"))
        .await
        .expect("save");
    let contents = fs::read_to_string(store.file.path())
        .await
        .expect("read TOML");
    assert!(contents.contains("openai = "));
    let mut duplicate = settings.connections[0].clone();
    duplicate.id = ConnectionId(Uuid::new_v4());
    duplicate.name = "Other".to_owned();
    settings.connections.push(duplicate);
    assert!(matches!(settings.validate(), Err(Error::DuplicateId)));
    settings.connections[1].secret_id = Some(SecretId::new());
    assert!(matches!(settings.validate(), Err(Error::InvalidDefault)));
}

#[tokio::test]
async fn changing_servers_requires_new_credentials_and_cloud_keys_cannot_be_removed() {
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let cloud = store
        .create(create(Provider::Gemini, "Cloud"))
        .await
        .expect("create");
    assert!(matches!(
        store
            .update(cloud, update("Cloud", CredentialUpdate::Remove))
            .await,
        Err(Error::KeyRequired)
    ));
    let mut request = create(Provider::ComfyUi, "Images");
    request.credential = Some(key("previous"));
    let local = store.create(request).await.expect("local");
    let mut edit = update("Remote", CredentialUpdate::Replace(key("different")));
    edit.endpoint = Some(url("https://images.example.com/"));
    store.update(local, edit).await.expect("replace");
    let reader = fixture.open().await;
    assert_eq!(
        reader
            .credentials(local)
            .await
            .expect("credentials")
            .expect("present")
            .expose(),
        "different"
    );
    assert_eq!(
        reader
            .get(local)
            .expect("saved")
            .effective_endpoint()
            .expect("url"),
        url("https://images.example.com/")
    );
    assert_eq!(fixture.memory.0.lock().values.len(), 2);
}

fn automatic(scope: ConnectionScope) -> ConnectionTarget {
    ConnectionTarget::Automatic { connection: scope }
}

#[test]
fn automatic_targets_keep_provider_references_unambiguous() {
    let values = ["any", "local", "cloud"];
    assert_eq!(ConnectionScope::iter().len(), values.len());
    for (scope, value) in ConnectionScope::iter().zip(values) {
        let wire = json!({"connection":value});
        assert_eq!(json!(automatic(scope)), wire);
        assert_eq!(
            serde_json::from_value::<ConnectionTarget>(wire).expect("automatic"),
            automatic(scope)
        );
    }
    let reference = any(Provider::Gemini);
    let wire = json!(reference);
    assert_eq!(
        serde_json::from_value::<ConnectionTarget>(wire).expect("provider"),
        ConnectionTarget::Provider(reference)
    );
    for (wire, expected) in [
        (
            json!({"provider":"gemini", "future":true}),
            ConnectionTarget::Provider(any(Provider::Gemini)),
        ),
        (
            json!({"connection":"local", "future":true}),
            automatic(ConnectionScope::Local),
        ),
        (
            json!({"provider":"gemini","connection":{"named":"Work"},"future":1}),
            ConnectionTarget::Provider(ConnectionRef {
                provider: Provider::Gemini,
                selection: ConnectionSelection::Named("Work".to_owned()),
            }),
        ),
    ] {
        assert_eq!(
            serde_json::from_value::<ConnectionTarget>(wire).expect("extended target"),
            expected
        );
    }
    for invalid in [
        json!({"provider":"openai","connection":"local"}),
        json!({"provider":null,"connection":"any"}),
        json!({"provider":"openai","connection":null}),
        json!({"provider":"openai","connection":"any","endpoint":"https://example.com"}),
        json!({"connection":"local","endpoint":"https://example.com"}),
        json!({"provider":"invalid","connection":"any"}),
        json!({"connection":{"named":"Work"}}),
        json!({}),
    ] {
        assert!(serde_json::from_value::<ConnectionTarget>(invalid).is_err());
    }
}

#[test]
fn locality_uses_the_configured_endpoint() {
    use crate::Locality::*;
    for (endpoint, locality) in [
        ("http://localhost:1234/v1", Local),
        ("http://127.10.0.1", Local),
        ("http://[::1]", Local),
        ("http://[::ffff:127.0.0.1]", Local),
        ("http://192.168.10.2", LocalNetwork),
        ("http://[fd00::1]", LocalNetwork),
        ("http://[fe80::1]", LocalNetwork),
        ("http://gpu.local", LocalNetwork),
        ("http://gpu.home.arpa", LocalNetwork),
        ("http://gpu", LocalNetwork),
        ("https://localhost.example.com", Cloud),
        ("https://openrouter.ai/api/v1", Cloud),
    ] {
        let connection = Connection {
            text_model: None,
            image_model: None,
            id: ConnectionId(Uuid::new_v4()),
            provider: Provider::OpenAiCompatible,
            name: "Compatible".to_owned(),
            endpoint: Some(url(endpoint)),
            secret_id: None,
        };
        assert_eq!(
            connection.locality().expect("valid URL"),
            locality,
            "{endpoint}"
        );
    }
}

#[tokio::test]
async fn local_text_presets_resolve_without_credentials() {
    for provider in [Provider::LmStudio, Provider::LlamaCpp] {
        let fixture = Fixture::new();
        let mut store = fixture.open().await;
        fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
        let id = store.create(create(provider, "Local")).await.unwrap();
        assert_eq!(store.default_id(provider), Some(id));
        let local = automatic(ConnectionScope::Local);
        assert_eq!(store.resolve_for(&local, TextGeneration).unwrap().id, id);
        let cloud = automatic(ConnectionScope::Cloud);
        assert!(matches!(
            store.resolve_for(&cloud, TextGeneration),
            Err(Error::MissingConnection)
        ));
    }
}

#[tokio::test]
async fn scopes_never_fall_back_or_access_the_keyring() {
    use ConnectionScope::*;
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let cloud = store
        .create(create(Provider::Gemini, "Cloud"))
        .await
        .expect("cloud");
    let mut lan = create(Provider::ComfyUi, "Home");
    lan.endpoint = Some(url("http://192.168.0.8:8188"));
    let lan = store.create(lan).await.expect("LAN");
    fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
    assert!(matches!(
        store.resolve_for(&automatic(Local), ImageGeneration),
        Err(Error::MissingConnection)
    ));
    assert!(matches!(
        store
            .set_capability_default(Local, ImageGeneration, Some(cloud))
            .await,
        Err(Error::InvalidCapabilityDefault)
    ));
    assert!(matches!(
        store
            .set_capability_default(Cloud, ImageGeneration, Some(lan))
            .await,
        Err(Error::InvalidCapabilityDefault)
    ));
    let images = store
        .create(create(Provider::ComfyUi, "Desktop"))
        .await
        .expect("local images");
    let text = store
        .create(create(Provider::Ollama, "Desktop"))
        .await
        .expect("local text");
    assert_eq!(store.default_id(Provider::ComfyUi), Some(lan));
    assert_eq!(
        store
            .resolve_for(&automatic(Local), ImageGeneration)
            .expect("local")
            .id,
        images
    );
    assert_eq!(
        store
            .resolve_for(&automatic(Local), TextGeneration)
            .expect("local")
            .id,
        text
    );
    assert_eq!(
        store
            .resolve_for(&automatic(Cloud), ImageGeneration)
            .expect("cloud")
            .id,
        cloud
    );
    assert!(matches!(
        store.resolve_for(&automatic(Any), TextGeneration),
        Err(Error::AmbiguousConnection)
    ));
    assert!(matches!(
        store.resolve_for(
            &ConnectionTarget::Provider(any(Provider::ComfyUi)),
            TextGeneration
        ),
        Err(Error::UnsupportedCapability)
    ));
    assert!(matches!(
        store
            .set_capability_default(Local, TextGeneration, Some(images))
            .await,
        Err(Error::InvalidCapabilityDefault)
    ));
    store
        .set_capability_default(Any, ImageGeneration, Some(lan))
        .await
        .expect("unrestricted");
    assert_eq!(
        store
            .resolve_for(&automatic(Any), ImageGeneration)
            .expect("LAN")
            .id,
        lan
    );
    store.delete(images, None).await.expect("delete local");
    assert!(matches!(
        store.resolve_for(&automatic(Local), ImageGeneration),
        Err(Error::MissingConnection)
    ));
}

#[tokio::test]
async fn capability_defaults_are_independent_persistent_and_cleared_on_delete() {
    use ConnectionScope::*;
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let a = store
        .create(create(Provider::OpenAi, "A"))
        .await
        .expect("A");
    let b = store
        .create(create(Provider::OpenAi, "B"))
        .await
        .expect("B");
    assert_eq!(
        store
            .resolve_for(&automatic(Cloud), TextGeneration)
            .expect("provider default")
            .id,
        a
    );
    let c = store
        .create(create(Provider::Anthropic, "C"))
        .await
        .expect("C");
    assert!(matches!(
        store.resolve_for(&automatic(Cloud), TextGeneration),
        Err(Error::AmbiguousConnection)
    ));
    store
        .set_capability_default(Cloud, TextGeneration, Some(c))
        .await
        .expect("Claude");
    store
        .set_capability_default(Cloud, ImageGeneration, Some(b))
        .await
        .expect("OpenAI");
    store
        .update(c, update("renamed", CredentialUpdate::Keep))
        .await
        .expect("rename");
    let mut reader = fixture.open().await;
    assert_eq!(
        reader
            .resolve_for(&automatic(Cloud), TextGeneration)
            .expect("text")
            .id,
        c
    );
    assert_eq!(
        reader
            .resolve_for(&automatic(Cloud), ImageGeneration)
            .expect("image")
            .id,
        b
    );
    assert_eq!(reader.default_id(Provider::OpenAi), Some(a));
    assert_eq!(reader.capability_default(Any, ImageGeneration), None);
    reader
        .set_capability_default(Cloud, ImageGeneration, None)
        .await
        .expect("clear");
    reader.delete(c, None).await.expect("delete");
    let reader = fixture.open().await;
    assert_eq!(reader.capability_default(Cloud, TextGeneration), None);
    assert_eq!(reader.capability_default(Cloud, ImageGeneration), None);
}

#[tokio::test]
async fn unknown_support_requires_opt_in_and_does_not_follow_endpoint_changes() {
    use ConnectionScope::*;
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let mut request = create(Provider::OpenAiCompatible, "LM Studio");
    request.endpoint = Some(url("http://localhost:1234/v1"));
    let id = store.create(request).await.expect("compatible");
    assert!(matches!(
        store.resolve_for(&automatic(Local), TextGeneration),
        Err(Error::MissingConnection)
    ));
    store
        .set_capability_default(Local, TextGeneration, Some(id))
        .await
        .expect("opt in");
    assert_eq!(
        store
            .resolve_for(&automatic(Local), TextGeneration)
            .expect("local")
            .id,
        id
    );
    let mut edit = update("Gateway", CredentialUpdate::Keep);
    edit.endpoint = Some(url("https://gateway.example/v1"));
    store.update(id, edit).await.expect("move to cloud");
    let reader = fixture.open().await;
    assert_eq!(reader.capability_default(Local, TextGeneration), None);
    assert!(matches!(
        reader.resolve_for(&automatic(Local), TextGeneration),
        Err(Error::MissingConnection)
    ));
}

#[tokio::test]
async fn disabling_ai_blocks_open_stores_and_preserves_connections() {
    let fixture = Fixture::new();
    let common = Store::<CommonSettings>::new(
        fixture.directory.path().to_owned(),
        CommonSettings::FILENAME,
    );
    fs::write(common.path(), "update_check = false")
        .await
        .expect("older settings");
    let mut store = fixture.open().await;
    let local = store
        .create(create(Provider::Ollama, "Local"))
        .await
        .expect("local");
    let cloud = store
        .create(create(Provider::Gemini, "Cloud"))
        .await
        .expect("cloud");
    common
        .with_mut(|s| s.ai_enabled = false)
        .await
        .expect("disable");

    let open = ConnectionStore::load(
        Store::new(fixture.directory.path().to_owned(), FILENAME),
        Vault::Memory(fixture.memory.clone()),
    )
    .await;
    assert!(matches!(open, Err(Error::Disabled)));
    assert!(matches!(store.reload().await, Err(Error::Disabled)));
    assert!(matches!(
        store.credentials(local).await,
        Err(Error::Disabled)
    ));
    assert!(matches!(
        store.credentials(cloud).await,
        Err(Error::Disabled)
    ));
    assert!(matches!(
        store.delete(cloud, None).await,
        Err(Error::Disabled)
    ));

    common
        .with_mut(|s| s.ai_enabled = true)
        .await
        .expect("enable");
    store.reload().await.expect("reload restored connections");
    assert!(store.credentials(local).await.expect("local").is_none());
    assert_eq!(
        store
            .credentials(cloud)
            .await
            .expect("cloud")
            .expect("key")
            .expose(),
        "original-api-key"
    );
    fs::write(common.path(), "ai_enabled = invalid")
        .await
        .expect("bad preference");
    assert!(matches!(
        store.credentials(cloud).await,
        Err(Error::LoadPreference)
    ));
}

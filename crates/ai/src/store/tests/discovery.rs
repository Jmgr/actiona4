use std::fs::write;

use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{body_json, header, method, path, query_param, query_param_is_missing},
};

use super::*;
use crate::{CloudCatalogue, ModelKind};

#[tokio::test]
async fn openai_image_suggestions_only_fill_a_public_catalogue_gap() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::OpenAi).await;
    let bundled = CloudCatalogue::bundled();
    assert!(
        client
            .openai_image_suggestions(&store, id, &bundled)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(server.received_requests().await.unwrap().is_empty());

    // A public refresh can deprecate the last image model in Rig's snapshot.
    let mut feed = json!({});
    for provider in [
        "openai",
        "google",
        "anthropic",
        "xai",
        "groq",
        "deepseek",
        "mistral",
        "openrouter",
    ] {
        feed[provider] = json!({"models":{"example":{"name":"Example"}}});
    }
    for model in bundled
        .models(Provider::OpenAi)
        .filter(|m| crate::is_image_suggestion(m))
    {
        feed["openai"]["models"][&model.id] = json!({"type":"image","status":"deprecated"});
    }
    let catalogue = CloudCatalogue::parse(&feed.to_string(), 1).unwrap();
    assert!(
        !catalogue
            .models(Provider::OpenAi)
            .any(crate::is_image_suggestion)
    );
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer original-api-key"))
        .respond_with(response(json!({"data":[
            {"id":"gpt-image-2"}, {"id":"gpt-image-2-2026-04-21"},
            {"id":"gpt-image-2.5-flare"}, {"id":"gpt-image-2.5-flare"},
            {"id":"gpt-image-future", "capabilities":{"image-generation":false}},
            {"id":"future", "name":"New generator", "capabilities":{"image-generation":true}},
            {"id":"gpt-4o-mini"}, {"id":"image-reader", "capabilities":["image-understanding"]}
        ]})))
        .expect(1)
        .mount(&server)
        .await;
    let models = client
        .openai_image_suggestions(&store, id, &catalogue)
        .await
        .unwrap();
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["future", "gpt-image-2.5-flare"]
    );
    assert_eq!(models[0].display_name, "New generator");
    assert!(models.iter().all(crate::is_image_suggestion));
    assert!(
        models
            .iter()
            .all(|model| crate::text_generation_support(model).is_unsupported())
    );
    assert!(
        !catalogue
            .models(Provider::OpenAi)
            .any(crate::is_image_suggestion)
    );
    let (other, other_id, other_client) = setup(&Fixture::new(), &server, Provider::Gemini).await;
    assert!(
        other_client
            .openai_image_suggestions(&other, other_id, &catalogue)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn openai_test_reads_only_first_page_and_list_follows_cursor() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::OpenAi).await;
    let cancel = CancellationToken::new();
    let request = || {
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("authorization", "Bearer original-api-key"))
    };
    request()
        .and(query_param_is_missing("after"))
        .respond_with(response(json!({
            "data": [{"id":"first", "extra":true}], "has_more":true, "last_id":"first"
        })))
        .expect(2)
        .mount(&server)
        .await;
    request()
        .and(query_param("after", "first"))
        .respond_with(response(json!({
            "data": [{"id":"second", "name":"Name", "display_name":"Display", "capabilities":["embeddings", "future-flag"]}], "has_more":false
        })))
        .expect(1)
        .mount(&server)
        .await;
    client
        .test_connection(&store, id, &cancel)
        .await
        .expect("test");
    assert_eq!(server.received_requests().await.expect("requests").len(), 1);
    let result = client
        .list_models(&store, id, false, &cancel)
        .await
        .expect("list");
    assert_eq!(result.models.len(), 2);
    assert_eq!(result.models[1].id, "second");
    assert_eq!(result.models[1].name(), Some("Display"));
    assert_eq!(result.models[1].support(Embeddings), Supported);
    assert!(
        result.models[0]
            .capabilities
            .values()
            .all(|v| v.is_unknown())
    );
}

#[tokio::test]
async fn catalogue_annotates_only_returned_models_and_respects_the_server() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::OpenAi).await;
    Mock::given(method("GET")).and(path("/v1/models"))
        .respond_with(response(json!({"data":[
            {"id":"gpt-4o-mini"},
            {"id":"gpt-4o-mini-2024-07-18", "name":"My snapshot", "capabilities":{"text-generation":false}},
            {"id":"text-embedding-3-small"},
            {"id":"gpt-image-2"},
            {"id":"future-model"}
        ]}))).expect(1).mount(&server).await;
    let models = client
        .list_models(&store, id, false, &CancellationToken::new())
        .await
        .unwrap()
        .models;
    assert_eq!(models.len(), 5);
    assert_eq!(models[0].capabilities[&TextGeneration], Unknown);
    assert_eq!(models[0].support(TextGeneration), Supported);
    assert_eq!(models[0].support(ImageUnderstanding), Supported);
    let meta = models[0].catalogue.as_ref().unwrap();
    assert!(meta.context_window.is_some() && meta.pricing.is_some());
    assert_eq!(models[1].name(), Some("My snapshot"));
    let meta = models[1].catalogue.as_ref().unwrap();
    assert!(meta.snapshot);
    assert!(!meta.capabilities.contains_key(&TextGeneration));
    assert_eq!(models[1].support(TextGeneration), Unsupported);
    assert_eq!(models[2].support(Embeddings), Supported);
    assert_eq!(models[3].support(ImageGeneration), Supported);
    for model in &models[2..4] {
        assert_eq!(model.support(TextGeneration), Unsupported);
    }
    assert!(models[4].catalogue.is_none());
    assert_eq!(models[4].support(TextGeneration), Unknown);
    let json = json!(models);
    assert_eq!(json[0]["capabilities"]["text-generation"], "unknown");
    assert_eq!(
        json[0]["catalogue"]["capabilities"]["text-generation"],
        "supported"
    );
    assert!(json[4].get("catalogue").is_none());
}

#[test]
fn catalogue_uses_vendor_namespaces_only_for_first_party_cloud_connections() {
    for (provider, id) in [
        (Provider::Gemini, "gemini-2.5-flash"),
        (Provider::Anthropic, "claude-sonnet-4-5"),
    ] {
        let mut model = crate::ModelInfo::new(id.into());
        CloudCatalogue::bundled().enrich(provider, &mut model);
        assert_eq!(model.support(TextGeneration), Supported, "{id}");
    }
    for provider in [
        Provider::OpenAiCompatible,
        Provider::LmStudio,
        Provider::LlamaCpp,
        Provider::Ollama,
        Provider::ComfyUi,
    ] {
        let mut model = crate::ModelInfo::new("gpt-4o-mini".into());
        CloudCatalogue::bundled().enrich(provider, &mut model);
        assert!(model.catalogue.is_none());
    }
}

#[tokio::test]
async fn anthropic_capability_flags_include_explicit_negative_information() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Anthropic).await;
    let request = || {
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("x-api-key", "original-api-key"))
            .and(header("anthropic-version", "2023-06-01"))
    };
    request().and(query_param_is_missing("after_id")).respond_with(response(json!({
        "data":[{"id":"a","display_name":"Example","created_at":"2026-01-01T00:00:00Z", "capabilities":{"image_input":{"supported":true}}}],
        "has_more":true, "last_id":"a"
    }))).expect(1).mount(&server).await;
    request().and(query_param("after_id","a")).respond_with(response(json!({
        "data":[{"id":"b","capabilities":{"image_input":{"supported":false}}}, {"id":"c","capabilities":null}]
    }))).expect(1).mount(&server).await;
    let models = client
        .list_models(&store, id, false, &CancellationToken::new())
        .await
        .expect("list")
        .models;
    assert_eq!(models[0].display_name.as_deref(), Some("Example"));
    assert_eq!(models[0].capabilities[&ImageUnderstanding], Supported);
    assert_eq!(models[1].capabilities[&ImageUnderstanding], Unsupported);
    assert_eq!(models[2].capabilities[&ImageUnderstanding], Unknown);
}

#[tokio::test]
async fn gemini_uses_header_and_opaque_tokens_and_does_not_infer_modalities() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Gemini).await;
    let request = || {
        Mock::given(method("GET"))
            .and(path("/v1beta/models"))
            .and(header("x-goog-api-key", "original-api-key"))
            .and(query_param_is_missing("key"))
    };
    request().and(query_param_is_missing("pageToken")).respond_with(response(json!({
        "models":[{"name":"models/example","displayName":"Example","supportedGenerationMethods":["generateContent"]}],
        "nextPageToken":"a+b/&="
    }))).expect(1).mount(&server).await;
    request()
        .and(query_param("pageToken", "a+b/&="))
        .respond_with(response(json!({
            "models":[{"name":"models/embedding","supportedGenerationMethods":["embedContent"]}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let models = client
        .list_models(&store, id, false, &CancellationToken::new())
        .await
        .expect("list")
        .models;
    assert_eq!(models[0].id, "example");
    assert_eq!(models[0].display_name.as_deref(), Some("Example"));
    assert_eq!(models[0].capabilities[&ImageGeneration], Unknown);
    assert_eq!(models[1].capabilities[&Embeddings], Supported);
}

#[tokio::test]
async fn configurable_urls_preserve_prefix_and_optional_authentication() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let client = Client::new().expect("client");
    let cancel = CancellationToken::new();
    for suffix in ["gateway/v1", "gateway/v1/"] {
        let mut request = create(Provider::OpenAiCompatible, suffix);
        request.endpoint = Some(url(&format!("{}/{suffix}", server.uri())));
        request.credential = Some(key("optional-fixture"));
        let id = store.create(request).await.expect("create");
        let mock = Mock::given(method("GET"))
            .and(path("/gateway/v1/models"))
            .and(header("authorization", "Bearer optional-fixture"))
            .respond_with(response(
                json!({"data":[{"id":"x","capabilities":{"image-generation":true,"new":true}}]}),
            ))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let result = client
            .list_models(&store, id, false, &cancel)
            .await
            .expect("list");
        assert_eq!(result.models[0].capabilities[&ImageGeneration], Supported);
        drop(mock);
    }
    let mut request = create(Provider::ComfyUi, "Images");
    request.endpoint = Some(url(&format!("{}/prefix", server.uri())));
    let id = store.create(request).await.expect("create");
    Mock::given(method("GET"))
        .and(path("/prefix/models/checkpoints"))
        .respond_with(response(json!(["folder/image.safetensors"])))
        .expect(1)
        .mount(&server)
        .await;
    let result = client
        .list_models(&store, id, true, &cancel)
        .await
        .expect("list");
    assert_eq!(result.models[0].kind, ModelKind::Checkpoint);
    assert_eq!(result.models[0].id, "folder/image.safetensors");
    assert_eq!(result.models[0].capabilities[&ImageGeneration], Unknown);
    let requests = server.received_requests().await.expect("requests");
    assert!(
        !requests
            .last()
            .expect("checkpoint list")
            .headers
            .contains_key("authorization")
    );
}

#[tokio::test]
async fn lm_studio_details_match_only_advertised_keys_and_instance_ids() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let store = fixture.open().await;
    let mut client = Client::new().unwrap();
    client.test_base = Some(url(&server.uri()));
    fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(response(json!({"data":[
            {"id":"org/model"}, {"id":"alias"}, {"id":"embed"}, {"id":"decision"}, {"id":"other"}
        ]})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/models"))
        .respond_with(response(json!({"models":[
            {"key":"org/model","type":"llm","loaded_instances":[{"id":"alias"}]},
            {"key":"embed","type":"embedding"}, {"key":"decision","type":"decision"},
            {"key":"extra","type":"llm"}
        ]})))
        .expect(1)
        .mount(&server)
        .await;
    let models = client
        .local_models(&store, Provider::LmStudio)
        .await
        .unwrap()
        .models;
    assert_eq!(models.len(), 5);
    assert_eq!(models[0].support(TextGeneration), Supported);
    assert_eq!(models[1].id, "alias");
    assert_eq!(models[1].support(TextGeneration), Supported);
    assert_eq!(models[2].support(TextGeneration), Unsupported);
    assert_eq!(models[2].support(Embeddings), Supported);
    assert_eq!(models[3].support(TextGeneration), Unsupported);
    assert_eq!(models[4].support(TextGeneration), Unknown);
    assert!(store.list().is_empty());
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|r| !r.headers.contains_key("authorization"))
    );
}

#[tokio::test]
async fn lm_studio_detail_lookup_is_optional_and_preserves_the_proxy_prefix() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let mut connection = create(Provider::LmStudio, "Proxy");
    connection.endpoint = Some(url(&format!("{}/proxy/v1/", server.uri())));
    connection.credential = Some(key("proxy-api-key"));
    let id = store.create(connection).await.unwrap();
    let client = Client::new().unwrap();
    let cancel = CancellationToken::new();
    let get = || Mock::given(method("GET")).and(header("authorization", "Bearer proxy-api-key"));
    get()
        .and(path("/proxy/v1/models"))
        .respond_with(response(json!({"data":[{"id":"visible"}]})))
        .expect(3)
        .mount(&server)
        .await;
    get()
        .and(path("/proxy/api/v1/models"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    client.test_connection(&store, id, &cancel).await.unwrap();
    client
        .list_models(&store, id, false, &cancel)
        .await
        .unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
    let list = client.list_models(&store, id, true, &cancel).await.unwrap();
    assert_eq!(list.models[0].id, "visible");
    assert_eq!(list.models[0].support(TextGeneration), Unknown);
}

#[tokio::test]
async fn llama_cpp_needs_explicit_text_support_even_for_a_single_text_modality() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let store = fixture.open().await;
    let mut client = Client::new().unwrap();
    client.test_base = Some(url(&server.uri()));
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(response(json!({"data":[
            {"id":"legacy"}, {"id":"fallback","architecture":{"output_modalities":["text"]}},
            {"id":"decision","architecture":{"output_modalities":["decisions"]}},
            {"id":"speech","architecture":{"output_modalities":["audio"]}},
            {"id":"chat","capabilities":{"text-generation":true}}
        ]})))
        .expect(1)
        .mount(&server)
        .await;
    let models = client
        .local_models(&store, Provider::LlamaCpp)
        .await
        .unwrap()
        .models;
    assert_eq!(
        models
            .iter()
            .map(|m| m.support(TextGeneration))
            .collect::<Vec<_>>(),
        [Unknown, Unknown, Unsupported, Unsupported, Supported]
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn only_enabled_local_presets_are_probed_and_empty_lists_need_no_details() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let store = fixture.open().await;
    let mut client = Client::new().unwrap();
    client.test_base = Some(url(&server.uri()));
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(response(json!({"data":[]})))
        .expect(2)
        .mount(&server)
        .await;
    for provider in [
        Provider::OpenAi,
        Provider::OpenAiCompatible,
        Provider::ComfyUi,
    ] {
        assert!(matches!(
            client.local_models(&store, provider).await,
            Err(Error::InvalidEndpoint)
        ));
    }
    for provider in [Provider::LmStudio, Provider::LlamaCpp] {
        assert!(
            client
                .local_models(&store, provider)
                .await
                .unwrap()
                .models
                .is_empty()
        );
    }
    write(
        fixture.directory.path().join(CommonSettings::FILENAME),
        "ai_enabled = false",
    )
    .unwrap();
    for provider in [Provider::LmStudio, Provider::LlamaCpp, Provider::Ollama] {
        assert!(matches!(
            client.local_models(&store, provider).await,
            Err(Error::Disabled)
        ));
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn installed_ollama_models_need_no_saved_account_or_key() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let store = fixture.open().await;
    let mut client = Client::new().unwrap();
    client.test_base = Some(url(&server.uri()));
    fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(response(
            json!({"models":[{"model":"local:small"},{"model":"embed"}]}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    for (model, capability) in [("local:small", "completion"), ("embed", "embedding")] {
        Mock::given(method("POST"))
            .and(path("/api/show"))
            .and(body_json(json!({"model":model})))
            .respond_with(response(json!({"capabilities":[capability]})))
            .expect(1)
            .mount(&server)
            .await;
    }
    let result = client.local_models(&store, Provider::Ollama).await.unwrap();
    assert!(result.models[0].support(TextGeneration).is_supported());
    assert!(!result.models[1].support(TextGeneration).is_supported());
    assert!(store.list().is_empty());
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        requests
            .iter()
            .all(|request| !request.headers.contains_key("authorization"))
    );
}

#[tokio::test]
async fn ollama_details_are_optional_and_independent() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Ollama).await;
    let cancel = CancellationToken::new();
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(response(
            json!({"models":[{"name":"one:latest","model":"one:latest"},{"model":"two"}]}),
        ))
        .expect(2)
        .mount(&server)
        .await;
    let basic = client
        .list_models(&store, id, false, &cancel)
        .await
        .expect("basic list");
    assert!(basic.warnings.is_empty());
    assert_eq!(basic.models[0].capabilities[&TextGeneration], Unknown);
    assert_eq!(server.received_requests().await.expect("requests").len(), 1);
    let show = || Mock::given(method("POST")).and(path("/api/show"));
    show()
        .and(body_json(json!({"model":"one:latest"})))
        .respond_with(response(json!({
            "capabilities":["vision","completion","embedding","unknown"]
        })))
        .expect(1)
        .mount(&server)
        .await;
    show()
        .and(body_json(json!({"model":"two"})))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    let result = client
        .list_models(&store, id, true, &cancel)
        .await
        .expect("detailed list");
    assert_eq!(result.models.len(), 2);
    for capability in [TextGeneration, ImageUnderstanding, Embeddings] {
        assert_eq!(result.models[0].capabilities[&capability], Supported);
    }
    assert_eq!(result.models[1].capabilities[&Embeddings], Unknown);
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(result.warnings[0].model_id, "two");
    assert!(matches!(result.warnings[0].error, Error::Unavailable(404)));
}

#[tokio::test]
async fn failed_requests_and_reflected_credentials_are_redacted() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::OpenAi).await;
    let cancel = CancellationToken::new();
    for status in [400, 401, 403, 404, 429, 503] {
        let _guard = Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(status).set_body_string("original-api-key private-body"),
            )
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let error = client
            .test_connection(&store, id, &cancel)
            .await
            .expect_err("bad status");
        assert!(matches!(
            (status, &error),
            (400, Error::Http(400))
                | (401, Error::Authentication)
                | (403, Error::PermissionDenied)
                | (404, Error::Unavailable(404))
                | (429, Error::RateLimited)
                | (503, Error::Unavailable(503))
        ));
        let diagnostic = format!("{error} {error:?}");
        assert!(!diagnostic.contains("original-api-key") && !diagnostic.contains("private-body"));
    }
    for body in [
        json!({"unexpected":[]}),
        json!({"data":[{"id":""}]}),
        json!({"data":[{"id":"Bearer original-api-key"}]}),
        json!({"data":[], "has_more":true}),
    ] {
        let _guard = Mock::given(method("GET"))
            .respond_with(response(body))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert!(matches!(
            client.test_connection(&store, id, &cancel).await,
            Err(Error::InvalidResponse)
        ));
    }
}

#[tokio::test]
async fn redirects_are_never_followed_and_repeated_cursors_stop() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Anthropic).await;
    let cancel = CancellationToken::new();
    let redirect = Mock::given(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("location", format!("{}/elsewhere", server.uri())),
        )
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert!(matches!(
        client.test_connection(&store, id, &cancel).await,
        Err(Error::Redirect)
    ));
    drop(redirect);
    assert_eq!(server.received_requests().await.expect("requests").len(), 1);
    Mock::given(path("/v1/models"))
        .respond_with(response(
            json!({"data":[],"has_more":true,"last_id":"loop"}),
        ))
        .expect(2)
        .mount(&server)
        .await;
    assert!(matches!(
        client.list_models(&store, id, false, &cancel).await,
        Err(Error::InvalidResponse)
    ));
}

#[tokio::test]
async fn disabled_or_cancelled_calls_do_not_reach_the_server() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Gemini).await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        client.test_connection(&store, id, &cancel).await,
        Err(Error::Cancelled)
    ));
    let common = fixture.directory.path().join(CommonSettings::FILENAME);
    fs::write(&common, "ai_enabled = false")
        .await
        .expect("disable");
    let cancel = CancellationToken::new();
    assert!(matches!(
        client.test_connection(&store, id, &cancel).await,
        Err(Error::Disabled)
    ));
    fs::write(&common, "ai_enabled = true")
        .await
        .expect("enable");
    assert!(
        server
            .received_requests()
            .await
            .expect("requests")
            .is_empty()
    );
    Mock::given(method("GET"))
        .respond_with(move |_: &Request| {
            write(&common, "ai_enabled = false").expect("disable before next page");
            response(json!({"models":[], "nextPageToken":"next"}))
        })
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        client.list_models(&store, id, false, &cancel).await,
        Err(Error::Disabled)
    ));
}

#[tokio::test]
async fn slow_requests_can_time_out_or_be_cancelled_in_flight() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Ollama).await;
    Mock::given(path("/api/tags"))
        .respond_with(response(json!({"models":[]})).set_delay(Duration::from_secs(5)))
        .mount(&server)
        .await;
    let cancel = CancellationToken::new();
    let impatient = Client::build(Duration::from_millis(100)).expect("client");
    assert!(matches!(
        impatient.test_connection(&store, id, &cancel).await,
        Err(Error::Timeout)
    ));
    let stop = async {
        sleep(Duration::from_millis(100)).await;
        cancel.cancel();
    };
    let (result, ()) = tokio::join!(client.test_connection(&store, id, &cancel), stop);
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[tokio::test]
async fn ollama_cancellation_stops_at_four_in_flight_details() {
    fn require_send<T: Send>(future: T) -> T {
        future
    }
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::Ollama).await;
    let cancel = CancellationToken::new();
    let models = (1..=8)
        .map(|id| json!({"model":id.to_string()}))
        .collect::<Vec<_>>();
    Mock::given(path("/api/tags"))
        .respond_with(response(json!({"models":models})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/show"))
        .respond_with(response(json!({"capabilities":[]})).set_delay(Duration::from_secs(30)))
        .expect(4)
        .mount(&server)
        .await;
    let stop = async {
        loop {
            if server.received_requests().await.expect("requests").len() >= 5 {
                cancel.cancel();
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    };
    let list = Box::pin(require_send(client.list_models(&store, id, true, &cancel)));
    let (result, ()) = timeout(Duration::from_secs(5), async { tokio::join!(list, stop) })
        .await
        .expect("prompt cancellation");
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[tokio::test]
async fn missing_credentials_never_send_an_anonymous_request() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::OpenAi).await;
    fixture.memory.0.lock().values.clear();
    assert!(matches!(
        client
            .test_connection(&store, id, &CancellationToken::new())
            .await,
        Err(Error::MissingCredential)
    ));
    assert!(
        server
            .received_requests()
            .await
            .expect("requests")
            .is_empty()
    );
}

#[tokio::test]
async fn invalid_json_and_oversized_responses_are_rejected() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, Provider::ComfyUi).await;
    let cancel = CancellationToken::new();
    let invalid = Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>login required</html>"))
        .mount_as_scoped(&server)
        .await;
    assert!(matches!(
        client.test_connection(&store, id, &cancel).await,
        Err(Error::InvalidResponse)
    ));
    drop(invalid);
    Mock::given(method("GET"))
        .respond_with(response(json!(["a".repeat(8 * 1024 * 1024)])))
        .mount(&server)
        .await;
    assert!(matches!(
        client.test_connection(&store, id, &cancel).await,
        Err(Error::ResponseLimit)
    ));
}

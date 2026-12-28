use tokio_util::sync::CancellationToken;
use wiremock::{
    Mock,
    matchers::{method, path},
};

use super::*;
use crate::{ImageAspectRatio, ImageGenerationRequest, ModelUpdate, generate_image};

fn request(ratio: ImageAspectRatio) -> ImageGenerationRequest {
    ImageGenerationRequest {
        model: "fixture".into(),
        prompt: "Sunrise".into(),
        aspect_ratio: ratio,
        size: None,
        quality: None,
    }
}

fn target() -> ConnectionTarget {
    ConnectionTarget::Automatic {
        connection: ConnectionScope::Any,
    }
}

async fn mount_image(server: &MockServer, provider: Provider, count: u64) {
    let (route, body) = if provider == Provider::Gemini {
        (
            "/v1beta/models/fixture:generateContent",
            json!({
                "candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"image/png","data":"AQID"}}]}}],
                "responseId":"id","modelVersion":"version","usageMetadata":{"promptTokenCount":3,"totalTokenCount":4}
            }),
        )
    } else {
        (
            "/v1/images/generations",
            json!({"data":[{"b64_json":"AQID"}]}),
        )
    };
    Mock::given(method("POST"))
        .and(path(route))
        .respond_with(response(body))
        .expect(count)
        .mount(server)
        .await;
}

#[tokio::test]
async fn image_routes_and_aspect_ratios() {
    for provider in [Provider::OpenAi, Provider::Gemini, Provider::XAi] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, _, client) = setup(&fixture, &server, provider).await;
        mount_image(&server, provider, 8).await;
        for (ratio, size, aspect) in [
            (ImageAspectRatio::Square, "1024x1024", "1:1"),
            (ImageAspectRatio::Landscape, "1536x1024", "3:2"),
            (ImageAspectRatio::Portrait, "1024x1536", "2:3"),
            (ImageAspectRatio::Wide, "1536x864", "16:9"),
            (ImageAspectRatio::Tall, "864x1536", "9:16"),
            (ImageAspectRatio::Classic, "1344x1008", "4:3"),
            (ImageAspectRatio::Vertical, "1008x1344", "3:4"),
            (ImageAspectRatio::Ultrawide, "1792x768", "21:9"),
        ] {
            let result = client
                .generate_image(&store, &target(), request(ratio))
                .await
                .unwrap();
            assert_eq!(result.value, [1, 2, 3]);
            assert_eq!(result.metadata.provider, provider);
            assert_eq!(result.metadata.model, "fixture");
            assert!(result.metadata.estimated_cost_usd().is_none());
            let requests = server.received_requests().await.unwrap();
            let req = requests.last().unwrap();
            let body = req.body_json::<serde_json::Value>().unwrap();
            if provider == Provider::Gemini {
                assert_eq!(req.headers["x-goog-api-key"], "original-api-key");
                assert_eq!(body["contents"][0]["parts"][0]["text"], "Sunrise");
                assert_eq!(
                    body["generationConfig"]["imageConfig"]["aspectRatio"],
                    aspect
                );
                assert_eq!(result.metadata.response_id.as_deref(), Some("id"));
                assert_eq!(result.metadata.usage.input_tokens, Some(3));
            } else {
                assert_eq!(req.headers["authorization"], "Bearer original-api-key");
                assert_eq!(body["model"], "fixture");
                assert_eq!(body["prompt"], "Sunrise");
                if provider == Provider::OpenAi {
                    assert_eq!(body["size"], size);
                } else {
                    assert_eq!(body["response_format"], "b64_json");
                    assert_eq!(body["aspect_ratio"], aspect);
                }
            }
        }
    }
}

#[tokio::test]
async fn image_options_use_native_fields() {
    for (provider, size, quality) in [
        (Provider::OpenAi, " 2048x1152 ", Some("high")),
        (Provider::Gemini, "2K", None),
        (Provider::XAi, "2K", Some("medium")),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, _, client) = setup(&fixture, &server, provider).await;
        mount_image(&server, provider, 1).await;
        let mut input = request(ImageAspectRatio::Ultrawide);
        input.size = Some(size.into());
        input.quality = quality.map(String::from);
        client
            .generate_image(&store, &target(), input)
            .await
            .unwrap();
        let body = server.received_requests().await.unwrap()[0]
            .body_json::<serde_json::Value>()
            .unwrap();
        match provider {
            Provider::OpenAi => {
                assert_eq!(body["size"], "2048x1152");
                assert_eq!(body["quality"], "high");
            }
            Provider::Gemini => {
                let config = &body["generationConfig"]["imageConfig"];
                assert_eq!(config["imageSize"], "2K");
                assert_eq!(config["aspectRatio"], "21:9");
            }
            Provider::XAi => {
                assert_eq!(body["resolution"], "2k");
                assert_eq!(body["aspect_ratio"], "21:9");
                assert_eq!(body["quality"], "medium");
            }
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn image_options_reject_incompatible_settings_before_sending() {
    let server = MockServer::start().await;
    for (provider, size, quality) in [
        (Provider::OpenAi, "2K", ""),
        (Provider::OpenAi, "1025x1024", ""),
        (Provider::OpenAi, "4294967295x4294967295", ""),
        (Provider::OpenAi, "auto", "invalid"),
        (Provider::Gemini, "1024x1024", ""),
        (Provider::Gemini, "", "low"),
        (Provider::XAi, "4K", ""),
        (Provider::XAi, "2K", "high"),
    ] {
        let fixture = Fixture::new();
        let (store, _, client) = setup(&fixture, &server, provider).await;
        let mut input = request(ImageAspectRatio::Square);
        input.size = Some(size.into());
        input.quality = Some(quality.into());
        let error = client
            .generate_image(&store, &target(), input)
            .await
            .unwrap_err();
        if quality.is_empty() {
            assert!(matches!(error, Error::InvalidImageSize(_)));
        } else {
            assert!(matches!(error, Error::InvalidImageQuality(_)));
        }
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn image_defaults_ignore_discovery_only_connections_but_honor_explicit_choices() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (mut store, id, client) = setup(&fixture, &server, Provider::OpenAi).await;
    let local = store
        .create(create(Provider::ComfyUi, "Local"))
        .await
        .unwrap();
    let blank = || {
        let mut r = request(ImageAspectRatio::Square);
        r.model.clear();
        r
    };
    assert!(matches!(
        client.generate_image(&store, &target(), blank()).await,
        Err(Error::MissingImageModel)
    ));
    let mut change = update("Example", CredentialUpdate::Keep);
    change.image_model = ModelUpdate::Set(" image-model ".into());
    change.text_model = ModelUpdate::Set("text-model".into());
    store.update(id, change).await.unwrap();
    let mut store = fixture.open().await;
    let saved = store.get(id).unwrap();
    assert_eq!(saved.image_model.as_deref(), Some("image-model"));
    assert_eq!(saved.text_model.as_deref(), Some("text-model"));
    Mock::given(method("POST"))
        .respond_with(response(json!({"data":[{"b64_json":"AQID"}]})))
        .expect(2)
        .mount(&server)
        .await;
    assert_eq!(
        client
            .generate_image(&store, &target(), blank())
            .await
            .unwrap()
            .metadata
            .model,
        "image-model"
    );
    assert_eq!(
        client
            .generate_image(&store, &target(), request(ImageAspectRatio::Square))
            .await
            .unwrap()
            .metadata
            .model,
        "fixture"
    );
    store
        .set_capability_default(ConnectionScope::Any, ImageGeneration, Some(local))
        .await
        .unwrap();
    assert!(matches!(
        store.resolve_image(&target()),
        Err(Error::UnsupportedImageProvider)
    ));
    let mut change = update("Example", CredentialUpdate::Keep);
    change.image_model = ModelUpdate::Clear;
    store.update(id, change).await.unwrap();
    let saved = store.get(id).unwrap();
    assert!(saved.image_model.is_none());
    assert_eq!(saved.text_model.as_deref(), Some("text-model"));
}

#[tokio::test]
async fn image_failures_do_not_retry_or_expose_raw_data() {
    let token = CancellationToken::new();
    token.cancel();
    assert!(matches!(
        generate_image(&target(), request(ImageAspectRatio::Square), &token).await,
        Err(Error::Cancelled)
    ));
    for reply in [
        response(json!({"data":[]})),
        response(json!({"data":[{"url":"https://example.invalid/private"}]})),
        response(json!({"data":[{"b64_json":"private!"}]})),
        ResponseTemplate::new(429).set_body_string("private"),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, _, client) = setup(&fixture, &server, Provider::OpenAi).await;
        Mock::given(method("POST"))
            .respond_with(reply)
            .expect(1)
            .mount(&server)
            .await;
        let error = client
            .generate_image(&store, &target(), request(ImageAspectRatio::Square))
            .await
            .unwrap_err();
        assert!(!error.to_string().contains("private"));
    }
}

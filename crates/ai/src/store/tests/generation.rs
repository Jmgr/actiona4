use std::{io, mem::discriminant};

use serde_json::Value;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use wiremock::{
    Mock,
    matchers::{header, method, path},
};

use super::*;
use crate::{
    Provider::{Anthropic, Gemini, OpenAi},
    TextGenerationRequest,
};

const MODEL: &str = "future-unknown-model-93";
const PROMPT: &str = "  Private prompt\nbonjour 🌍 ";
const SYSTEM: &str = "Private instructions";
const ANSWER: &str = "  Réponse\n世界  ";

fn request() -> TextGenerationRequest {
    TextGenerationRequest::new(MODEL, PROMPT)
}

fn success(provider: Provider) -> Value {
    match provider {
        OpenAi => json!({
            "status":"completed","output":[
                {"type":"reasoning","summary":[{"type":"summary_text","text":"hidden"}]},
                {"type":"message","role":"assistant","content":[
                    {"type":"output_text","text":"  Réponse\n"},
                    {"type":"output_text","text":"世界  "}
                ]}
            ]
        }),
        Anthropic => json!({
            "type":"message","role":"assistant","stop_reason":"end_turn","content":[
                {"type":"thinking","thinking":"hidden","signature":"opaque"},
                {"type":"text","text":"  Réponse\n"},
                {"type":"text","text":"世界  "}
            ]
        }),
        Gemini => json!({"candidates":[{"finishReason":"STOP","content":{"role":"model","parts":[
            {"text":"hidden","thought":true},{"text":"  Réponse\n"},{"text":"世界  "}
        ]}}]}),
        _ => unreachable!(),
    }
}

fn endpoint(provider: Provider) -> wiremock::MockBuilder {
    let mock = Mock::given(method("POST"));
    match provider {
        OpenAi => mock
            .and(path("/v1/responses"))
            .and(header("authorization", "Bearer original-api-key")),
        Anthropic => mock
            .and(path("/v1/messages"))
            .and(header("x-api-key", "original-api-key"))
            .and(header("anthropic-version", "2023-06-01")),
        Gemini => mock
            .and(path(format!("/v1beta/models/{MODEL}:generateContent")))
            .and(header("x-goog-api-key", "original-api-key")),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn automatic_generation_uses_the_selected_accounts_model_unless_overridden() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (mut store, _, client) = setup(&fixture, &server, OpenAi).await;
    let target = ConnectionTarget::Automatic {
        connection: ConnectionScope::Cloud,
    };
    let token = CancellationToken::new();
    let generate = |model| TextGenerationRequest::new(model, PROMPT);
    assert!(matches!(
        client
            .generate_for(&store, &target, generate(""), &token, None)
            .await,
        Err(Error::MissingTextModel)
    ));
    let mut work = create(OpenAi, "Work");
    work.text_model = Some("work-model".into());
    let id = store.create(work).await.unwrap();
    store.set_default(id).await.unwrap();
    endpoint(OpenAi)
        .respond_with(response(success(OpenAi)))
        .expect(2)
        .mount(&server)
        .await;
    for model in ["", "override"] {
        let answer = client
            .generate_for(&store, &target, generate(model), &token, None)
            .await
            .unwrap();
        assert_eq!(answer.value, ANSWER);
    }
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests[0].body_json::<Value>().unwrap()["model"],
        "work-model"
    );
    assert_eq!(
        requests[1].body_json::<Value>().unwrap()["model"],
        "override"
    );
}

#[tokio::test]
async fn provider_metadata_and_token_breakdowns_survive_decoding() {
    for provider in [OpenAi, Anthropic, Gemini] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        let mut body = success(provider);
        let details = match provider {
            OpenAi => json!({
                "id":"resp-test", "model":"snapshot",
                "usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15,
                    "input_tokens_details":{"cached_tokens":0},
                    "output_tokens_details":{"reasoning_tokens":2}}
            }),
            Anthropic => json!({
                "id":"resp-test","model":"snapshot",
                "usage":{"input_tokens":5,"output_tokens":5,
                    "cache_read_input_tokens":3,"cache_creation_input_tokens":2}
            }),
            Gemini => json!({
                "responseId":"resp-test","modelVersion":"snapshot",
                "usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":3,
                    "thoughtsTokenCount":2,"totalTokenCount":15,"cachedContentTokenCount":3,
                    "toolUsePromptTokenCount":1}
            }),
            _ => unreachable!(),
        };
        body.as_object_mut()
            .unwrap()
            .extend(details.as_object().unwrap().clone());
        endpoint(provider)
            .respond_with(response(body))
            .expect(1)
            .mount(&server)
            .await;
        let mut input = request();
        if provider == OpenAi {
            input.model = "gpt-4o-mini".into();
        }
        let result = client
            .generate_text(&store, id, &input, &CancellationToken::new())
            .await
            .unwrap();
        let meta = result.metadata;
        assert_eq!(meta.provider, provider);
        assert_eq!(meta.model, input.model);
        assert_eq!(
            meta.response_id.as_deref(),
            Some("resp-test"),
            "{provider:?}"
        );
        assert_eq!(
            meta.response_model.as_deref(),
            Some("snapshot"),
            "{provider:?}"
        );
        let usage = &meta.usage;
        assert_eq!(usage.input_tokens, Some(10), "{provider:?} {usage:?}");
        assert_eq!(usage.output_tokens, Some(5));
        assert_eq!(usage.total_tokens, Some(15));
        assert_eq!(
            usage.cached_input_tokens,
            Some(if provider == OpenAi { 0 } else { 3 })
        );
        if provider == Anthropic {
            assert_eq!(usage.cache_creation_input_tokens, Some(2));
        } else {
            assert_eq!(usage.reasoning_tokens, Some(2));
        }
        if provider == Gemini {
            assert_eq!(usage.tool_use_prompt_tokens, Some(1));
        }
        if provider == OpenAi {
            assert!(
                meta.estimated_cost_usd().is_some_and(|cost| cost > 0.0),
                "{usage:?}"
            );
        } else {
            assert_eq!(meta.estimated_cost_usd(), None);
        }
    }
}

#[tokio::test]
async fn explicit_options_and_provider_defaults_are_sent_correctly() {
    for provider in [OpenAi, Anthropic, Gemini] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        endpoint(provider)
            .respond_with(response(success(provider)))
            .expect(2)
            .mount(&server)
            .await;
        let mut input = request();
        input.system_instructions = Some("  ".into());
        for explicit in [false, true] {
            if explicit {
                input.system_instructions = Some(SYSTEM.into());
                input.temperature = Some(0.25);
                input.max_output_tokens = Some(321);
            }
            let answer = client
                .generate_text(&store, id, &input, &CancellationToken::new())
                .await;
            let answer = answer.unwrap_or_else(|e| panic!("{provider:?}: {e}"));
            assert_eq!(answer.value, ANSWER);
            assert_eq!(answer.metadata.provider, provider);
            assert_eq!(answer.metadata.model, MODEL);
            assert_eq!(answer.metadata.usage.input_tokens, None);
            assert_eq!(answer.metadata.estimated_cost_usd(), None);
            let sent = server.received_requests().await.unwrap().pop().unwrap();
            assert!(sent.url.query().is_none());
            let body = sent.body_json::<Value>().unwrap();
            assert!(!body.to_string().contains("original-api-key"));
            assert_ne!(body["stream"], true);
            let (prompt, instructions, temperature, limit) = match provider {
                OpenAi => {
                    assert_eq!(body["model"], MODEL);
                    assert_eq!(body["store"], false);
                    (
                        "/input/0/content/0/text",
                        "/instructions",
                        "/temperature",
                        "/max_output_tokens",
                    )
                }
                Anthropic => {
                    assert_eq!(body["model"], MODEL);
                    (
                        "/messages/0/content/0/text",
                        "/system/0/text",
                        "/temperature",
                        "/max_tokens",
                    )
                }
                Gemini => (
                    "/contents/0/parts/0/text",
                    "/systemInstruction/parts/0/text",
                    "/generationConfig/temperature",
                    "/generationConfig/maxOutputTokens",
                ),
                _ => unreachable!(),
            };
            assert_eq!(body.pointer(prompt), Some(&json!(PROMPT)), "{body}");
            if explicit {
                assert_eq!(body.pointer(instructions), Some(&json!(SYSTEM)), "{body}");
                assert_eq!(body.pointer(temperature), Some(&json!(0.25)));
                assert_eq!(body.pointer(limit), Some(&json!(321)));
            } else {
                assert!(body.pointer(instructions).is_none());
                assert!(body.pointer(temperature).is_none());
                assert_eq!(
                    body.pointer(limit).cloned(),
                    (provider == Anthropic).then(|| json!(4096))
                );
            }
        }
    }
}

#[tokio::test]
async fn incomplete_or_refused_answers_never_return_partial_text() {
    for provider in [OpenAi, Anthropic, Gemini] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        let mut truncated = success(provider);
        let mut refused = success(provider);
        match provider {
            OpenAi => {
                truncated["status"] = json!("incomplete");
                truncated["incomplete_details"] = json!({"reason":"max_output_tokens"});
                refused["output"][1]["content"][0] = json!({"type":"refusal","refusal":"No"});
            }
            Anthropic => {
                truncated["stop_reason"] = json!("max_tokens");
                refused["stop_reason"] = json!("refusal");
            }
            Gemini => {
                truncated["candidates"][0]["finishReason"] = json!("MAX_TOKENS");
                refused["candidates"][0]["finishReason"] = json!("SAFETY");
            }
            _ => unreachable!(),
        }
        for (body, expected) in [(truncated, Error::Truncated), (refused, Error::Refused)] {
            let _mock = endpoint(provider)
                .respond_with(response(body))
                .expect(1)
                .mount_as_scoped(&server)
                .await;
            let error = client
                .generate_text(&store, id, &request(), &CancellationToken::new())
                .await
                .unwrap_err();
            assert_eq!(
                discriminant(&error),
                discriminant(&expected),
                "{provider:?}: {error}"
            );
        }
    }
}

#[tokio::test]
async fn unusable_or_malformed_replies_fail() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let mut client = Client::new().unwrap();
    client.test_base = Some(url(&server.uri()));
    for (provider, replies) in [
        (
            OpenAi,
            vec![
                (
                    json!({"status":"completed","output":[]}),
                    Error::UnexpectedOutput,
                ),
                (
                    json!({"status":"completed","output":[{"type":"function_call","call_id":"c","name":"noop","arguments":"{}"}]}),
                    Error::UnexpectedOutput,
                ),
                (
                    json!({"status":"incomplete","incomplete_details":{"reason":"content_filter"},"output":[]}),
                    Error::Refused,
                ),
                (
                    json!({"status":"completed","id":"echo-original-api-key","output":success(OpenAi)["output"]}),
                    Error::InvalidResponse,
                ),
                (
                    json!({"status":"completed","model":"original-api-key","output":success(OpenAi)["output"]}),
                    Error::InvalidResponse,
                ),
                // Rig treats a missing status as a normal stop even with visible text.
                (
                    json!({"output": success(OpenAi)["output"]}),
                    Error::InvalidResponse,
                ),
            ],
        ),
        (
            Anthropic,
            vec![
                (
                    json!({"type":"message","stop_reason":"future","content":[]}),
                    Error::UnsupportedFinishReason,
                ),
                (
                    json!({"type":"message","stop_reason":"end_turn","content":[{"type":"text","text":"  "}]}),
                    Error::UnexpectedOutput,
                ),
                (
                    json!({"type":"message","stop_reason":"end_turn","content":[{}]}),
                    Error::InvalidResponse,
                ),
            ],
        ),
        (
            Gemini,
            vec![
                (
                    json!({"promptFeedback":{"blockReason":"SAFETY"}}),
                    Error::Refused,
                ),
                (
                    json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"original-api-key"}]}}]}),
                    Error::InvalidResponse,
                ),
                (json!({"candidates":"bad"}), Error::InvalidResponse),
            ],
        ),
    ] {
        let id = store.create(create(provider, "test")).await.unwrap();
        for (body, expected) in replies {
            let _mock = endpoint(provider)
                .respond_with(response(body.clone()))
                .expect(1)
                .mount_as_scoped(&server)
                .await;
            let error = client
                .generate_text(&store, id, &request(), &CancellationToken::new())
                .await
                .unwrap_err();
            assert_eq!(
                discriminant(&error),
                discriminant(&expected),
                "{provider:?}: {body} gave {error}"
            );
        }
    }
}

#[tokio::test]
async fn invalid_input_unsupported_providers_and_unavailable_keys_make_no_requests() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (mut store, id, client) = setup(&fixture, &server, Gemini).await;
    let cancel = CancellationToken::new();
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(matches!(
        client
            .generate_text(&store, id, &request(), &cancelled)
            .await,
        Err(Error::Cancelled)
    ));
    {
        let provider = Provider::ComfyUi;
        let mut connection = create(provider, "unavailable");
        connection.endpoint = Some(url(&server.uri()));
        connection.credential = Some(key("test-key"));
        let other = store.create(connection).await.unwrap();
        fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
        assert!(matches!(
            client
                .generate_text(&store, other, &request(), &cancel)
                .await,
            Err(Error::UnsupportedTextProvider)
        ));
        fixture.memory.0.lock().unavailable = None;
    }
    fixture.memory.0.lock().unavailable = Some(secrets::Error::Locked);
    let generate = async |input: TextGenerationRequest| {
        client.generate_text(&store, id, &input, &cancel).await
    };
    for model in [" ", "../other", "abc?key=value", "bad/model"] {
        assert!(matches!(
            generate(TextGenerationRequest::new(model, PROMPT)).await,
            Err(Error::InvalidModel)
        ));
    }
    assert!(matches!(
        generate(TextGenerationRequest::new(MODEL, "\n ")).await,
        Err(Error::EmptyPrompt)
    ));
    for t in [-0.5, f64::INFINITY, f64::NAN] {
        assert!(matches!(
            generate(TextGenerationRequest {
                temperature: Some(t),
                ..request()
            })
            .await,
            Err(Error::InvalidTemperature)
        ));
    }
    assert!(matches!(
        generate(TextGenerationRequest {
            max_output_tokens: Some(0),
            ..request()
        })
        .await,
        Err(Error::InvalidTokenLimit)
    ));
    assert!(matches!(
        generate(request()).await,
        Err(Error::Secret(secrets::Error::Locked))
    ));
    fixture.memory.0.lock().unavailable = None;
    fixture.memory.0.lock().values.clear();
    assert!(matches!(
        generate(request()).await,
        Err(Error::MissingCredential)
    ));
    fs::write(
        fixture.directory.path().join(CommonSettings::FILENAME),
        "ai_enabled = false",
    )
    .await
    .unwrap();
    assert!(matches!(generate(request()).await, Err(Error::Disabled)));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn generation_ignores_discovery_deadline_and_can_be_cancelled_in_flight() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, _) = setup(&fixture, &server, OpenAi).await;
    let mut client = Client::build(Duration::from_millis(5)).unwrap();
    client.test_base = Some(url(&server.uri()));
    let cancel = CancellationToken::new();
    let input = request();
    let slow = endpoint(OpenAi)
        .respond_with(response(success(OpenAi)).set_delay(Duration::from_millis(60)))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert_eq!(
        client
            .generate_text(&store, id, &input, &cancel)
            .await
            .unwrap()
            .value,
        ANSWER
    );
    drop(slow);
    let pending = endpoint(OpenAi)
        .respond_with(response(success(OpenAi)).set_delay(Duration::from_secs(30)))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    let stop = async {
        pending.wait_until_satisfied().await;
        cancel.cancel();
    };
    let (result, ()) = timeout(Duration::from_secs(3), async {
        tokio::join!(client.generate_text(&store, id, &input, &cancel), stop)
    })
    .await
    .expect("prompt cancellation");
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[tokio::test]
async fn malformed_credentials_fail_before_sending() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (mut store, _, client) = setup(&fixture, &server, OpenAi).await;
    let mut account = create(OpenAi, "bad key");
    account.credential = Some(key("invalid\nkey"));
    let id = store.create(account).await.unwrap();
    let result = client
        .generate_text(&store, id, &request(), &CancellationToken::new())
        .await;
    assert!(matches!(result, Err(Error::InvalidCredential)));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn generation_is_not_subject_to_the_discovery_size_limit() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, OpenAi).await;
    let mut body = success(OpenAi);
    body["padding"] = json!("x".repeat(8 * 1024 * 1024));
    endpoint(OpenAi)
        .respond_with(response(body))
        .expect(1)
        .mount(&server)
        .await;
    let answer = client
        .generate_text(&store, id, &request(), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(answer.value, ANSWER);
}

#[tokio::test]
async fn transport_errors_are_sanitized_and_never_retried() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, OpenAi).await;
    for (template, expected) in [
        (
            ResponseTemplate::new(307).insert_header("Location", server.uri()),
            Error::Redirect,
        ),
        (ResponseTemplate::new(401), Error::Authentication),
        (ResponseTemplate::new(403), Error::PermissionDenied),
        (ResponseTemplate::new(429), Error::RateLimited),
        (ResponseTemplate::new(503), Error::Unavailable(503)),
        (
            ResponseTemplate::new(200).set_body_string("not JSON"),
            Error::InvalidResponse,
        ),
    ] {
        let _mock = endpoint(OpenAi)
            .respond_with(template)
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let error = client
            .generate_text(&store, id, &request(), &CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), expected.to_string());
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 6);
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn trace_logging_and_errors_never_reveal_content() {
    use tracing::instrument::WithSubscriber as _;
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let subscriber = tracing::Dispatch::new(subscriber);
    let mut input = request();
    input.system_instructions = Some(SYSTEM.into());
    for provider in [OpenAi, Anthropic, Gemini] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        for template in [
            response(success(provider)),
            ResponseTemplate::new(400).set_body_string("secret error payload"),
            response(json!({"error":"secret error payload"})),
        ] {
            let _mock = endpoint(provider)
                .respond_with(template)
                .expect(1)
                .mount_as_scoped(&server)
                .await;
            async {
                tracing::trace!(target: "rig::completions", "before generation");
                if let Err(error) = client
                    .generate_text(&store, id, &input, &CancellationToken::new())
                    .await
                {
                    tracing::error!("{error} {error:?}");
                }
                tracing::trace!(target: "rig::completions", "after generation");
            }
            .with_subscriber(subscriber.clone())
            .await;
        }
    }
    let log = String::from_utf8(capture.0.lock().clone()).unwrap();
    assert!(log.contains("before generation") && log.contains("after generation"));
    for secret in [
        "Private prompt",
        SYSTEM,
        "original-api-key",
        "Réponse",
        "secret error payload",
    ] {
        assert!(!log.contains(secret), "private content in trace");
    }
}

#[tokio::test]
async fn native_json_schema_uses_rig_routes_and_never_retries() {
    for (provider, pointer) in [
        (OpenAi, "/text/format/schema"),
        (Anthropic, "/output_config/format/schema"),
        (Gemini, "/generationConfig/responseJsonSchema"),
        (Provider::LlamaCpp, "/response_format/json_schema/schema"),
        (Provider::Ollama, "/format"),
        (Provider::DeepSeek, ""),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        let mut request = request();
        request.output_schema = Some(
            json!({
                "type":"object","properties":{"answer":{"type":"integer"}},
                "required":["answer"],"additionalProperties":false
            })
            .try_into()
            .unwrap(),
        );
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(400))
            .mount(&server)
            .await;
        let error = client
            .generate_text(&store, id, &request, &CancellationToken::new())
            .await
            .unwrap_err();
        let requests = server.received_requests().await.unwrap();
        if provider == Provider::DeepSeek {
            assert!(matches!(error, Error::NativeSchemaUnsupported));
            assert!(requests.is_empty());
            continue;
        }
        assert_eq!(requests.len(), 1, "{provider:?} {error}");
        let body = requests[0].body_json::<Value>().unwrap();
        assert_eq!(
            body.pointer(pointer)
                .unwrap_or_else(|| panic!("{provider:?} {body}"))["properties"]["answer"]["type"],
            "integer"
        );
    }
}

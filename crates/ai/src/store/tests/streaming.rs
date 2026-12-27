use std::{fmt::Write as _, mem::discriminant};

use serde_json::Value;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio_util::sync::CancellationToken;
use wiremock::{
    Mock,
    matchers::{header, method, path, query_param},
};

use super::*;
use crate::{
    Provider::{Anthropic, Gemini, OpenAi},
    TextGenerationRequest, TextProgress, TextProgressHandler,
};

fn channel() -> (Option<TextProgressHandler>, UnboundedReceiver<TextProgress>) {
    let (tx, rx) = mpsc::unbounded_channel();
    (Some(Box::new(move |event| tx.send(event).unwrap())), rx)
}

fn sse(events: &[Value]) -> ResponseTemplate {
    let mut body = String::new();
    for event in events {
        if let Some(kind) = event["type"].as_str() {
            writeln!(body, "event: {kind}").unwrap();
        }
        writeln!(body, "data: {event}\n").unwrap();
    }
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn delta(text: &str) -> Value {
    json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":text})
}

fn fixture_stream(provider: Provider) -> Vec<Value> {
    match provider {
        OpenAi => vec![
            delta("  hé"),
            delta("llo\n世界  "),
            json!({"type":"response.completed","response":{
                "id":"answer","model":"snapshot","status":"completed",
                "usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15},
                "output":[{"type":"message","role":"assistant","content":[
                    {"type":"output_text","text":"  héllo\n世界  "}
                ]}]
            }}),
        ],
        Anthropic => vec![
            json!({"type":"message_start","message":{"id":"answer","type":"message","role":"assistant",
                "model":"snapshot","content":[],"usage":{"input_tokens":10,"output_tokens":0}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"hidden"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"  héllo\n"}}),
            json!({"type":"content_block_stop","index":1}),
            json!({"type":"content_block_start","index":2,"content_block":{"type":"text","text":"世界  "}}),
            json!({"type":"content_block_stop","index":2}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":5}}),
            json!({"type":"message_stop"}),
        ],
        Gemini => vec![
            json!({"responseId":"answer","modelVersion":"snapshot",
                "candidates":[{"content":{"role":"model","parts":[{"text":"hidden","thought":true},{"text":"  héllo\n"}]}}],
                "usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":2,"totalTokenCount":12}}),
            json!({"candidates":[{"finishReason":"STOP","content":{"role":"model","parts":[{"text":"世界  "}]}}],
                "usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":5,"totalTokenCount":15}}),
        ],
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn each_cloud_streams_visible_text_and_returns_final_metadata() {
    for provider in [OpenAi, Anthropic, Gemini] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        let endpoint = Mock::given(method("POST"));
        let endpoint = match provider {
            OpenAi => endpoint
                .and(path("/v1/responses"))
                .and(header("authorization", "Bearer original-api-key")),
            Anthropic => endpoint
                .and(path("/v1/messages"))
                .and(header("x-api-key", "original-api-key")),
            Gemini => endpoint
                .and(path("/v1beta/models/model:streamGenerateContent"))
                .and(query_param("alt", "sse"))
                .and(header("x-goog-api-key", "original-api-key")),
            _ => unreachable!(),
        };
        endpoint
            .respond_with(sse(&fixture_stream(provider)))
            .expect(1)
            .mount(&server)
            .await;
        let model = if provider == OpenAi {
            "gpt-4o-mini"
        } else {
            "model"
        };
        let mut request = TextGenerationRequest::new(model, "prompt");
        request.system_instructions = Some("short".into());
        request.max_output_tokens = Some(120);
        let (send, mut rx) = channel();
        let result = client
            .generate_with_progress(&store, id, &request, &CancellationToken::new(), send)
            .await
            .unwrap_or_else(|e| panic!("{provider:?}: {e}"));
        let body = server
            .received_requests()
            .await
            .unwrap()
            .pop()
            .unwrap()
            .body_json::<Value>()
            .unwrap();
        if provider != Gemini {
            assert_eq!(body["stream"], true);
        }
        let (limit, instructions) = match provider {
            OpenAi => {
                assert_eq!(body["store"], false);
                ("/max_output_tokens", "/instructions")
            }
            Anthropic => ("/max_tokens", "/system/0/text"),
            Gemini => (
                "/generationConfig/maxOutputTokens",
                "/systemInstruction/parts/0/text",
            ),
            _ => unreachable!(),
        };
        assert_eq!(body.pointer(limit), Some(&json!(120)));
        assert_eq!(body.pointer(instructions), Some(&json!("short")));
        let mut preview = String::new();
        let mut counts = Vec::new();
        while let Some(event) = rx.recv().await {
            preview.push_str(&event.delta);
            counts.push(event.output_tokens);
            assert!(event.elapsed <= result.metadata.duration);
        }
        assert_eq!(result.value, "  héllo\n世界  ", "{provider:?}");
        assert_eq!(preview, result.value, "{provider:?}");
        assert!(counts.len() >= 2);
        let meta = result.metadata;
        assert_eq!(meta.provider, provider);
        assert_eq!(meta.model, model);
        assert_eq!(meta.response_id.as_deref(), Some("answer"));
        assert_eq!(meta.response_model.as_deref(), Some("snapshot"));
        assert_eq!(meta.usage.total_tokens, Some(15));
        match provider {
            OpenAi => {
                assert_eq!(counts.first(), Some(&None));
                assert!(meta.estimated_cost_usd().is_some_and(|cost| cost > 0.0));
            }
            Anthropic => assert!(counts.contains(&Some(0))),
            Gemini => assert!(counts.contains(&Some(2))),
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn partial_text_never_turns_a_failed_stream_into_a_success() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, OpenAi).await;
    let request = TextGenerationRequest::new("model", "prompt");
    for (template, expected) in [
        (sse(&[delta("partial")]), Error::InvalidResponse),
        (
            sse(&[
                delta("partial"),
                json!({"type":"response.incomplete","response":{"status":"incomplete",
            "incomplete_details":{"reason":"max_output_tokens"}}}),
            ]),
            Error::Truncated,
        ),
        (
            sse(&[
                delta("partial"),
                json!({"type":"response.completed","response":{"status":"completed",
            "output":[{"type":"message","content":[{"type":"refusal","refusal":"No"}]}]}}),
            ]),
            Error::Refused,
        ),
        (
            sse(&[
                delta("partial"),
                json!({"type":"response.failed","response":{"error":{"message":"private"}}}),
            ]),
            Error::InvalidResponse,
        ),
        (
            ResponseTemplate::new(429).set_body_string("private"),
            Error::RateLimited,
        ),
        (
            ResponseTemplate::new(401).set_body_string("private"),
            Error::Authentication,
        ),
    ] {
        let _mock = Mock::given(method("POST"))
            .respond_with(template)
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let (send, _rx) = channel();
        let error = client
            .generate_with_progress(&store, id, &request, &CancellationToken::new(), send)
            .await
            .unwrap_err();
        assert_eq!(
            discriminant(&error),
            discriminant(&expected),
            "expected {expected}, got {error}"
        );
        assert!(!format!("{error:?} {error}").contains("private"));
    }
}

#[tokio::test]
async fn reflected_key_across_events_is_never_published() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, OpenAi).await;
    let body = sse(&[
        delta("safe orig"),
        delta("inal-"),
        delta("api-"),
        delta("key"),
    ]);
    Mock::given(method("POST"))
        .respond_with(body)
        .expect(1)
        .mount(&server)
        .await;
    let (send, mut rx) = channel();
    let request = TextGenerationRequest::new("model", "prompt");
    let result = client
        .generate_with_progress(&store, id, &request, &CancellationToken::new(), send)
        .await;
    assert!(matches!(result, Err(Error::InvalidResponse)));
    assert_eq!(rx.recv().await.unwrap().delta, "safe ");
    assert!(rx.recv().await.is_none());
}

#[tokio::test]
async fn progress_arrives_before_the_stream_ends_and_cancellation_stops_it() {
    use tokio::{
        io::{AsyncReadExt as _, AsyncWriteExt as _},
        net::TcpListener,
        time::{Duration, timeout},
    };

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fixture = Fixture::new();
    let mut store = fixture.open().await;
    let id = store.create(create(OpenAi, "Example")).await.unwrap();
    let mut client = Client::new().unwrap();
    client.test_base = Some(url(&format!("http://{}", listener.local_addr().unwrap())));
    let request = TextGenerationRequest::new("model", "prompt");
    let (send, mut rx) = channel();
    let token = CancellationToken::new();
    let generate = Box::pin(client.generate_with_progress(&store, id, &request, &token, send));
    let serve = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        assert!(socket.read(&mut [0; 4096]).await.unwrap() > 0);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {}\n\n",
            delta("first")
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        assert_eq!(rx.recv().await.unwrap().delta, "first");
        token.cancel();
        assert!(rx.recv().await.is_none());
    };
    let (result, ()) = timeout(Duration::from_secs(5), async {
        tokio::join!(generate, serve)
    })
    .await
    .unwrap();
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[tokio::test]
async fn a_harmless_key_prefix_is_released_on_success_without_usage() {
    let server = MockServer::start().await;
    let fixture = Fixture::new();
    let (store, id, client) = setup(&fixture, &server, OpenAi).await;
    let body = sse(&[
        delta("hello orig"),
        json!({"type":"response.completed","response":{
            "status":"completed","output":[{"type":"message","role":"assistant",
                "content":[{"type":"output_text","text":"hello orig"}]}]
        }}),
    ]);
    Mock::given(method("POST"))
        .respond_with(body)
        .expect(1)
        .mount(&server)
        .await;
    let (send, mut rx) = channel();
    let request = TextGenerationRequest::new("model", "prompt");
    let result = client
        .generate_with_progress(&store, id, &request, &CancellationToken::new(), send)
        .await
        .unwrap();
    assert_eq!(result.value, "hello orig");
    assert_eq!(result.metadata.usage.output_tokens, None);
    assert_eq!(rx.recv().await.unwrap().delta, "hello ");
    let tail = rx.recv().await.unwrap();
    assert_eq!(tail.delta, "orig");
    assert_eq!(tail.output_tokens, None);
    assert!(tail.elapsed <= result.metadata.duration);
}

fn chat_reply(provider: Provider, stream: bool) -> ResponseTemplate {
    let usage = json!({"prompt_tokens":10,"completion_tokens":5,"total_tokens":15});
    match provider {
        Provider::XAi => {
            let events = fixture_stream(OpenAi);
            if stream {
                sse(&events)
            } else {
                response(events[2]["response"].clone())
            }
        }
        Provider::Ollama => {
            let record = json!({"model":"snapshot","done":true,"done_reason":"stop",
                "message":{"role":"assistant","content":"  héllo\n世界  "},
                "prompt_eval_count":10,"eval_count":5});
            if stream {
                ResponseTemplate::new(200)
                    .set_body_raw(format!("{record}\n"), "application/x-ndjson")
            } else {
                response(record)
            }
        }
        _ if stream => sse(&[
            json!({"id":"answer","model":"snapshot","choices":[{"index":0,
                "delta":{"role":"assistant","content":"  héllo\n"},"finish_reason":null}]}),
            json!({"id":"answer","model":"snapshot","choices":[{"index":0,
                "delta":{"content":"世界  "},"finish_reason":"stop"}],"usage":usage}),
        ]),
        _ => response(
            json!({"id":"answer","model":"snapshot","choices":[{"index":0,
            "message":{"role":"assistant","content":"  héllo\n世界  "},"finish_reason":"stop"}],"usage":usage}),
        ),
    }
}

#[tokio::test]
async fn additional_providers_discover_and_generate_through_their_own_routes() {
    use Provider::{
        DeepSeek, Groq, LlamaCpp, LmStudio, Mistral, Ollama, OpenAiCompatible, OpenRouter, XAi,
    };

    for (provider, listing, generation) in [
        (Groq, "/openai/v1/models", "/openai/v1/chat/completions"),
        (DeepSeek, "/models", "/chat/completions"),
        (XAi, "/v1/models", "/v1/responses"),
        (Mistral, "/v1/models", "/v1/chat/completions"),
        (OpenRouter, "/api/v1/models", "/api/v1/chat/completions"),
        (Ollama, "/api/tags", "/api/chat"),
        (LmStudio, "/v1/models", "/v1/chat/completions"),
        (LlamaCpp, "/v1/models", "/v1/chat/completions"),
        (OpenAiCompatible, "/models", "/chat/completions"),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store, id, client) = setup(&fixture, &server, provider).await;
        let token = CancellationToken::new();
        let model = if matches!(provider, OpenRouter | LmStudio | LlamaCpp) {
            "org/model"
        } else {
            "model"
        };
        let models = if provider == Ollama {
            json!({"models":[{"name":model}]})
        } else {
            json!({"data":[{"id":model,"capabilities":{"completion_chat":true}}]})
        };
        Mock::given(method("GET"))
            .and(path(listing))
            .respond_with(response(models))
            .expect(1)
            .mount(&server)
            .await;
        let discovery = client
            .list_models(&store, id, false, &token)
            .await
            .unwrap_or_else(|e| panic!("{provider:?}: {e}"));
        assert_eq!(discovery.models[0].id, model);
        if provider == Mistral {
            assert!(discovery.models[0].support(TextGeneration).is_supported());
        }

        for stream in [false, true] {
            let _mock = Mock::given(method("POST"))
                .and(path(generation))
                .respond_with(chat_reply(provider, stream))
                .expect(1)
                .mount_as_scoped(&server)
                .await;
            let (send, mut rx) = channel();
            let mut request = TextGenerationRequest::new(model, "prompt");
            request.system_instructions = Some("short".into());
            request.max_output_tokens = Some(120);
            let result = client
                .generate_with_progress(
                    &store,
                    id,
                    &request,
                    &token,
                    if stream { send } else { None },
                )
                .await
                .unwrap_or_else(|e| panic!("{provider:?} stream={stream}: {e}"));
            assert_eq!(result.value, "  héllo\n世界  ", "{provider:?}");
            assert_eq!(result.metadata.provider, provider);
            assert_eq!(result.metadata.usage.total_tokens, Some(15), "{provider:?}");
            assert_eq!(result.metadata.estimated_cost_usd(), None);
            if stream {
                let mut preview = String::new();
                while let Some(event) = rx.recv().await {
                    preview.push_str(&event.delta);
                }
                assert_eq!(preview, result.value, "{provider:?}");
            }
            let body = server
                .received_requests()
                .await
                .unwrap()
                .pop()
                .unwrap()
                .body_json::<Value>()
                .unwrap();
            assert_eq!(body["model"], model);
            assert_eq!(
                body["stream"].as_bool().unwrap_or_default(),
                stream,
                "{provider:?}"
            );
            if provider == XAi {
                assert_eq!(body["store"], false);
            } else {
                assert_eq!(body["messages"][0]["role"], "system");
                let limit = if provider == Ollama {
                    "/options/num_predict"
                } else {
                    "/max_tokens"
                };
                assert_eq!(body.pointer(limit), Some(&json!(120)), "{provider:?}");
            }
        }
        for request in server.received_requests().await.unwrap() {
            if provider.requires_api_key() {
                assert_eq!(request.headers["authorization"], "Bearer original-api-key");
            } else {
                assert!(!request.headers.contains_key("authorization"));
            }
        }
    }
}

#[tokio::test]
async fn configured_servers_preserve_base_paths_and_optional_auth() {
    for (provider, route) in [
        (Provider::Ollama, "api/chat"),
        (Provider::LmStudio, "chat/completions"),
        (Provider::LlamaCpp, "chat/completions"),
        (Provider::OpenAiCompatible, "chat/completions"),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let mut store = fixture.open().await;
        let mut connection = create(provider, "Proxy");
        connection.endpoint = Some(url(&format!("{}/proxy/v1/", server.uri())));
        connection.credential = Some(key("proxy-api-key"));
        let id = store.create(connection).await.unwrap();
        Mock::given(method("POST"))
            .and(path(format!("/proxy/v1/{route}")))
            .and(header("authorization", "Bearer proxy-api-key"))
            .respond_with(chat_reply(provider, false))
            .expect(1)
            .mount(&server)
            .await;
        let request = TextGenerationRequest::new("gpt-4o-mini", "prompt");
        let answer = Client::new()
            .unwrap()
            .generate_text(&store, id, &request, &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(answer.metadata.estimated_cost_usd(), None);
    }
}

#[tokio::test]
async fn chat_refusal_and_truncated_local_stream_are_not_answers() {
    for (provider, body, expected) in [
        (Provider::OpenAiCompatible, sse(&[
            json!({"choices":[{"index":0,"delta":{"role":"assistant","refusal":"No"},"finish_reason":"stop"}]})
        ]), Error::Refused),
        (Provider::Ollama, ResponseTemplate::new(200).set_body_raw(
            r#"{"model":"chat","message":{"role":"assistant","content":"partial"},"done":true,"done_reason":"length"}"#,
            "application/x-ndjson"),Error::Truncated),
    ] {
        let server = MockServer::start().await;
        let fixture = Fixture::new();
        let (store,id,client) = setup(&fixture,&server,provider).await;
        Mock::given(method("POST")).respond_with(body).expect(1).mount(&server).await;
        let (send,_rx) = channel();
        let request = TextGenerationRequest::new("chat", "prompt");
        let error = client.generate_with_progress(&store,id,&request,&CancellationToken::new(),send).await.unwrap_err();
        assert_eq!(discriminant(&error),discriminant(&expected),"{provider:?}: {error}");
    }
}

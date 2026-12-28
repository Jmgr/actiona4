use std::{env::temp_dir, fs, future::pending, time::Duration};

use ai::{
    ConnectionRef, ConnectionScope, ConnectionSelection, ConnectionTarget, MOCK_GENERATION,
    Provider, TextGenerationRequest,
};
use tokio::time::sleep;
use uuid::Uuid;

use crate::{runtime::Runtime, scripting::Engine};

async fn reply(
    target: ConnectionTarget,
    request: TextGenerationRequest,
    progress: Option<ai::TextProgressHandler>,
) -> ai::Result<ai::Generation<String>> {
    let provider = match &target {
        ConnectionTarget::Provider(connection) => connection.provider,
        ConnectionTarget::Automatic { .. } => Provider::Anthropic,
    };
    let value = match request.prompt.as_str() {
        "stream" | "cancel stream" | "fail stream" | "burst" => {
            let mut emit = progress.expect("ai.text must stream");
            emit(ai::TextProgress {
                delta: "  hé".into(),
                elapsed: Duration::from_millis(5),
                output_tokens: None,
            });
            if request.prompt == "cancel stream" {
                return pending().await;
            }
            if request.prompt != "burst" {
                sleep(Duration::from_millis(20)).await;
            }
            if request.prompt == "fail stream" {
                return Err(ai::Error::Refused);
            }
            emit(ai::TextProgress {
                delta: "llo".into(),
                elapsed: Duration::from_millis(10),
                output_tokens: Some(0),
            });
            emit(ai::TextProgress {
                delta: " 🌏".into(),
                elapsed: Duration::from_millis(15),
                output_tokens: Some(3),
            });
            Ok("  héllo 🌏".into())
        }
        "default" => {
            assert_eq!(
                target,
                ConnectionTarget::Automatic {
                    connection: ConnectionScope::Any
                }
            );
            assert!(request.model.is_empty());
            assert!(request.system_instructions.is_none());
            Ok("  hello\n".into())
        }
        "local" => {
            assert_eq!(
                target,
                ConnectionTarget::Automatic {
                    connection: ConnectionScope::Local
                }
            );
            Ok("local".into())
        }
        "json" => {
            assert!(progress.is_none());
            assert_eq!(request.model, "model-id");
            assert!(
                request
                    .system_instructions
                    .as_ref()
                    .unwrap()
                    .starts_with("Metric\n\nReturn exactly")
            );
            Ok(r#"{"data":[null, 4, "été", true], "__proto__":{"custom":true}}"#.into())
        }
        "null" => Ok("null".into()),
        "invalid JSON" => Ok("private content".into()),
        "roundtrip" => Ok("42".into()),
        "cloud" => {
            assert_eq!(
                target,
                ConnectionTarget::Automatic {
                    connection: ConnectionScope::Cloud
                }
            );
            Ok("cloud".into())
        }
        "provider" => {
            assert_eq!(
                target,
                ConnectionTarget::Provider(ConnectionRef {
                    provider: Provider::Gemini,
                    selection: ConnectionSelection::Any
                })
            );
            Ok("provider".into())
        }
        "named" => {
            assert!(progress.is_none());
            assert_eq!(
                target,
                ConnectionTarget::Provider(ConnectionRef {
                    provider: Provider::OpenAi,
                    selection: ConnectionSelection::Named("Work".into())
                })
            );
            assert_eq!(request.model, "model-id");
            assert_eq!(request.temperature, Some(0.25));
            assert_eq!(request.max_output_tokens, Some(128));
            assert!(
                request
                    .system_instructions
                    .unwrap()
                    .starts_with("Metric\n\nReturn only a single finite number.")
            );
            Ok("  -2.5e2\n".into())
        }
        "pending" => pending().await,
        "failure" => Err(ai::Error::Authentication),
        "bad number" => Ok("private content 123 m".into()),
        _ => panic!("unexpected generation"),
    }?;
    let named = request.prompt == "named";
    Ok(ai::Generation {
        value,
        metadata: ai::GenerationMetadata {
            provider,
            model: if request.model.is_empty() {
                "default-model".into()
            } else {
                request.model
            },
            duration: Duration::from_millis(125),
            response_model: named.then(|| "snapshot".into()),
            response_id: named.then(|| "response-id".into()),
            usage: if named {
                ai::Usage::new()
                    .input_tokens(12)
                    .output_tokens(3)
                    .total_tokens(15)
                    .cached_input_tokens(0)
                    .cache_creation_input_tokens(2)
                    .reasoning_tokens(1)
                    .tool_use_prompt_tokens(4)
                    .cost(ai::Cost::from_total(0.00012))
            } else {
                ai::Usage::new()
            },
        },
    })
}

#[test]
fn generation_returns_values_with_metadata_and_resolves_options() {
    Runtime::test_with_script_engine(|engine| async move {
        MOCK_GENERATION.scope(|target, request, progress| Box::pin(reply(target.clone(), request, progress)), async {
            assert!(engine.eval_async::<bool>(r#"
                const local = await ai.text("local", { scope: AiScope.Local });
                const text = await ai.text("default");
                const cloud = await ai.text("cloud", { scope: AiScope.Cloud });
                const provider = await ai.text("provider", { provider: AiProvider.Gemini });
                const amount = await ai.number("named", {
                    provider: AiProvider.OpenAI, account: "Work", model: " model-id ",
                    systemInstructions: "Metric", temperature: 0.25, maxOutputTokens: 128,
                    timeout: "5s"
                });
                local.value === "local" && text.value === "  hello\n" && cloud.value === "cloud" &&
                provider.value === "provider" && amount.value === -250 &&
                text.provider === AiProvider.Anthropic && text.model === "default-model" &&
                !("responseModel" in text) && !("responseId" in text) &&
                Object.keys(text.usage).length === 0 && provider.provider === AiProvider.Gemini &&
                amount.provider === AiProvider.OpenAI && amount.model === "model-id" &&
                amount.responseModel === "snapshot" && amount.responseId === "response-id" &&
                amount.durationMs === 125 && amount.usage.inputTokens === 12 &&
                amount.usage.outputTokens === 3 && amount.usage.totalTokens === 15 &&
                amount.usage.cachedInputTokens === 0 && amount.usage.reasoningTokens === 1 &&
                amount.usage.cacheCreationInputTokens === 2 && amount.usage.toolUsePromptTokens === 4 &&
                amount.usage.estimatedCostUsd === 0.00012
            "#).await.unwrap());
        }).await;
    });
}

#[test]
fn generation_handles_failures_deadlines_and_cancellation() {
    Runtime::test_with_script_engine(|engine| async move {
        MOCK_GENERATION.scope(|target, request, progress| Box::pin(reply(target.clone(), request, progress)), async {
            for (source, expected) in [
                ("await ai.text('failure')", "401"),
                ("await ai.json('invalid JSON')", "single JSON value"),
                ("await ai.json('roundtrip', { schema: { type: 'string' } })", "does not match"),
                ("await ai.json('roundtrip', { schema: false })", "does not match"),
                ("await ai.json('invalid', { nativeSchema: true })", "requires a JSON Schema object"),
                ("await ai.json('invalid', { schema: { type: 'bad' } })", "Draft 2020-12"),
                ("await ai.json('pending', {timeout: 5})", "timed out"),
                ("const job = ai.json('pending'); job.cancel(); await job", "Cancelled"),
                ("await ai.number('bad number')", "single finite number"),
                ("await ai.number('pending', {timeout: 5})", "timed out"),
                ("const operation = ai.text('pending'); operation.cancel(); await operation", "Cancelled"),
                ("const controller = new AbortController(); const job = ai.number('pending', { signal: controller.signal }); controller.abort(); await job", "Cancelled"),
                ("await ai.text('invalid', { provider: AiProvider.Anthropic, scope: AiScope.Any })", "provider and scope"),
                ("await ai.text('invalid', { account: 'Work' })", "requires a provider"),
                ("await ai.text('invalid', { maxOutputTokens: 1.5 })", "positive integer"),
            ] {
                let script = format!("try {{ {source}; }} catch (error) {{ String(error); }}");
                let error = engine.eval_async::<String>(&script).await.unwrap();
                assert!(error.contains(expected), "{source}: {error}");
                assert!(!error.contains("private content"));
            }
        }).await;
    });
}

#[test]
fn text_progress_is_optional_and_independent_of_completion() {
    Runtime::test_with_script_engine(|engine| async move {
        MOCK_GENERATION.scope(|target, request, progress| Box::pin(reply(target.clone(), request, progress)), async {
            assert!(engine.eval_async::<bool>(r#"
                const task = ai.text("stream");
                const events = [];
                for await (const update of task) events.push(update);
                const result = await task;
                events.length >= 2 && events[0].delta === "  hé" && events[0].elapsedMs === 5 &&
                    !("outputTokens" in events[0]) && events.map(p => p.delta).join("") === result.value &&
                    events.at(-1).outputTokens === 3 && events.at(-1).elapsedMs === 15
            "#).await.unwrap());
            assert!(engine.eval_async::<bool>(r#"
                const burst = ai.text("burst");
                const complete = await burst;
                const queued = [];
                for await (const progress of burst) queued.push(progress);
                queued.length === 1 && queued[0].delta === complete.value &&
                    queued[0].outputTokens === 3
            "#).await.unwrap());
            assert!(engine.eval_async::<bool>(r#"
                const early = ai.text("stream");
                for await (const progress of early) break;
                (await early).value === "  héllo 🌏"
            "#).await.unwrap());
        }).await;
    });
}

#[test]
fn text_progress_closes_on_failure_and_cancellation() {
    Runtime::test_with_script_engine(|engine| async move {
        MOCK_GENERATION
            .scope(
                |target, request, progress| Box::pin(reply(target.clone(), request, progress)),
                async {
                    // Start each request in the scoped task. QuickJS can resume the
                    // script on its background driver after an await.
                    for (mode, expected) in [
                        ("refuse", "refused"),
                        ("cancel", "Cancelled"),
                        ("abort", "Cancelled"),
                        ("timeout", "timed out"),
                    ] {
                        let script = format!(
                            r#"
                    {{
                        const mode = "{mode}";
                        const controller = new AbortController();
                        const task = ai.text(mode === "refuse" ? "fail stream" : "cancel stream", {{
                            signal: controller.signal, timeout: mode === "timeout" ? 30 : 1000
                        }});
                        let seen = false;
                        for await (const p of task) {{
                            seen = p.delta === "  hé";
                            if (mode === "cancel") task.cancel();
                            if (mode === "abort") controller.abort();
                        }}
                        let message = "";
                        try {{ await task; }} catch (error) {{ message = String(error); }}
                        seen ? message : "missing progress"
                    }}
                "#
                        );
                        let error = engine.eval_async::<String>(&script).await.unwrap();
                        assert!(error.contains(expected), "{mode}: {error}");
                    }
                },
            )
            .await;
    });
}

#[test]
fn generation_preserves_each_provider_in_result_metadata() {
    Runtime::test_with_script_engine(|engine| async move {
        MOCK_GENERATION.scope(|target, request, progress| Box::pin(reply(target.clone(), request, progress)), async {
            assert!(engine.eval_async::<bool>(r#"
                const providers = [AiProvider.Groq, AiProvider.DeepSeek, AiProvider.XAI, AiProvider.Mistral, AiProvider.OpenRouter, AiProvider.Ollama, AiProvider.LMStudio, AiProvider.LlamaCpp, AiProvider.OpenAICompatible];
                const results = await Promise.all(providers.map(provider =>
                    ai.number("roundtrip", { provider, account: "Work" })
                ));
                results.every((r, i) => r.value === 42 && r.provider === providers[i])
            "#).await.unwrap());
        }).await;
    });
}

#[test]
fn json_results_are_native_values_with_metadata() {
    Runtime::test_with_script_engine(|engine| async move {
        MOCK_GENERATION
            .scope(
                |target, request, progress| Box::pin(reply(target.clone(), request, progress)),
                async {
                    assert!(
                        engine
                            .eval_async::<bool>(
                                r#"
                const task = ai.json("json", {
                    provider: AiProvider.Gemini, model: "model-id", systemInstructions: "Metric",
                    schema: {type:"object", required:["data"]}, nativeSchema: true
                });
                const result = await task;
                const obj = result.value;
                const scalar = await ai.json("roundtrip", {schema: {type: "number", minimum: 40}});
                const nil = await ai.json("null", {schema: true});
                !(Symbol.asyncIterator in task) && result.model === "model-id" &&
                result.provider === AiProvider.Gemini && result.durationMs === 125 &&
                Array.isArray(obj.data) && obj.data[0] === null && obj.data[1] === 4 &&
                obj.data[2] === "été" && obj.data[3] === true &&
                Object.prototype.hasOwnProperty.call(obj, "__proto__") &&
                Object.getPrototypeOf(obj) === Object.prototype && obj.__proto__.custom === true &&
                scalar.value === 42 && nil.value === null
            "#
                            )
                            .await
                            .unwrap()
                    );
                },
            )
            .await;
    });
}

#[test]
fn image_decoder_checks_dimensions_before_publishing() {
    use std::io::Cursor;

    use image::{DynamicImage, ImageFormat};

    for (width, height) in [(8193, 1), (1, 8193), (8192, 1)] {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(width, height)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        assert_eq!(
            super::decode_image(out.get_ref()).is_ok(),
            width <= 8192 && height <= 8192
        );
    }
}

async fn image_reply(
    target: ConnectionTarget,
    request: ai::ImageGenerationRequest,
) -> ai::Result<ai::Generation<Vec<u8>>> {
    if request.prompt == "landscape" {
        assert_eq!(request.aspect_ratio, ai::ImageAspectRatio::Landscape);
        assert_eq!(request.size.as_deref(), Some("2K"));
        assert!(request.quality.is_none());
        assert_eq!(request.model, "model-id");
        assert!(
            matches!(&target, ConnectionTarget::Provider(ConnectionRef {provider: Provider::Gemini, selection: ConnectionSelection::Named(name)}) if name == "Work")
        );
    } else if request.prompt == "custom" {
        assert_eq!(request.size.as_deref(), Some("2048x1152"));
        assert_eq!(request.quality.as_deref(), Some("high"));
    } else {
        assert_eq!(request.aspect_ratio, ai::ImageAspectRatio::Square);
        assert!(request.model.is_empty());
    }
    let value = match request.prompt.as_str() {
        "pending" => return pending().await,
        "invalid" => vec![1, 2, 3],
        _ => include_bytes!("../../../test-data/fill_color_green.png").to_vec(),
    };
    Ok(ai::Generation {
        value,
        metadata: ai::GenerationMetadata {
            provider: match target {
                ConnectionTarget::Provider(account) => account.provider,
                ConnectionTarget::Automatic { .. } => Provider::Gemini,
            },
            model: request.model,
            response_model: None,
            response_id: Some("image-id".into()),
            duration: Duration::from_millis(42),
            usage: ai::Usage::default(),
        },
    })
}

async fn check_image_task(engine: Engine) {
    let path = temp_dir().join(format!("actiona-{}.png", Uuid::new_v4()));
    // After an asynchronous decode, QuickJS can resume on a different task.
    // Start each request in its own evaluation under the task-local mock.
    assert!(engine.eval_async::<bool>(r#"
        const custom = await ai.image("custom", {provider: AiProvider.OpenAI, size: "2048x1152", quality: "high"});
        custom.value instanceof Image
    "#).await.unwrap());
    let script = r#"
                const result = await ai.image("landscape", {
                    provider: AiProvider.Gemini, account: "Work", model: "model-id",
                    aspectRatio: AiImageAspectRatio.Landscape, size: "2K"
                });
                const img = result.value;
                await img.save(PATH);
                const saved = await Image.load(PATH);
                img instanceof Image && saved.equals(img) && img.width === 495 && img.height === 464 &&
                    !img.clone().invertColors().equals(img) && result.model === "model-id" &&
                    result.responseId === "image-id" && result.durationMs === 42 &&
                    result.usage.estimatedCostUsd === undefined
            "#.replace("PATH", &serde_json::to_string(&path).unwrap());
    let result = engine.eval_async::<bool>(&script).await;
    let _ = fs::remove_file(path);
    assert!(result.unwrap());
    for (source, message) in [
        ("await ai.image('invalid')", "invalid or oversized image"),
        ("await ai.image('pending', {timeout: 5})", "timed out"),
        (
            "const job = ai.image('pending'); job.cancel(); await job",
            "Cancelled",
        ),
    ] {
        let error = engine.eval_async::<()>(source).await.unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn image_task_returns_an_editable_image_and_handles_failure_and_cancellation() {
    Runtime::test_with_script_engine(|engine| async move {
        ai::MOCK_IMAGE_GENERATION
            .scope(
                |target, request| Box::pin(image_reply(target.clone(), request)),
                check_image_task(engine),
            )
            .await;
    });
}

#![allow(clippy::needless_pass_by_value)]

use ai::{
    ConnectionRef, ConnectionScope, ConnectionSelection, ConnectionTarget, Provider,
    TextGenerationRequest,
};
use macros::{FromJsObject, FromSerde, IntoSerde, js_class, js_enum, js_methods, options};
use num_traits::ToPrimitive as _;
use rquickjs::{
    Ctx, Exception, FromJs, IntoJs, JsLifetime, Promise, Result, Value,
    class::{Trace, Tracer},
    prelude::Opt,
};
use serde::{Deserialize, Serialize};
use strum::EnumIter;
use tokio::{sync::mpsc::UnboundedReceiver, time::timeout};
use tokio_util::sync::CancellationToken;

use super::progress::{self, PendingProgress};
use crate::{
    IntoJSError,
    api::js::{
        abort_controller::JsAbortSignal,
        classes::{SingletonClass, register_enum},
        duration::JsDuration,
        task::{progress_task_with_token, task_with_token},
    },
    error::CommonError,
};

/// Available generation providers. Image generation supports OpenAI, Gemini and XAI.
///
/// @category AI
#[derive(Clone, Copy, Debug, Deserialize, EnumIter, FromSerde, Serialize)]
#[js_enum]
pub enum JsAiProvider {
    /// @rename OpenAI
    #[serde(rename = "OpenAI")]
    OpenAi,
    Anthropic,
    Gemini,
    Groq,
    DeepSeek,
    /// @rename XAI
    #[serde(rename = "XAI")]
    XAi,
    Mistral,
    OpenRouter,
    Ollama,
    /// @rename LMStudio
    #[serde(rename = "LMStudio")]
    LmStudio,
    LlamaCpp,
    /// @rename OpenAICompatible
    #[serde(rename = "OpenAICompatible")]
    OpenAiCompatible,
}

impl From<JsAiProvider> for Provider {
    fn from(provider: JsAiProvider) -> Self {
        match provider {
            JsAiProvider::OpenAi => Self::OpenAi,
            JsAiProvider::Anthropic => Self::Anthropic,
            JsAiProvider::Gemini => Self::Gemini,
            JsAiProvider::Groq => Self::Groq,
            JsAiProvider::DeepSeek => Self::DeepSeek,
            JsAiProvider::XAi => Self::XAi,
            JsAiProvider::Mistral => Self::Mistral,
            JsAiProvider::OpenRouter => Self::OpenRouter,
            JsAiProvider::Ollama => Self::Ollama,
            JsAiProvider::LmStudio => Self::LmStudio,
            JsAiProvider::LlamaCpp => Self::LlamaCpp,
            JsAiProvider::OpenAiCompatible => Self::OpenAiCompatible,
        }
    }
}

/// Token counts include their breakdowns. Missing counters were unavailable.
/// @category AI
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsAiUsage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
    /// Input tokens read from the provider's cache.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_input_tokens: Option<u64>,
    /// Input tokens written to the provider's cache.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_tokens: Option<u64>,
    /// Output tokens spent on reasoning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
    /// Input tokens added by provider tools.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_prompt_tokens: Option<u64>,
    /// Estimated USD at local catalogue token rates. Actual charges can differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_cost_usd: Option<f64>,
}

/// Details of a completed generation.
/// @category AI
#[derive(IntoSerde, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsAiMetadata {
    pub provider: JsAiProvider,
    /// Model sent to the provider after resolving defaults.
    pub model: String,
    /// Model identifier returned by the provider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_id: Option<String>,
    /// Milliseconds spent calling the model, including request encoding and response decoding.
    pub duration_ms: f64,
    pub usage: JsAiUsage,
}

impl TryFrom<ai::GenerationMetadata> for JsAiMetadata {
    type Error = ai::Error;

    fn try_from(metadata: ai::GenerationMetadata) -> ai::Result<Self> {
        let provider = match metadata.provider {
            Provider::OpenAi => JsAiProvider::OpenAi,
            Provider::Anthropic => JsAiProvider::Anthropic,
            Provider::Gemini => JsAiProvider::Gemini,
            Provider::Groq => JsAiProvider::Groq,
            Provider::DeepSeek => JsAiProvider::DeepSeek,
            Provider::XAi => JsAiProvider::XAi,
            Provider::Mistral => JsAiProvider::Mistral,
            Provider::OpenRouter => JsAiProvider::OpenRouter,
            Provider::Ollama => JsAiProvider::Ollama,
            Provider::LmStudio => JsAiProvider::LmStudio,
            Provider::LlamaCpp => JsAiProvider::LlamaCpp,
            Provider::OpenAiCompatible => JsAiProvider::OpenAiCompatible,
            Provider::ComfyUi => return Err(ai::Error::UnsupportedTextProvider),
        };
        let estimated_cost_usd = metadata.estimated_cost_usd();
        let usage = metadata.usage;
        Ok(Self {
            provider,
            model: metadata.model,
            response_model: metadata.response_model,
            response_id: metadata.response_id,
            duration_ms: metadata.duration.as_secs_f64() * 1000.0,
            usage: JsAiUsage {
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                total_tokens: usage.total_tokens,
                cached_input_tokens: usage.cached_input_tokens,
                cache_creation_input_tokens: usage.cache_creation_input_tokens,
                reasoning_tokens: usage.reasoning_tokens,
                tool_use_prompt_tokens: usage.tool_use_prompt_tokens,
                estimated_cost_usd,
            },
        })
    }
}

/// A validated answer and its generation metadata.
/// @category AI
/// @generic
/// @extends AiMetadata
pub struct JsAiResult<T> {
    /// @type T
    pub value: T,
    /// @skip
    pub metadata: JsAiMetadata,
}

impl<'js, T: IntoJs<'js>> IntoJs<'js> for JsAiResult<T> {
    fn into_js(self, ctx: &Ctx<'js>) -> Result<Value<'js>> {
        let metadata = self.metadata.into_js(ctx)?;
        let result = metadata
            .as_object()
            .ok_or_else(|| Exception::throw_type(ctx, "Invalid AI metadata"))?;
        result.set("value", self.value)?;
        Ok(metadata)
    }
}

/// A validated JSON value, shared with the visual action's wait output.
/// @skip
pub struct JsJsonValue(pub serde_json::Value);

impl<'js> IntoJs<'js> for JsJsonValue {
    fn into_js(self, ctx: &Ctx<'js>) -> Result<Value<'js>> {
        // Parse as JSON so keys such as __proto__ are ordinary own properties.
        let bytes = serde_json::to_vec(&self.0)
            .map_err(|_| Exception::throw_message(ctx, "Cannot encode generated JSON"))?;
        ctx.json_parse(bytes)
    }
}

/// @skip
pub struct JsJsonSchema(String);

impl<'js> FromJs<'js> for JsJsonSchema {
    fn from_js(ctx: &Ctx<'js>, value: Value<'js>) -> Result<Self> {
        let invalid = || Exception::throw_type(ctx, "Expected a JSON Schema object or boolean");
        if !value.is_bool() && (!value.is_object() || value.is_array()) {
            return Err(invalid());
        }
        let json = ctx.json_stringify(value)?.ok_or_else(invalid)?;
        Ok(Self(json.to_string()?))
    }
}

/// Provisional text from a running generation. Await the task for the validated answer.
/// @category AI
#[derive(IntoSerde, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsAiProgress {
    /// New visible text since the previous update.
    pub delta: String,
    /// Milliseconds since the model call started.
    pub elapsed_ms: f64,
    /// Cumulative output tokens, when reported by the provider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
}

/// Restrict automatic selection to a group of saved connections.
/// @category AI
#[derive(Clone, Copy, Debug, Deserialize, EnumIter, FromSerde, Serialize)]
#[js_enum]
pub enum JsAiScope {
    /// Use the matching default for any connection.
    Any,
    /// Use the matching cloud default.
    Cloud,
    /// Only select a connection on this computer (loopback). Never fall back to the cloud.
    Local,
}

/// Connection and task options shared by all generation methods.
/// @category AI
#[options]
#[derive(FromJsObject)]
pub struct JsAiGenerationOptions {
    /// Use this provider's default account unless `account` is specified.
    pub provider: Option<JsAiProvider>,
    /// Name of a saved account. Requires `provider`.
    pub account: Option<String>,
    /// Automatic selection scope. Cannot be combined with `provider` or `account`.
    pub scope: Option<JsAiScope>,
    /// Model ID. Omit or leave blank to use the saved connection's default for this type of generation.
    pub model: Option<String>,
    /// Time limit for the entire operation, in milliseconds or as a duration such as `"30s"`.
    pub timeout: Option<JsDuration>,
    /// Abort signal to cancel the operation.
    pub signal: Option<JsAbortSignal>,
}

/// Options shared by `ai.text`, `ai.number` and `ai.json`.
/// @category AI
/// @extends AiGenerationOptions
#[options]
#[derive(FromJsObject)]
pub struct JsAiOptions {
    /// @skip
    pub common: JsAiGenerationOptions,
    /// Instructions for the model, separate from the prompt.
    pub system_instructions: Option<String>,
    /// Nonnegative sampling temperature. Omit for the provider's default.
    pub temperature: Option<f64>,
    /// Maximum number of output tokens, as a positive integer.
    pub max_output_tokens: Option<f64>,
}

/// Shape of a generated image. Exact pixel dimensions depend on the provider.
/// @category AI
#[derive(Clone, Copy, Debug, Default, Deserialize, EnumIter, FromSerde, Serialize)]
#[js_enum]
pub enum JsAiImageAspectRatio {
    /// 1:1
    #[default]
    Square,
    /// 3:2
    Landscape,
    /// 2:3
    Portrait,
    /// 16:9
    Wide,
    /// 9:16
    Tall,
    /// 4:3
    Classic,
    /// 3:4
    Vertical,
    /// 21:9
    Ultrawide,
}

impl From<JsAiImageAspectRatio> for ai::ImageAspectRatio {
    fn from(value: JsAiImageAspectRatio) -> Self {
        match value {
            JsAiImageAspectRatio::Square => Self::Square,
            JsAiImageAspectRatio::Landscape => Self::Landscape,
            JsAiImageAspectRatio::Portrait => Self::Portrait,
            JsAiImageAspectRatio::Wide => Self::Wide,
            JsAiImageAspectRatio::Tall => Self::Tall,
            JsAiImageAspectRatio::Classic => Self::Classic,
            JsAiImageAspectRatio::Vertical => Self::Vertical,
            JsAiImageAspectRatio::Ultrawide => Self::Ultrawide,
        }
    }
}

/// Options for generating one image through OpenAI, Gemini or xAI.
/// @category AI
/// @extends AiGenerationOptions
#[options]
#[derive(FromJsObject)]
pub struct JsAiImageOptions {
    /// @skip
    pub common: JsAiGenerationOptions,
    /// Requested shape of the generated image.
    #[default(JsAiImageAspectRatio::Square, ts = "AiImageAspectRatio.Square")]
    pub aspect_ratio: JsAiImageAspectRatio,
    /// OpenAI accepts "auto" or pixel dimensions such as "1536x1024", overriding aspectRatio.
    /// Gemini accepts "512", "1K", "2K" or "4K". xAI accepts "1K" or "2K".
    pub size: Option<String>,
    /// OpenAI supports model-dependent quality levels. xAI supports auto, low and medium
    /// on compatible models. Omit for Gemini or to use the provider default.
    /// @type "auto" | "low" | "medium" | "high" | "xhigh" | "max"
    pub quality: Option<String>,
}

/// Options for generating a complete JSON value.
/// @category AI
/// @extends AiOptions
#[options]
#[derive(FromJsObject)]
pub struct JsAiJsonOptions {
    /// @skip
    pub common: JsAiOptions,
    /// Optional, self-contained Draft 2020-12 JSON Schema. Validation runs locally.
    /// @type Record<string, unknown> | boolean
    pub schema: Option<JsJsonSchema>,
    /// Send an object schema through the provider's native structured output API.
    /// Unsupported requests fail without retrying.
    #[default(false)]
    pub native_schema: bool,
}

impl JsAiGenerationOptions {
    fn target(&mut self, ctx: &Ctx<'_>) -> Result<ConnectionTarget> {
        match (self.provider, self.account.take(), self.scope) {
            (Some(_), _, Some(_)) => Err(Exception::throw_type(
                ctx,
                "Cannot combine provider and scope",
            )),
            (None, Some(_), _) => Err(Exception::throw_type(ctx, "An account requires a provider")),
            (Some(provider), account, None) => {
                if account.as_ref().is_some_and(|name| name.trim().is_empty()) {
                    return Err(Exception::throw_type(ctx, "Account name cannot be empty"));
                }
                Ok(ConnectionTarget::Provider(ConnectionRef {
                    provider: provider.into(),
                    selection: account.map_or(ConnectionSelection::Any, ConnectionSelection::Named),
                }))
            }
            (None, None, scope) => Ok(ConnectionTarget::Automatic {
                connection: match scope {
                    Some(JsAiScope::Cloud) => ConnectionScope::Cloud,
                    Some(JsAiScope::Local) => ConnectionScope::Local,
                    Some(JsAiScope::Any) | None => ConnectionScope::Any,
                },
            }),
        }
    }

    fn task<'js, R: 'js, T: IntoJs<'js> + 'js>(
        mut self,
        ctx: Ctx<'js>,
        request: R,
        updates: Option<UnboundedReceiver<PendingProgress>>,
        generate: impl AsyncFnOnce(
            &ConnectionTarget,
            R,
            &CancellationToken,
        ) -> ai::Result<ai::Generation<T>>
        + 'js,
    ) -> Result<Promise<'js>> {
        let target = self.target(&ctx)?;
        let run = async move |ctx: Ctx<'js>, token: CancellationToken| {
            let operation = generate(&target, request, &token);
            let result = match self.timeout {
                Some(limit) => timeout(limit.0, operation)
                    .await
                    .unwrap_or(Err(ai::Error::Timeout)),
                None => operation.await,
            };
            let result = result
                .and_then(|result| {
                    Ok(JsAiResult {
                        value: result.value,
                        metadata: result.metadata.try_into()?,
                    })
                })
                .map_err(|error| match error {
                    ai::Error::Cancelled => CommonError::Cancelled.into_js(&ctx),
                    _ => Exception::throw_message(&ctx, &error.to_string()),
                })?;
            result.into_js(&ctx)
        };
        match updates {
            Some(rx) => {
                progress_task_with_token::<_, _, _, _, _, JsAiProgress>(ctx, self.signal, rx, run)
            }
            None => task_with_token(ctx, self.signal, run),
        }
    }
}

impl JsAiOptions {
    fn generate<'js, T: IntoJs<'js> + 'js>(
        mut self,
        ctx: Ctx<'js>,
        prompt: String,
        updates: Option<UnboundedReceiver<PendingProgress>>,
        generate: impl AsyncFnOnce(
            &ConnectionTarget,
            TextGenerationRequest,
            &CancellationToken,
        ) -> ai::Result<ai::Generation<T>>
        + 'js,
    ) -> Result<Promise<'js>> {
        // QuickJS's integer conversion truncates fractional values.
        let max_output_tokens = self
            .max_output_tokens
            .map(|limit| {
                limit
                    .to_u32()
                    .filter(|&value| value > 0 && limit.fract() == 0.0)
                    .ok_or_else(|| {
                        Exception::throw_range(&ctx, "maxOutputTokens must be a positive integer")
                    })
            })
            .transpose()?;
        let mut request =
            TextGenerationRequest::new(self.common.model.take().unwrap_or_default(), prompt);
        request.system_instructions = self.system_instructions;
        request.temperature = self.temperature;
        request.max_output_tokens = max_output_tokens;
        self.common.task(ctx, request, updates, generate)
    }
}

/// Generate answers using saved AI connections. Calls may incur provider charges.
/// Configure accounts in Settings → AI or with `actiona-run ai`.
/// If AI is disabled, all methods reject without contacting a provider.
///
/// @category AI
/// @singleton
#[derive(Debug, Default, JsLifetime)]
#[js_class]
pub struct JsAi {}

impl<'js> Trace<'js> for JsAi {
    fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}

impl<'js> SingletonClass<'js> for JsAi {
    fn register_dependencies(ctx: &Ctx<'js>) -> Result<()> {
        register_enum::<JsAiProvider>(ctx)?;
        register_enum::<JsAiImageAspectRatio>(ctx)?;
        register_enum::<JsAiScope>(ctx)
    }
}

#[js_methods]
impl JsAi {
    /// Generate a text response to a prompt.
    /// ```ts
    /// const { value, usage } = await ai.text("Explain photosynthesis.");
    /// const { value: summary } = await ai.text("Describe the water cycle.", {
    ///     scope: AiScope.Cloud,
    ///     systemInstructions: "Use two sentences.",
    ///     maxOutputTokens: 200,
    /// });
    /// ```
    /// Iterate the task for provisional text. A failure ends iteration and rejects the task.
    /// Always await the task to validate the answer. Breaking out of the loop keeps it running.
    /// ```ts
    /// const task = ai.text("Explain gravity.");
    /// for await (const progress of task) {
    ///     print(progress.delta);
    /// }
    /// const result = await task;
    /// ```
    /// @returns ProgressTask<AiResult<string>, AiProgress>
    pub fn text<'js>(
        &self,
        ctx: Ctx<'js>,
        prompt: String,
        options: Opt<JsAiOptions>,
    ) -> Result<Promise<'js>> {
        let (send, rx) = progress::channel();
        options.0.unwrap_or_default().generate(
            ctx,
            prompt,
            Some(rx),
            async move |target, request, token| ai::stream_text(target, request, token, send).await,
        )
    }

    /// Generate one image through OpenAI, Gemini or xAI. Omit the model to use
    /// the saved image model. Usage and cost fields may be unavailable.
    /// ```ts
    /// const { value: image } = await ai.image("A lighthouse at sunset", {
    ///     aspectRatio: AiImageAspectRatio.Landscape,
    /// });
    /// await image.save("sunset.png");
    /// ```
    /// @returns Task<AiResult<Image>>
    pub fn image<'js>(
        &self,
        ctx: Ctx<'js>,
        prompt: String,
        options: Opt<JsAiImageOptions>,
    ) -> Result<Promise<'js>> {
        let mut options = options.0.unwrap_or_default();
        let request = ai::ImageGenerationRequest {
            model: options.common.model.take().unwrap_or_default(),
            prompt,
            aspect_ratio: options.aspect_ratio.into(),
            size: options.size,
            quality: options.quality,
        };
        options
            .common
            .task(ctx, request, None, super::generate_image)
    }

    /// Generate a single JSON value, including arrays, scalars and null.
    /// Rejects invalid JSON and replies that do not match the supplied schema.
    /// ```ts
    /// const { value } = await ai.json("List three cities in France", {
    ///     schema: { type: "array", items: { type: "string" } },
    /// });
    /// if (Array.isArray(value)) print(value.join(", "));
    /// ```
    /// @returns Task<AiResult<Record<string, unknown> | unknown[] | string | number | boolean | null>>
    pub fn json<'js>(
        &self,
        ctx: Ctx<'js>,
        prompt: String,
        options: Opt<JsAiJsonOptions>,
    ) -> Result<Promise<'js>> {
        let options = options.0.unwrap_or_default();
        let json = ai::JsonOptions {
            schema: options.schema.map(|schema| schema.0),
            native_schema: options.native_schema,
        };
        options
            .common
            .generate(ctx, prompt, None, async move |target, request, token| {
                ai::generate_json(target, request, json, token)
                    .await
                    .map(|generation| generation.map(JsJsonValue))
            })
    }

    /// Generate a single finite number. Rejects replies with units or extra text.
    /// ```ts
    /// const { value: height } = await ai.number("How tall is the Eiffel Tower in metres?", {
    ///     provider: AiProvider.OpenAI,
    ///     account: "Personal",
    ///     timeout: "30s",
    /// });
    /// ```
    /// @returns Task<AiResult<number>>
    pub fn number<'js>(
        &self,
        ctx: Ctx<'js>,
        prompt: String,
        options: Opt<JsAiOptions>,
    ) -> Result<Promise<'js>> {
        options
            .0
            .unwrap_or_default()
            .generate(ctx, prompt, None, ai::generate_number)
    }
}

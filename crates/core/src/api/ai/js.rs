#![allow(clippy::needless_pass_by_value)]

use ai::{
    ConnectionRef, ConnectionScope, ConnectionSelection, ConnectionTarget, Provider,
    TextGenerationRequest,
};
use macros::{FromJsObject, FromSerde, IntoSerde, js_class, js_enum, js_methods, options};
use num_traits::ToPrimitive as _;
use rquickjs::{
    Ctx, Exception, JsLifetime, Promise, Result,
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

/// Providers that support text and number generation.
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
#[derive(Serialize)]
pub struct JsAiResult<T> {
    /// @type T
    pub value: T,
    /// @skip
    #[serde(flatten)]
    pub metadata: JsAiMetadata,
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
    /// Use the text generation default for any connection.
    Any,
    /// Use the cloud text generation default.
    Cloud,
    /// Only select a connection on this computer (loopback). Never fall back to the cloud.
    Local,
}

/// Options shared by `ai.text` and `ai.number`. Omit the connection options
/// to use the text generation default on this computer.
/// @category AI
#[options]
#[derive(FromJsObject)]
pub struct JsAiOptions {
    /// Use this provider's default account unless `account` is specified.
    pub provider: Option<JsAiProvider>,
    /// Name of a saved account. Requires `provider`.
    pub account: Option<String>,
    /// Automatic selection scope. Cannot be combined with `provider` or `account`.
    pub scope: Option<JsAiScope>,
    /// Model ID. Omit or leave blank to use the saved connection's text model.
    pub model: Option<String>,
    /// Instructions for the model, separate from the prompt.
    pub system_instructions: Option<String>,
    /// Nonnegative sampling temperature. Omit for the provider's default.
    pub temperature: Option<f64>,
    /// Maximum number of output tokens, as a positive integer.
    pub max_output_tokens: Option<f64>,
    /// Time limit for the entire operation, in milliseconds or as a duration such as `"30s"`.
    pub timeout: Option<JsDuration>,
    /// Abort signal to cancel the operation.
    pub signal: Option<JsAbortSignal>,
}

impl JsAiOptions {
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

    fn generate<'js, T: Serialize + 'js>(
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
        let target = self.target(&ctx)?;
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
        let request = TextGenerationRequest {
            model: self.model.unwrap_or_default(),
            prompt,
            system_instructions: self.system_instructions,
            temperature: self.temperature,
            max_output_tokens,
        };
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
            rquickjs_serde::to_value(ctx.clone(), &result)
                .map_err(|err| Exception::throw_message(&ctx, &err.to_string()))
        };
        match updates {
            Some(rx) => {
                progress_task_with_token::<_, _, _, _, _, JsAiProgress>(ctx, self.signal, rx, run)
            }
            None => task_with_token(ctx, self.signal, run),
        }
    }
}

/// Generate answers using saved AI connections. Calls may incur provider charges.
/// Configure accounts in Settings → AI or with `actiona-run ai`.
/// If AI is disabled, both methods reject without contacting a provider.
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

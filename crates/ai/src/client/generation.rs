use std::{error::Error as _, time::Instant};

use reqwest::header::HeaderValue;
use rig_core::{
    DynModel, Model, ProviderError,
    catalog::ModelFacts,
    completion::{AssistantContent, CompletionRequest, CompletionResponse, FinishReason},
    operation::Completion,
    providers::{
        anthropic::wire::AnthropicConfig,
        gemini::{GeminiConfig, completion::GenerateContent},
        ollama::{self, OllamaConfig},
        openai::{
            responses_api::wire::Responses,
            wire::{Chat, OpenAIConfig, Route},
        },
    },
    schemars,
};
use rig_reqwest::ReqwestClient;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use tracing::{Dispatch, instrument::WithSubscriber as _};

use super::{Client, Session, streaming};
use crate::{
    CloudCatalogue, ConnectionId, ConnectionStore, Error, Generation, GenerationMetadata, Provider,
    Result, TextProgressHandler,
};

/// One stateless text request. Prompt contents are deliberately excluded from diagnostics.
pub struct TextGenerationRequest {
    /// A provider model ID. The high-level generation functions resolve a blank
    /// value to the saved connection default before calling the client.
    pub model: String,
    pub prompt: String,
    pub system_instructions: Option<String>,
    pub temperature: Option<f64>,
    /// Omit for provider defaults. Claude requires a value and receives 4,096 when unset.
    pub max_output_tokens: Option<u32>,
    pub(crate) output_schema: Option<schemars::Schema>,
}

pub(super) fn validate_prompt(provider: Provider, model: &str, prompt: &str) -> Result<()> {
    // Gemini embeds the model ID in a single URL path segment.
    if model.trim().is_empty()
        || (provider == Provider::Gemini
            && !model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)))
    {
        return Err(Error::InvalidModel);
    }
    if prompt.trim().is_empty() {
        return Err(Error::EmptyPrompt);
    }
    Ok(())
}

impl TextGenerationRequest {
    pub fn new(model: impl Into<String>, prompt: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            prompt: prompt.into(),
            system_instructions: None,
            temperature: None,
            max_output_tokens: None,
            output_schema: None,
        }
    }

    pub(crate) fn append_instructions(&mut self, suffix: &str) {
        let instructions = self.system_instructions.get_or_insert_default();
        if !instructions.is_empty() {
            instructions.push_str("\n\n");
        }
        instructions.push_str(suffix);
    }

    fn validate(&self, provider: Provider) -> Result<()> {
        // Rig ignores output_schema for incompatible Chat dialects.
        if self.output_schema.is_some()
            && provider.dialect().is_some_and(|dialect| {
                dialect.quirks.completion_route == Route::Chat
                    && !dialect.quirks.supports_response_format
            })
        {
            return Err(Error::NativeSchemaUnsupported);
        }
        validate_prompt(provider, &self.model, &self.prompt)?;
        if self.temperature.is_some_and(|t| !t.is_finite() || t < 0.0) {
            return Err(Error::InvalidTemperature);
        }
        if self.max_output_tokens == Some(0) {
            return Err(Error::InvalidTokenLimit);
        }
        Ok(())
    }

    fn completion(&self, provider: Provider) -> CompletionRequest {
        let tokens = self
            .max_output_tokens
            .or_else(|| (provider == Provider::Anthropic).then_some(4096));
        let mut request = CompletionRequest::new(self.prompt.as_str())
            .output_schema(self.output_schema.clone())
            .temperature(self.temperature)
            .max_tokens(tokens.map(u64::from));
        if let Some(instructions) = &self.system_instructions
            && !instructions.trim().is_empty()
        {
            request = request.preamble(instructions);
        }
        request
    }
}

impl Client {
    /// Generate a complete answer using one saved connection and an explicit model.
    /// No discovery, retries or fallback. The caller controls the deadline and cancellation.
    pub async fn generate_text(
        &self,
        store: &ConnectionStore,
        id: ConnectionId,
        request: &TextGenerationRequest,
        cancel: &CancellationToken,
    ) -> Result<Generation<String>> {
        self.generate_with_progress(store, id, request, cancel, None)
            .await
    }

    pub(crate) async fn generate_with_progress(
        &self,
        store: &ConnectionStore,
        id: ConnectionId,
        request: &TextGenerationRequest,
        cancel: &CancellationToken,
        progress: Option<TextProgressHandler>,
    ) -> Result<Generation<String>> {
        cancel
            .run_until_cancelled(async {
                let provider = store.get(id)?.provider;
                request.validate(provider)?;
                if !provider.supports_text_generation() {
                    return Err(Error::UnsupportedTextProvider);
                }
                self.session(store, id)
                    .await?
                    .generate(request, progress)
                    .await
            })
            // Rig can log full messages at TRACE. Isolate each poll, including
            // request preparation and decoding, without a guard across awaits.
            .with_subscriber(Dispatch::none())
            .await
            .ok_or(Error::Cancelled)?
    }
}

impl Session<'_> {
    fn model(&self, id: &str, facts: ModelFacts, key: &str) -> Result<DynModel<Completion>> {
        // Keep malformed credentials distinguishable from unsupported model options.
        HeaderValue::from_str(key).map_err(|_| Error::InvalidCredential)?;
        let http = ReqwestClient::from(self.http.clone());
        let base = self.base.as_str();
        Ok(match self.provider {
            Provider::Anthropic => {
                let config = AnthropicConfig::new(key).with_base_url(base);
                Model::new(config.completion(id).with_facts(facts), http).erase()
            }
            Provider::Gemini => {
                let config = GeminiConfig::new(key).with_base_url(base);
                Model::new(GenerateContent::new(config, id).with_facts(facts), http).erase()
            }
            Provider::Ollama => {
                let config = OllamaConfig::new().with_base_url(base).with_api_key(key);
                Model::new(ollama::Chat::new(config, id), http).erase()
            }
            _ => {
                let dialect = self
                    .provider
                    .dialect()
                    .ok_or(Error::UnsupportedTextProvider)?;
                let config = OpenAIConfig::with_key(dialect, key).with_base_url(base);
                match config.completion_route() {
                    Route::Responses => {
                        let wire = Responses::new(config, id)
                            .with_store(false)
                            .with_facts(facts);
                        Model::new(wire, http).erase()
                    }
                    Route::Chat => {
                        Model::new(Chat::new(config, id).with_facts(facts), http).erase()
                    }
                }
            }
        })
    }

    async fn generate(
        &self,
        request: &TextGenerationRequest,
        progress: Option<TextProgressHandler>,
    ) -> Result<Generation<String>> {
        let facts = if self.provider.configurable_endpoint() {
            None
        } else {
            CloudCatalogue::cached()
                .await
                .pricing_facts(self.provider, &request.model)
        };
        let priced = facts.is_some();
        let key = self.key.as_ref().map_or("", |key| key.expose());
        let model = self.model(&request.model, facts.unwrap_or_default(), key)?;
        let completion = request.completion(self.provider);
        self.store.check_enabled().await?;
        let started = Instant::now();
        let mut preview = progress.map(|handler| streaming::Preview::new(handler, started));
        let mut response = if let Some(preview) = &mut preview {
            let stream = model
                .stream(completion)
                .map_err(|error| generation_error(&error))?;
            preview.read(stream, key).await?
        } else {
            model
                .call(completion)
                .await
                .map_err(|error| generation_error(&error))?
        };
        if self
            .provider
            .dialect()
            .is_some_and(|d| d.quirks.completion_route == Route::Responses)
        {
            check_openai_response(&response.raw)?;
        } else if let Some(choices) = response.raw["choices"].as_array()
            && choices.iter().any(|choice| {
                let message = &choice["message"];
                message["refusal"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty())
                    || message["content"]
                        .as_array()
                        .is_some_and(|parts| parts.iter().any(|part| part["type"] == "refusal"))
            })
        {
            return Err(Error::Refused);
        }
        let text = answer(&response)?;
        let response_model = response.origin.response_model;
        let response_id = response.origin.response_id;
        if self.reflects_key(&text)
            || self.reflects_key(&request.model)
            || response_model
                .as_deref()
                .is_some_and(|s| self.reflects_key(s))
            || response_id.as_deref().is_some_and(|s| self.reflects_key(s))
        {
            return Err(Error::InvalidResponse);
        }
        if let Some(preview) = preview {
            preview.finish();
        }
        if !priced {
            response.usage.cost = None;
        }
        Ok(Generation {
            value: text,
            metadata: GenerationMetadata {
                provider: self.provider,
                model: request.model.clone(),
                response_model,
                response_id,
                duration: started.elapsed(),
                usage: response.usage,
            },
        })
    }
}

// Only forward classifications. Rig errors may contain the request URL, headers or body.
pub(super) fn generation_error(error: &ProviderError) -> Error {
    if let Some(status) = error.provider_response_status()
        && !status.is_success()
    {
        return super::status_error(status);
    }
    if error
        .provider_response()
        .is_some_and(|response| response.refusal)
    {
        return Error::Refused;
    }
    match error {
        ProviderError::Http(http) => http
            .source()
            .and_then(|source| source.downcast_ref::<reqwest::Error>())
            .map_or(Error::Transport, super::transport_error),
        ProviderError::Request(_) | ProviderError::UnsupportedOption(_) => {
            Error::InvalidGenerationRequest
        }
        ProviderError::Stalled(_) => Error::Timeout,
        ProviderError::Url(_) => Error::InvalidEndpoint,
        _ => Error::InvalidResponse,
    }
}

// Rig treats a completed Responses refusal as assistant text and accepts
// missing status as a normal stop. Both are visible in Rig's raw document.
fn check_openai_response(body: &Value) -> Result<()> {
    if body["status"].as_str().is_none() {
        return Err(Error::InvalidResponse);
    }
    if let Some(items) = body["output"].as_array()
        && items.iter().any(|item| {
            item["content"].as_array().is_some_and(|parts| {
                parts
                    .iter()
                    .any(|part| part["type"] == "refusal" || part.get("refusal").is_some())
            })
        })
    {
        return Err(Error::Refused);
    }
    Ok(())
}

fn answer(response: &CompletionResponse) -> Result<String> {
    match response.finish_reason() {
        Some(FinishReason::Length) => return Err(Error::Truncated),
        Some(FinishReason::ContentFilter) => return Err(Error::Refused),
        Some(FinishReason::ToolCalls) => return Err(Error::UnexpectedOutput),
        Some(FinishReason::Stop) => {}
        None => return Err(Error::InvalidResponse),
        _ => return Err(Error::UnsupportedFinishReason),
    }
    if response.error.is_some() || response.aborted.is_some() {
        return Err(Error::InvalidResponse);
    }
    if !response.choice.iter().all(|block| {
        matches!(
            block,
            AssistantContent::Text(_) | AssistantContent::Reasoning(_)
        )
    }) {
        return Err(Error::UnexpectedOutput);
    }
    let result = response.text();
    if result.trim().is_empty() {
        return Err(Error::UnexpectedOutput);
    }
    Ok(result)
}

use std::time::Duration;

#[cfg(feature = "mock-generation")]
use futures_util::future::BoxFuture;
use tokio_util::sync::CancellationToken;

use crate::{
    Capability, Client, ConnectionStore, ConnectionTarget, Error, Provider, Result,
    TextGenerationRequest, UnlockPolicy, Usage,
};

/// Provisional visible text from one model call. Counts are cumulative when reported.
pub struct TextProgress {
    pub delta: String,
    pub elapsed: Duration,
    pub output_tokens: Option<u64>,
}

pub type TextProgressHandler = Box<dyn FnMut(TextProgress) + Send>;

/// A single completed generation and the metadata for that same request.
#[derive(Debug)]
pub struct Generation<T> {
    pub value: T,
    pub metadata: GenerationMetadata,
}

impl<T> Generation<T> {
    pub fn map<U>(self, convert: impl FnOnce(T) -> U) -> Generation<U> {
        Generation {
            value: convert(self.value),
            metadata: self.metadata,
        }
    }
}

#[derive(Debug)]
pub struct GenerationMetadata {
    pub provider: Provider,
    /// Model sent to the provider after resolving saved defaults.
    pub model: String,
    pub response_model: Option<String>,
    pub response_id: Option<String>,
    /// Time spent calling the model, including request encoding and response decoding.
    pub duration: Duration,
    pub usage: Usage,
}

impl GenerationMetadata {
    /// Standard token rates only. Omit partial estimates and unreported usage.
    #[must_use]
    pub fn estimated_cost_usd(&self) -> Option<f64> {
        self.usage.input_tokens?;
        self.usage.output_tokens?;
        self.usage
            .cost
            .as_ref()
            .filter(|cost| cost.is_complete() && cost.total.is_finite() && cost.total >= 0.0)
            .map(|cost| cost.total)
    }
}

const NUMBER_INSTRUCTIONS: &str = "Return only a single finite number. Use a decimal point when needed. \
    Do not include units, thousands separators, explanations or Markdown. \
    If the answer cannot be determined, return null.";

fn parse_number(text: &str) -> Result<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or(Error::InvalidGeneratedNumber)
}

#[cfg(feature = "mock-generation")]
tokio::task_local! {
    /// Scope a reply to one test task, without loading real user settings or credentials.
    pub static MOCK_GENERATION: fn(&ConnectionTarget, TextGenerationRequest, Option<TextProgressHandler>) -> BoxFuture<'static, Result<Generation<String>>>;
}

/// Generate text using a saved connection and its default model if no model was specified.
pub async fn generate_text(
    target: &ConnectionTarget,
    request: TextGenerationRequest,
    token: &CancellationToken,
) -> Result<Generation<String>> {
    generate(target, request, token, None).await
}

/// Report provisional text as it arrives. Only a successful return is a validated answer.
pub async fn stream_text(
    target: &ConnectionTarget,
    request: TextGenerationRequest,
    token: &CancellationToken,
    progress: impl FnMut(TextProgress) + Send + 'static,
) -> Result<Generation<String>> {
    generate(target, request, token, Some(Box::new(progress))).await
}

async fn generate(
    target: &ConnectionTarget,
    mut request: TextGenerationRequest,
    token: &CancellationToken,
    progress: Option<TextProgressHandler>,
) -> Result<Generation<String>> {
    token
        .run_until_cancelled(Box::pin(async {
            request.model = request.model.trim().to_owned();
            #[cfg(feature = "mock-generation")]
            if let Ok(reply) = MOCK_GENERATION.try_get() {
                return reply(target, request, progress).await;
            }
            let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
            Client::new()?
                .generate_for(&store, target, request, token, progress)
                .await
        }))
        .await
        .ok_or(Error::Cancelled)?
}

impl Client {
    pub(crate) async fn generate_for(
        &self,
        store: &ConnectionStore,
        target: &ConnectionTarget,
        mut request: TextGenerationRequest,
        token: &CancellationToken,
        progress: Option<TextProgressHandler>,
    ) -> Result<Generation<String>> {
        let connection = store.resolve_for(target, Capability::TextGeneration)?;
        if !connection.provider.supports_text_generation() {
            return Err(Error::UnsupportedTextProvider);
        }
        if request.model.is_empty() {
            request.model = connection
                .text_model
                .clone()
                .ok_or(Error::MissingTextModel)?;
        }
        self.generate_with_progress(store, connection.id, &request, token, progress)
            .await
    }
}

/// Generate one finite number. Reject units, explanations and other non-numeric replies.
pub async fn generate_number(
    target: &ConnectionTarget,
    mut request: TextGenerationRequest,
    token: &CancellationToken,
) -> Result<Generation<f64>> {
    request.append_instructions(NUMBER_INSTRUCTIONS);
    let Generation { value, metadata } = generate_text(target, request, token).await?;
    Ok(Generation {
        value: parse_number(&value)?,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_finite_number_is_accepted() {
        for (text, expected) in [("0", 0.0), (" -3.25\n", -3.25), ("1.2e3", 1200.0)] {
            assert_eq!(
                parse_number(text).unwrap().to_bits(),
                f64::to_bits(expected)
            );
        }
        for text in [
            "",
            "NaN",
            "inf",
            "-Infinity",
            "1e9999",
            "null",
            "4 m",
            "1,234",
            "3 4",
            "1+2",
            "The answer is 42",
        ] {
            let error = parse_number(text).unwrap_err();
            assert!(matches!(error, Error::InvalidGeneratedNumber), "{text}");
        }
    }
}

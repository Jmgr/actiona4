use std::{collections::BTreeSet, iter};

use action_definition::parameters::variable::Variable;
use actiona_core::api::ai::js::JsAiMetadata;
use ai::{Generation, TextGenerationRequest};
use rquickjs::IntoJs;

use crate::{ExecutionContext, ResolveParam, RunError, RunErrorKind, waitable::WaitOutput};

mod generate_image;
mod generate_json;
mod generate_number;
mod generate_text;
#[cfg(test)]
mod tests;

fn failure(error: ai::Error) -> RunError {
    RunError::new(match error {
        ai::Error::Cancelled => RunErrorKind::Canceled,
        other => RunErrorKind::Ai(other),
    })
}

struct Outputs {
    result: String,
    metadata: Option<String>,
}

impl Outputs {
    fn new(result: &Variable, metadata: &Variable) -> Result<Self, RunError> {
        let result = result.inner();
        let metadata = metadata.inner();
        if result.trim().is_empty() {
            return Err(RunError::new(RunErrorKind::MissingGenerationResult));
        }
        if result == metadata {
            return Err(RunError::new(RunErrorKind::DuplicateWaitResult(
                result.to_owned(),
            )));
        }
        Ok(Self {
            result: result.to_owned(),
            metadata: (!metadata.trim().is_empty()).then(|| metadata.to_owned()),
        })
    }

    fn into_output<T>(self, generated: Generation<T>) -> Result<WaitOutput, RunError>
    where
        T: for<'js> IntoJs<'js> + Send + 'static,
    {
        let output = WaitOutput::new().with_variable(self.result, generated.value);
        if let Some(name) = self.metadata {
            Ok(output.with_variable(
                name,
                JsAiMetadata::try_from(generated.metadata).map_err(failure)?,
            ))
        } else {
            Ok(output)
        }
    }

    fn destinations(&self) -> BTreeSet<String> {
        iter::once(&self.result)
            .chain(&self.metadata)
            .cloned()
            .collect()
    }
}

async fn resolve_request(
    context: &ExecutionContext,
    model: &impl ResolveParam<Option<String>>,
    prompt: &impl ResolveParam<String>,
    system_instructions: &impl ResolveParam<Option<String>>,
    temperature: &impl ResolveParam<Option<f64>>,
    max_output_tokens: &impl ResolveParam<Option<u32>>,
) -> Result<TextGenerationRequest, RunError> {
    let mut request = TextGenerationRequest::new(
        model.resolve(context).await?.unwrap_or_default(),
        prompt.resolve(context).await?,
    );
    request.system_instructions = system_instructions.resolve(context).await?;
    request.temperature = temperature.resolve(context).await?;
    request.max_output_tokens = max_output_tokens.resolve(context).await?;
    Ok(request)
}

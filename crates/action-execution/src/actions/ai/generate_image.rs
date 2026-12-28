use action_definition::{
    actions::{GenerateImage, generate_image::ImageAspectRatio},
    parameters::ParameterKind,
    post_run::PostRun,
};
use actiona_core::api::ai::{generate_image, js::JsAiImageAspectRatio};
use ai::ImageGenerationRequest;

use super::{Outputs, failure};
use crate::{
    ExecutionContext, PreparedWait, ResolveParam as _, RunError, Runnable, Waitable,
    resolve_param::{ScriptableParamValue, ValidateParamValue, ValidationError},
    run_prepared_wait,
};

impl ScriptableParamValue for ImageAspectRatio {
    type ScriptValue = JsAiImageAspectRatio;

    fn from_script_value(value: Self::ScriptValue) -> Self {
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

impl ValidateParamValue for ImageAspectRatio {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl Waitable for GenerateImage {
    async fn prepare(&self, context: &ExecutionContext) -> Result<PreparedWait, RunError> {
        let outputs = Outputs::new(&self.result, &self.metadata)?;
        let size = self.size.resolve(context).await?;
        let explicit_size = self.provider() == Some(ai::Provider::OpenAi)
            && size.as_deref().is_some_and(|s| !s.trim().is_empty());
        let request = ImageGenerationRequest {
            size,
            quality: if self.provider() == Some(ai::Provider::Gemini) {
                None
            } else {
                self.quality.resolve(context).await?
            },
            model: self.model.resolve(context).await?.unwrap_or_default(),
            prompt: self.prompt.resolve(context).await?,
            aspect_ratio: if explicit_size {
                ai::ImageAspectRatio::Square
            } else {
                match self.aspect_ratio.resolve(context).await? {
                    ImageAspectRatio::Square => ai::ImageAspectRatio::Square,
                    ImageAspectRatio::Landscape => ai::ImageAspectRatio::Landscape,
                    ImageAspectRatio::Portrait => ai::ImageAspectRatio::Portrait,
                    ImageAspectRatio::Wide => ai::ImageAspectRatio::Wide,
                    ImageAspectRatio::Tall => ai::ImageAspectRatio::Tall,
                    ImageAspectRatio::Classic => ai::ImageAspectRatio::Classic,
                    ImageAspectRatio::Vertical => ai::ImageAspectRatio::Vertical,
                    ImageAspectRatio::Ultrawide => ai::ImageAspectRatio::Ultrawide,
                }
            },
        };
        let target = self.connection.value().clone();
        Ok(PreparedWait::with_output(
            outputs.destinations(),
            move |token| async move {
                let generated = generate_image(&target, request, &token)
                    .await
                    .map_err(failure)?;
                outputs.into_output(generated)
            },
        ))
    }
}

impl Runnable for GenerateImage {
    async fn run(&self, context: &mut ExecutionContext) -> Result<PostRun, RunError> {
        run_prepared_wait(self, context).await?;
        Ok(PostRun::default())
    }
}

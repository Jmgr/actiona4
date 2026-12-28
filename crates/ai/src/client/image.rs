use std::time::Instant;

#[cfg(feature = "mock-generation")]
use futures_util::future::BoxFuture;
use reqwest::header::HeaderValue;
use rig_core::{
    DynModel, Model,
    image_generation::{ImageGenerationRequest as RigImageRequest, ImageGenerationRequestBuilder},
    operation::ImageGeneration,
    providers::{
        gemini::{
            GeminiConfig, ImageSize,
            image_generation::{ImageOptions, Images as GeminiImages},
        },
        openai::wire::{Images, OpenAIConfig},
    },
};
use rig_reqwest::ReqwestClient;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use tracing::{Dispatch, instrument::WithSubscriber as _};

use super::{
    Client, Session,
    generation::{generation_error, validate_prompt},
};
use crate::{
    ConnectionStore, ConnectionTarget, Error, Generation, GenerationMetadata, Provider, Result,
    UnlockPolicy,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageAspectRatio {
    #[default]
    Square,
    Landscape,
    Portrait,
    Wide,
    Tall,
    Classic,
    Vertical,
    Ultrawide,
}

/// A single image. Leave the model blank to use the saved image model.
pub struct ImageGenerationRequest {
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: ImageAspectRatio,
    /// OpenAI pixel dimensions or "auto", Gemini image size, or xAI resolution.
    pub size: Option<String>,
    /// Native quality setting for OpenAI or xAI. Omit for provider defaults.
    pub quality: Option<String>,
}

impl ImageGenerationRequest {
    fn build(&self, provider: Provider) -> Result<RigImageRequest> {
        let (width, height, ratio) = match self.aspect_ratio {
            ImageAspectRatio::Square => (1024, 1024, "1:1"),
            ImageAspectRatio::Landscape => (1536, 1024, "3:2"),
            ImageAspectRatio::Portrait => (1024, 1536, "2:3"),
            ImageAspectRatio::Wide => (1536, 864, "16:9"),
            ImageAspectRatio::Tall => (864, 1536, "9:16"),
            ImageAspectRatio::Classic => (1344, 1008, "4:3"),
            ImageAspectRatio::Vertical => (1008, 1344, "3:4"),
            ImageAspectRatio::Ultrawide => (1792, 768, "21:9"),
        };
        let request = ImageGenerationRequestBuilder::new(&self.prompt)
            .width(width)
            .height(height);
        let normalize = |value: Option<&str>| {
            value
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
        };
        let size = normalize(self.size.as_deref());
        let quality = normalize(self.quality.as_deref());
        let mut params = match provider {
            Provider::OpenAi => {
                let mut params = json!({});
                if let Some(size) = size {
                    if size != "auto" && !valid_openai_size(&size) {
                        return Err(Error::InvalidImageSize(provider.display_name()));
                    }
                    // Rig merges additional parameters after its computed size.
                    params["size"] = json!(size);
                }
                params
            }
            Provider::Gemini => {
                if quality.is_some() {
                    return Err(Error::InvalidImageQuality(provider.display_name()));
                }
                let mut options = ImageOptions::new().aspect_ratio(ratio);
                if let Some(size) = size {
                    options = options.image_size(match size.as_str() {
                        "512" => ImageSize::FiveTwelve,
                        "1k" => ImageSize::OneK,
                        "2k" => ImageSize::TwoK,
                        "4k" => ImageSize::FourK,
                        _ => return Err(Error::InvalidImageSize(provider.display_name())),
                    });
                }
                options.params()
            }
            Provider::XAi => {
                let mut params = json!({"aspect_ratio": ratio});
                if let Some(size) = size {
                    if !matches!(size.as_str(), "1k" | "2k") {
                        return Err(Error::InvalidImageSize(provider.display_name()));
                    }
                    params["resolution"] = json!(size);
                }
                params
            }
            _ => return Err(Error::UnsupportedImageProvider),
        };
        if let Some(quality) = quality {
            match quality.as_str() {
                "auto" | "low" | "medium" => {}
                "high" | "xhigh" | "max" if provider == Provider::OpenAi => {}
                _ => return Err(Error::InvalidImageQuality(provider.display_name())),
            }
            params["quality"] = json!(quality);
        }
        Ok(request.additional_params(params).build())
    }
}

fn valid_openai_size(size: &str) -> bool {
    let Some((w, h)) = size.split_once('x') else {
        return false;
    };
    if !w.bytes().chain(h.bytes()).all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) else {
        return false;
    };
    w.max(h) <= 3840
        && w.is_multiple_of(16)
        && h.is_multiple_of(16)
        && w.max(h) <= 3 * w.min(h)
        && (655_360..=8_294_400).contains(&(w * h))
}

#[cfg(feature = "mock-generation")]
tokio::task_local! {
    pub static MOCK_IMAGE_GENERATION: fn(&ConnectionTarget, ImageGenerationRequest) -> BoxFuture<'static, Result<Generation<Vec<u8>>>>;
}

/// Generate a single encoded image, leaving decoding to the image API.
pub async fn generate_image(
    target: &ConnectionTarget,
    request: ImageGenerationRequest,
    token: &CancellationToken,
) -> Result<Generation<Vec<u8>>> {
    token
        .run_until_cancelled(async {
            #[cfg(feature = "mock-generation")]
            if let Ok(reply) = MOCK_IMAGE_GENERATION.try_get() {
                return reply(target, request).await;
            }
            let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
            Client::new()?.generate_image(&store, target, request).await
        })
        .await
        .ok_or(Error::Cancelled)?
}

impl Client {
    pub(crate) async fn generate_image(
        &self,
        store: &ConnectionStore,
        target: &ConnectionTarget,
        request: ImageGenerationRequest,
    ) -> Result<Generation<Vec<u8>>> {
        let connection = store.resolve_image(target)?;
        let model = match request.model.trim() {
            "" => connection
                .image_model
                .as_deref()
                .ok_or(Error::MissingImageModel)?,
            id => id,
        };
        validate_prompt(connection.provider, model, &request.prompt)?;
        let input = request.build(connection.provider)?;
        // Rig's trace output can include the entire request and generated image.
        self.session(store, connection.id)
            .await?
            .image(model, input)
            .with_subscriber(Dispatch::none())
            .await
    }
}

impl Session<'_> {
    async fn image(&self, id: &str, request: RigImageRequest) -> Result<Generation<Vec<u8>>> {
        let key = self.key.as_ref().ok_or(Error::MissingCredential)?.expose();
        HeaderValue::from_str(key).map_err(|_| Error::InvalidCredential)?;
        let http = ReqwestClient::from(self.http.clone());
        let base = self.base.as_str();
        let model: DynModel<ImageGeneration> = match self.provider {
            Provider::Gemini => {
                let config = GeminiConfig::new(key).with_base_url(base);
                Model::new(GeminiImages::new(config, id), http).erase()
            }
            Provider::OpenAi | Provider::XAi => {
                let dialect = self
                    .provider
                    .dialect()
                    .ok_or(Error::UnsupportedImageProvider)?;
                let config = OpenAIConfig::with_key(dialect, key).with_base_url(base);
                Model::new(Images::new(config, id), http).erase()
            }
            _ => return Err(Error::UnsupportedImageProvider),
        };
        self.store.check_enabled().await?;
        let started = Instant::now();
        let mut response = model
            .call(request)
            .await
            .map_err(|error| generation_error(&error))?;
        if response.image.is_empty()
            || response
                .model
                .as_deref()
                .is_some_and(|s| self.reflects_key(s))
            || response
                .response_id
                .as_deref()
                .is_some_and(|s| self.reflects_key(s))
        {
            return Err(Error::InvalidResponse);
        }
        // Text token prices do not describe an image request.
        response.usage.cost = None;
        Ok(Generation {
            value: response.image,
            metadata: GenerationMetadata {
                provider: self.provider,
                model: id.to_owned(),
                response_model: response.model,
                response_id: response.response_id,
                duration: started.elapsed(),
                usage: response.usage,
            },
        })
    }
}

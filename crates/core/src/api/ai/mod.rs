use ai::{ConnectionTarget, Error, Generation, ImageGenerationRequest};
use image::Limits;
use tokio::task::spawn_blocking;
use tokio_util::sync::CancellationToken;

use super::image::{Image, js::JsImage};

pub mod js;
mod progress;

#[cfg(test)]
mod tests;

/// Decode off the script thread before either the action or the API publishes the image.
pub async fn generate_image(
    target: &ConnectionTarget,
    request: ImageGenerationRequest,
    token: &CancellationToken,
) -> ai::Result<Generation<JsImage>> {
    let Generation { value, metadata } = ai::generate_image(target, request, token).await?;
    let task = spawn_blocking(move || decode_image(&value));
    let image = token
        .run_until_cancelled(task)
        .await
        .ok_or(Error::Cancelled)?
        .map_err(|_| Error::InvalidImage)??;
    Ok(Generation {
        value: JsImage::from(image),
        metadata,
    })
}

fn decode_image(bytes: &[u8]) -> ai::Result<Image> {
    // Bound the decoded allocation even for very small compressed responses.
    let mut limits = Limits::default();
    // Gemini's 4K tier uses a pixel area, so wide images can exceed 4096 per side.
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    Image::from_bytes_with_limits(bytes, limits).map_err(|_| Error::InvalidImage)
}

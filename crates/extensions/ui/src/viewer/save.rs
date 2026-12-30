use std::{
    env,
    io::{BufWriter, Error, Write as _},
    path::Path,
    sync::Arc,
};

use gpui_kit::{AppContext as _, AsyncWindowContext, RenderImage, Result};
use image::{DynamicImage, ImageFormat, RgbaImage};
use tempfile::NamedTempFile;

pub(super) async fn save_as(data: Arc<RenderImage>, cx: &mut AsyncWindowContext) -> Result<()> {
    let mut suggested = env::home_dir().unwrap_or_default().join("image.png");
    loop {
        let picker = cx.update(|_, cx| {
            cx.prompt_for_new_path(
                suggested.parent().unwrap_or_else(|| Path::new(".")),
                suggested.file_name().and_then(|name| name.to_str()),
            )
        })?;
        let Some(mut path) = picker.await?? else {
            return Ok(());
        };
        let explicit_format = path.extension().is_some();
        if !explicit_format {
            path.set_extension("png");
            // Let the picker confirm replacement of the actual filename.
            let target = path.clone();
            if cx
                .background_spawn(async move { target.try_exists() })
                .await?
            {
                suggested = path;
                continue;
            }
        }
        return cx
            .background_spawn(async move { write_image(&data, &path, explicit_format) })
            .await;
    }
}

fn write_image(data: &RenderImage, path: &Path, allow_replace: bool) -> Result<()> {
    let format = ImageFormat::from_path(path)?;
    let size = data.size(0);
    let bytes = data
        .as_bytes(0)
        .ok_or_else(|| Error::other("Missing image frame"))?;
    let mut buffer = RgbaImage::from_raw(size.width.into(), size.height.into(), bytes.to_vec())
        .ok_or_else(|| Error::other("Invalid image dimensions"))?;
    // Reverse GPUI's BGRA conversion on a copy of the full frame.
    for pixel in buffer.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let mut file = NamedTempFile::new_in(path.parent().unwrap_or_else(|| Path::new(".")))?;
    {
        let mut writer = BufWriter::new(&mut file);
        DynamicImage::ImageRgba8(buffer).write_to(&mut writer, format)?;
        writer.flush()?;
    }
    if allow_replace {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}

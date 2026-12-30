use std::ops::Deref;

use image::RgbaImage;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use types::{Size, size};

/// An [`RgbaImage`] that can cross the wire.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RgbaPixels(RgbaImage);

/// The wire shape of [`RgbaPixels`]. Borrowed on the way out, owned on the way
/// in, so serializing does not copy the pixel buffer.
#[derive(Serialize)]
#[serde(rename = "RgbaPixels")]
struct RgbaPixelsRef<'a> {
    width: u32,
    height: u32,
    pixels: &'a [u8],
}

#[derive(Deserialize)]
#[serde(rename = "RgbaPixels")]
struct RgbaPixelsOwned {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Serialize for RgbaPixels {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        RgbaPixelsRef {
            width: self.0.width(),
            height: self.0.height(),
            pixels: self.0.as_raw(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RgbaPixels {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let RgbaPixelsOwned {
            width,
            height,
            pixels,
        } = RgbaPixelsOwned::deserialize(deserializer)?;

        RgbaImage::from_raw(width, height, pixels)
            .map(Self)
            .ok_or_else(|| {
                de::Error::custom(format!(
                    "RGBA8 buffer does not hold exactly {width}x{height} pixels"
                ))
            })
    }
}

impl Deref for RgbaPixels {
    type Target = RgbaImage;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl RgbaPixels {
    #[must_use]
    pub fn size(&self) -> Size {
        size(self.0.width(), self.0.height())
    }
}

impl From<RgbaImage> for RgbaPixels {
    fn from(image: RgbaImage) -> Self {
        Self(image)
    }
}

impl From<&RgbaImage> for RgbaPixels {
    fn from(image: &RgbaImage) -> Self {
        Self(image.clone())
    }
}

impl From<RgbaPixels> for RgbaImage {
    fn from(value: RgbaPixels) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};
    use serde::Serialize;

    use super::RgbaPixels;

    /// Mirrors the wire shape so a test can produce a message the real
    /// `Serialize` impl could never emit.
    #[derive(Serialize)]
    #[serde(rename = "RgbaPixels")]
    struct MalformedRgbaPixels {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    }

    fn sample_image() -> RgbaImage {
        RgbaImage::from_fn(2, 3, |x, y| {
            let x = u8::try_from(x).expect("test image is small");
            let y = u8::try_from(y).expect("test image is small");
            Rgba([x, y, x + y, 255])
        })
    }

    #[test]
    fn round_trips_through_serde() {
        let image = sample_image();
        let encoded = serde_json::to_string(&RgbaPixels::from(image.clone())).unwrap();
        let decoded: RgbaPixels = serde_json::from_str(&encoded).unwrap();

        assert_eq!(RgbaImage::from(decoded), image);
    }

    #[test]
    fn rejects_buffer_that_does_not_match_its_dimensions() {
        // 2x3 needs 24 bytes; claim it with 4.
        let encoded = serde_json::to_string(&MalformedRgbaPixels {
            width: 2,
            height: 3,
            pixels: vec![0; 4],
        })
        .unwrap();

        let error = serde_json::from_str::<RgbaPixels>(&encoded).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("does not hold exactly 2x3 pixels"),
            "unexpected error: {error}"
        );
    }
}

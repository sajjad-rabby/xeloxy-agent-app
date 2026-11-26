//! The exact-pixel crop used by the read-only zoom.
//!
//! Zoom is a crop of one retained source frame, not a second capture. The
//! crop therefore works on the bytes the helper already holds, so the pixels
//! the model sees are the pixels it was given, at the coordinates it was
//! given, with no fresh screen grab in between.

use crate::protocol::{CropRect, ErrorCode, HelperError};
use sha2::{Digest, Sha256};

/// The largest decoded PNG the helper will hold or crop.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// The cropped result of one zoom.
#[derive(Clone, Debug)]
pub struct CropFrame {
    /// The frame the crop came from.
    pub source_frame_id: String,
    /// A frame id for the crop itself. It is never the source's id.
    pub frame_id: String,
    /// The width of the source frame the crop was taken from.
    pub source_width: u32,
    /// The height of the source frame the crop was taken from.
    pub source_height: u32,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

/// The scale factor the crop represents, for the wire contract.
pub fn zoom_factor(source_width: u32, source_height: u32, rect: &CropRect) -> f64 {
    if source_width == 0 || source_height == 0 {
        return 1.0;
    }
    let width_factor = f64::from(source_width) / f64::from(rect.width.max(1));
    let height_factor = f64::from(source_height) / f64::from(rect.height.max(1));
    width_factor.min(height_factor)
}

/// Crop `source_png` to `rect` and return the cropped PNG.
///
/// The source frame's dimensions are checked against the decoded image, so a
/// frame that claims one size and carries another is refused rather than
/// cropped into something the caller did not ask for.
pub fn crop(
    source_frame_id: &str,
    source_width: u32,
    source_height: u32,
    source_png: &[u8],
    rect: CropRect,
) -> Result<CropFrame, HelperError> {
    if source_png.len() > MAX_IMAGE_BYTES {
        return Err(HelperError::new(
            ErrorCode::InvalidArguments,
            "the retained capture is larger than the helper's image limit",
        ));
    }
    if !rect.fits(source_width, source_height) {
        return Err(HelperError::new(
            ErrorCode::OutOfBounds,
            "the zoom rectangle is outside the observed frame",
        ));
    }

    let image = image::load_from_memory(source_png).map_err(|error| {
        HelperError::invalid(format!(
            "the retained capture is not a readable image: {error}"
        ))
    })?;
    let rgba = image.to_rgba8();
    if rgba.width() != source_width || rgba.height() != source_height {
        return Err(HelperError::invalid(
            "the retained capture does not match the frame it was recorded with",
        ));
    }

    let x = rect.x;
    let y = rect.y;
    let width = rect.width;
    let height = rect.height;
    let cropped =
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(width, height, |column, row| {
            rgba.get_pixel(x + column, y + row).to_owned()
        }));

    let mut png = Vec::new();
    cropped
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| {
            HelperError::invalid(format!("the cropped image could not be encoded: {error}"))
        })?;
    if png.len() > MAX_IMAGE_BYTES {
        return Err(HelperError::new(
            ErrorCode::InvalidArguments,
            "the cropped image is larger than the helper's image limit",
        ));
    }

    Ok(CropFrame {
        source_frame_id: source_frame_id.to_owned(),
        frame_id: crop_frame_id(source_frame_id, &rect, &png),
        source_width,
        source_height,
        width,
        height,
        png,
    })
}

/// A deterministic frame id for one crop.
///
/// The id names the source frame, the rectangle and the cropped bytes, so the
/// same crop of the same source is always the same frame and a different
/// crop is always a different frame.
fn crop_frame_id(source_frame_id: &str, rect: &CropRect, png: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"xeloxy-computer-crop-v1");
    digest.update(source_frame_id.as_bytes());
    digest.update(rect.x.to_le_bytes());
    digest.update(rect.y.to_le_bytes());
    digest.update(rect.width.to_le_bytes());
    digest.update(rect.height.to_le_bytes());
    digest.update(png);
    let value = digest.finalize();
    format!(
        "crop-{}",
        value
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn png_of(width: u32, height: u32) -> Vec<u8> {
        let image = ImageBuffer::from_fn(width, height, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 7, 255])
        });
        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("the fixture encodes");
        png
    }

    #[test]
    fn a_crop_takes_the_exact_requested_pixels() {
        let source = png_of(32, 32);
        let rect = CropRect {
            x: 4,
            y: 6,
            width: 8,
            height: 10,
        };
        let frame = crop("frame-1", 32, 32, &source, rect).expect("the crop succeeds");
        assert_eq!((frame.width, frame.height), (8, 10));
        assert_eq!(frame.source_frame_id, "frame-1");
        assert_ne!(frame.frame_id, "frame-1");

        let decoded = image::load_from_memory(&frame.png).expect("the crop decodes");
        assert_eq!(decoded.width(), 8);
        assert_eq!(decoded.height(), 10);
        assert_eq!(decoded.to_rgba8().get_pixel(0, 0).0, [4, 6, 7, 255]);
    }

    #[test]
    fn the_same_crop_of_the_same_source_has_the_same_frame_id() {
        let source = png_of(32, 32);
        let rect = CropRect {
            x: 0,
            y: 0,
            width: 16,
            height: 16,
        };
        let first = crop("frame-1", 32, 32, &source, rect).expect("the crop succeeds");
        let second = crop("frame-1", 32, 32, &source, rect).expect("the crop succeeds");
        assert_eq!(first.frame_id, second.frame_id);
    }

    #[test]
    fn a_rectangle_outside_the_frame_is_refused() {
        let source = png_of(32, 32);
        let rect = CropRect {
            x: 30,
            y: 0,
            width: 8,
            height: 8,
        };
        let error = crop("frame-1", 32, 32, &source, rect).expect_err("the crop is refused");
        assert_eq!(error.code, ErrorCode::OutOfBounds);
    }

    #[test]
    fn a_rectangle_smaller_than_the_minimum_edge_is_refused() {
        let source = png_of(32, 32);
        let rect = CropRect {
            x: 0,
            y: 0,
            width: 4,
            height: 4,
        };
        let error = crop("frame-1", 32, 32, &source, rect).expect_err("the crop is refused");
        assert_eq!(error.code, ErrorCode::OutOfBounds);
    }

    #[test]
    fn a_frame_that_disagrees_with_its_bytes_is_refused() {
        let source = png_of(32, 32);
        let rect = CropRect {
            x: 0,
            y: 0,
            width: 16,
            height: 16,
        };
        let error = crop("frame-1", 64, 64, &source, rect).expect_err("the crop is refused");
        assert_eq!(error.code, ErrorCode::InvalidArguments);
    }
}

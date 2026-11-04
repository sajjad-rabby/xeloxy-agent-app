//! Image validation, format detection and payload limits.
//!
//! Images arrive from uploads, screenshots and camera frames. Every one of
//! them is checked here before it reaches a provider, so a malformed or
//! oversized payload is rejected with a clear reason instead of becoming an
//! opaque provider error.

use serde::{Deserialize, Serialize};
use xeloxy_core::ImagePart;

/// Largest single image accepted, in bytes of decoded data.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
/// Largest number of images accepted in one request.
pub const MAX_IMAGES: usize = 8;
/// Largest total payload for one request, in bytes of decoded data.
pub const MAX_TOTAL_BYTES: usize = 20 * 1024 * 1024;
/// Largest edge length accepted, in pixels.
pub const MAX_EDGE: u32 = 4096;

/// The image formats XELOXY can send to a vision model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
    Bmp,
}

impl ImageFormat {
    pub fn mime_type(&self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Webp => "image/webp",
            ImageFormat::Gif => "image/gif",
            ImageFormat::Bmp => "image/bmp",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Bmp => "bmp",
        }
    }

    /// Detect the format from the file signature.
    ///
    /// The bytes are inspected rather than the file name, so a renamed or
    /// mislabelled file cannot smuggle an unexpected payload past the
    /// format check.
    pub fn detect(bytes: &[u8]) -> Option<ImageFormat> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
            return Some(ImageFormat::Png);
        }
        if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            return Some(ImageFormat::Jpeg);
        }
        if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            return Some(ImageFormat::Webp);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(ImageFormat::Gif);
        }
        if bytes.starts_with(b"BM") {
            return Some(ImageFormat::Bmp);
        }
        None
    }
}

/// Why an image was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageError {
    /// The payload was not valid base64.
    NotBase64,
    /// The decoded bytes were empty.
    Empty,
    /// The signature did not match a supported image format.
    UnsupportedFormat,
    /// The image exceeded the per-image byte limit.
    TooLarge { bytes: usize, limit: usize },
    /// The request carried more images than allowed.
    TooManyImages { count: usize, limit: usize },
    /// The request exceeded the combined byte limit.
    PayloadTooLarge { bytes: usize, limit: usize },
    /// The image dimensions were outside the accepted range.
    DimensionsOutOfRange { width: u32, height: u32 },
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageError::NotBase64 => write!(f, "the image is not valid base64"),
            ImageError::Empty => write!(f, "the image is empty"),
            ImageError::UnsupportedFormat => {
                write!(
                    f,
                    "the image format is not supported (use PNG, JPEG, WebP, GIF or BMP)"
                )
            }
            ImageError::TooLarge { bytes, limit } => {
                write!(f, "the image is {bytes} bytes, over the {limit} byte limit")
            }
            ImageError::TooManyImages { count, limit } => {
                write!(f, "{count} images were sent, over the limit of {limit}")
            }
            ImageError::PayloadTooLarge { bytes, limit } => write!(
                f,
                "the images total {bytes} bytes, over the {limit} byte limit"
            ),
            ImageError::DimensionsOutOfRange { width, height } => write!(
                f,
                "the image is {width}x{height} pixels, outside the accepted range"
            ),
        }
    }
}

impl std::error::Error for ImageError {}

/// A validated image ready to be sent to a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedImage {
    pub format: ImageFormat,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub byte_len: usize,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

impl ValidatedImage {
    /// The provider-ready part.
    pub fn to_part(&self) -> ImagePart {
        ImagePart::new(self.format.mime_type(), base64_encode(&self.bytes))
    }
}

/// Validate one base64 image payload.
pub fn validate_one(encoded: &str) -> Result<ValidatedImage, ImageError> {
    let bytes = base64_decode(encoded).ok_or(ImageError::NotBase64)?;
    if bytes.is_empty() {
        return Err(ImageError::Empty);
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ImageError::TooLarge {
            bytes: bytes.len(),
            limit: MAX_IMAGE_BYTES,
        });
    }
    let format = ImageFormat::detect(&bytes).ok_or(ImageError::UnsupportedFormat)?;
    let (width, height) = dimensions(&bytes, format);
    if let (Some(width), Some(height)) = (width, height) {
        if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
            return Err(ImageError::DimensionsOutOfRange { width, height });
        }
    }
    Ok(ValidatedImage {
        format,
        width,
        height,
        byte_len: bytes.len(),
        bytes,
    })
}

/// Validate a batch of images and enforce the request-wide limits.
pub fn validate_batch(encoded: &[String]) -> Result<Vec<ValidatedImage>, ImageError> {
    if encoded.len() > MAX_IMAGES {
        return Err(ImageError::TooManyImages {
            count: encoded.len(),
            limit: MAX_IMAGES,
        });
    }
    let mut images = Vec::with_capacity(encoded.len());
    let mut total = 0usize;
    for item in encoded {
        let image = validate_one(item)?;
        total += image.byte_len;
        if total > MAX_TOTAL_BYTES {
            return Err(ImageError::PayloadTooLarge {
                bytes: total,
                limit: MAX_TOTAL_BYTES,
            });
        }
        images.push(image);
    }
    Ok(images)
}

/// Read the pixel dimensions from the image header when the format allows it.
fn dimensions(bytes: &[u8], format: ImageFormat) -> (Option<u32>, Option<u32>) {
    match format {
        ImageFormat::Png => {
            if bytes.len() >= 24 {
                let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
                let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
                (Some(width), Some(height))
            } else {
                (None, None)
            }
        }
        ImageFormat::Jpeg => jpeg_dimensions(bytes),
        ImageFormat::Gif => {
            if bytes.len() >= 10 {
                let width = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
                let height = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
                (Some(width), Some(height))
            } else {
                (None, None)
            }
        }
        ImageFormat::Bmp => {
            if bytes.len() >= 26 {
                let width = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
                let height = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
                (Some(width.unsigned_abs()), Some(height.unsigned_abs()))
            } else {
                (None, None)
            }
        }
        ImageFormat::Webp => (None, None),
    }
}

/// Walk the JPEG segment markers to find the frame size.
fn jpeg_dimensions(bytes: &[u8]) -> (Option<u32>, Option<u32>) {
    let mut index = 2usize;
    while index + 9 < bytes.len() {
        if bytes[index] != 0xff {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        // SOF0..SOF15, excluding the non-frame markers in that range.
        if (0xc0..=0xcf).contains(&marker) && marker != 0xc4 && marker != 0xc8 && marker != 0xcc {
            let height = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
            let width = u16::from_be_bytes([bytes[index + 7], bytes[index + 8]]) as u32;
            return (Some(width), Some(height));
        }
        let length = u16::from_be_bytes([bytes[index + 2], bytes[index + 3]]) as usize;
        if length < 2 {
            return (None, None);
        }
        index += 2 + length;
    }
    (None, None)
}

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 encoding.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_ALPHABET[(triple >> 18) as usize & 63] as char);
        out.push(BASE64_ALPHABET[(triple >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(BASE64_ALPHABET[(triple >> 6) as usize & 63] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64_ALPHABET[triple as usize & 63] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Standard base64 decoding, tolerant of whitespace and missing padding.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut buffer = 0u32;
    let mut bits = 0u32;
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for byte in text.bytes() {
        if byte.is_ascii_whitespace() || byte == b'=' {
            continue;
        }
        let value = BASE64_ALPHABET.iter().position(|c| *c == byte)? as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

//! Vision capability for XELOXY.
//!
//! This crate covers the parts of image understanding that must be right
//! before a frame reaches a model:
//!
//! - [`routing`] picks a model that genuinely accepts image input and whose
//!   provider is connected and usable. Vision support is never guessed from a
//!   model name.
//! - [`image`] validates every payload: format, size, dimensions and the
//!   request-wide limits.
//! - [`capture`] tracks camera and screen capture sessions. Capture is off by
//!   default, needs explicit permission, is time bounded and stops on demand.
//! - [`analyze`] runs the request and reports whether frames left the machine.

pub mod analyze;
pub mod capture;
pub mod image;
pub mod routing;

pub use analyze::{AnalyzeError, AnalyzeRequest, AnalyzeResult};
pub use capture::{
    CaptureConsent, CaptureDevice, CaptureError, CaptureMode, CaptureRegistry, CaptureRequest,
    CaptureSession, CaptureSource, CaptureState, FrameDestination, RetentionPolicy,
};
pub use image::{ImageError, ImageFormat, ValidatedImage};
pub use routing::{VisionCandidate, VisionRejection, VisionRoute};

#[cfg(test)]
mod tests;

use crate::protocol::{HelperError, PhysicalRect, WindowIdentity};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Control, NativePlatform};

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::{Control, NativePlatform};

#[derive(Clone, Debug)]
pub struct CaptureFrame {
    pub target: WindowIdentity,
    pub frame_id: String,
    pub bounds: PhysicalRect,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DispatchOutcome {
    pub actions_applied: usize,
}

pub const fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else {
        "unsupported"
    }
}

pub const fn platform_supported() -> bool {
    cfg!(windows)
}

pub fn unsupported_platform() -> HelperError {
    HelperError::new(
        crate::protocol::ErrorCode::UnsupportedPlatform,
        "the native computer helper is only supported on Windows",
    )
}

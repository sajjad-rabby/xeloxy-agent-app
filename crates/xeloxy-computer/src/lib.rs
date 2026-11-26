//! Transportable native computer-helper contract for XELOXY.
//!
//! The crate deliberately owns no listener, credential, shell, or arbitrary
//! process-execution surface. Its public transport is newline-delimited JSON
//! over stdin/stdout.

pub mod crop;
pub mod helper;
pub mod platform;
pub mod protocol;

mod state;

pub use helper::Helper;
pub use protocol::{
    Action, AppInfo, CaptureResult, Command, CropRect, ErrorCode, HelperError, PhysicalRect,
    Response, WindowIdentity, WindowInfo, ZoomResult,
};

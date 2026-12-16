use super::{unsupported_platform, CaptureFrame, DispatchOutcome};
use crate::protocol::{Action, AppInfo, HelperError, WindowIdentity, WindowInfo};
use crate::state::Observation;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Default)]
pub struct Control {
    cancelled: AtomicBool,
    cancel_epoch: AtomicU64,
}

impl Control {
    // Kept for parity with the Windows control surface; nothing on a
    // stub platform constructs or polls it yet.
    #[allow(dead_code)]
    fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            cancel_epoch: AtomicU64::new(0),
        }
    }

    fn request_cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_epoch.fetch_add(1, Ordering::SeqCst);
    }

    fn reset_cancel(&self, epoch: u64) -> bool {
        if self.cancel_epoch.load(Ordering::SeqCst) == epoch {
            self.cancelled.store(false, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    #[allow(dead_code)]
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn current_epoch(&self) -> u64 {
        self.cancel_epoch.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
pub struct NativePlatform {
    control: Control,
}

impl NativePlatform {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn control(&self) -> &Control {
        &self.control
    }

    pub fn list_windows(&self) -> Result<Vec<WindowInfo>, HelperError> {
        Err(unsupported_platform())
    }

    pub fn list_apps(&self) -> Result<Vec<AppInfo>, HelperError> {
        Err(unsupported_platform())
    }

    pub fn focus(&self, _target: &WindowIdentity) -> Result<(), HelperError> {
        Err(unsupported_platform())
    }

    pub fn capture(&self, _target: &WindowIdentity) -> Result<CaptureFrame, HelperError> {
        Err(unsupported_platform())
    }

    pub(crate) fn dispatch(
        &self,
        _control: &Control,
        _target: &WindowIdentity,
        _observation: &Observation,
        _actions: &[Action],
    ) -> Result<DispatchOutcome, HelperError> {
        Err(unsupported_platform())
    }

    pub fn request_cancel(&self, control: &Control) {
        control.request_cancel();
    }

    pub fn reset_cancel(&self, control: &Control, epoch: u64) -> bool {
        control.reset_cancel(epoch)
    }

    pub fn current_epoch(&self, control: &Control) -> u64 {
        control.current_epoch()
    }

    pub fn release_all(&self, _control: &Control) -> bool {
        true
    }

    pub fn pause(&self, _control: &Control) -> Result<(), HelperError> {
        Err(unsupported_platform())
    }

    pub fn resume(&self, _control: &Control) -> Result<(), HelperError> {
        Err(unsupported_platform())
    }

    pub fn close(&self, _control: &Control) -> bool {
        true
    }

    pub fn interruption_available(&self) -> bool {
        false
    }
}

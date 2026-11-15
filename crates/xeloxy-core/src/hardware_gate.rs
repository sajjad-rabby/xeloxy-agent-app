//! The gate the desktop shell asks before the webview may open hardware.
//!
//! The app asks the person in its own dialog, where the question can name
//! what is about to happen and where the frames go. The webview's own
//! prompt cannot be styled and, on a machine where nobody is watching the
//! window, is never answered: the request then waits for ever and the
//! camera never opens.
//!
//! So the shell answers the webview instead. It answers "yes" only when
//! two things hold: the page asking is the app's own page, and the person
//! has already agreed in the app. The gate is the second half of that
//! rule, and it is shared between the interface that asks and the shell
//! that answers.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Whether the person has agreed to let the webview use a piece of hardware.
///
/// The gate is a pair of flags behind one handle, so the interface and the
/// shell hold the same state without knowing about each other.
#[derive(Debug, Clone, Default)]
pub struct HardwareGate {
    camera: Arc<AtomicBool>,
    microphone: Arc<AtomicBool>,
}

impl HardwareGate {
    /// A gate with nothing allowed yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The person agreed to the camera.
    pub fn allow_camera(&self) {
        self.camera.store(true, Ordering::SeqCst);
    }

    /// The camera consent is gone.
    pub fn deny_camera(&self) {
        self.camera.store(false, Ordering::SeqCst);
    }

    /// True while the camera may be opened.
    pub fn camera_allowed(&self) -> bool {
        self.camera.load(Ordering::SeqCst)
    }

    /// The person agreed to the microphone.
    pub fn allow_microphone(&self) {
        self.microphone.store(true, Ordering::SeqCst);
    }

    /// The microphone consent is gone.
    pub fn deny_microphone(&self) {
        self.microphone.store(false, Ordering::SeqCst);
    }

    /// True while the microphone may be opened.
    pub fn microphone_allowed(&self) -> bool {
        self.microphone.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_gate_allows_nothing() {
        let gate = HardwareGate::new();
        assert!(!gate.camera_allowed());
        assert!(!gate.microphone_allowed());
    }

    #[test]
    fn the_camera_and_the_microphone_are_separate_grants() {
        let gate = HardwareGate::new();
        gate.allow_camera();
        assert!(gate.camera_allowed());
        assert!(!gate.microphone_allowed());
    }

    #[test]
    fn withdrawing_the_camera_leaves_the_microphone_alone() {
        let gate = HardwareGate::new();
        gate.allow_camera();
        gate.allow_microphone();
        gate.deny_camera();
        assert!(!gate.camera_allowed());
        assert!(gate.microphone_allowed());
    }

    #[test]
    fn a_copy_of_the_gate_sees_the_same_state() {
        let gate = HardwareGate::new();
        let copy = gate.clone();
        gate.allow_camera();
        assert!(copy.camera_allowed());
    }
}

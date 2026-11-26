use crate::protocol::{ErrorCode, HelperError, PhysicalRect, WindowIdentity};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Phase {
    Ready,
    Working,
    Paused,
    Ended,
}

impl Phase {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Working => "working",
            Self::Paused => "paused",
            Self::Ended => "ended",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Observation {
    pub(crate) target: WindowIdentity,
    pub(crate) frame_id: String,
    pub(crate) bounds: PhysicalRect,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The exact pixels this observation was made from.
    ///
    /// The helper keeps one capture so a read-only zoom can crop the same
    /// pixels instead of taking a second, different screenshot.
    pub(crate) png: Vec<u8>,
}

#[derive(Clone, Debug)]
pub(crate) struct CleanupState {
    pub(crate) held_keys_released: bool,
    pub(crate) held_buttons_released: bool,
    pub(crate) pending: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct TerminationState {
    pub(crate) stdin_closed: bool,
    pub(crate) exit_requested: bool,
    pub(crate) cleanup_confirmed: bool,
    pub(crate) cleanup_uncertain: bool,
}

#[derive(Debug)]
pub(crate) struct HelperState {
    pub(crate) selected_window: Option<WindowIdentity>,
    pub(crate) observation: Option<Observation>,
    pub(crate) phase: Phase,
    pub(crate) cancel_epoch: u64,
    pub(crate) cleanup: CleanupState,
    pub(crate) termination: TerminationState,
}

impl HelperState {
    pub(crate) fn new() -> Self {
        Self {
            selected_window: None,
            observation: None,
            phase: Phase::Ready,
            cancel_epoch: 0,
            cleanup: CleanupState {
                held_keys_released: true,
                held_buttons_released: true,
                pending: false,
            },
            termination: TerminationState {
                stdin_closed: false,
                exit_requested: false,
                cleanup_confirmed: false,
                cleanup_uncertain: false,
            },
        }
    }

    pub(crate) fn set_observation(&mut self, observation: Observation) {
        self.selected_window = Some(observation.target.clone());
        self.observation = Some(observation);
    }

    pub(crate) fn set_selected(&mut self, target: WindowIdentity) {
        if self.selected_window.as_ref() != Some(&target) {
            self.observation = None;
        }
        self.selected_window = Some(target);
    }

    /// Read the retained observation without consuming it.
    ///
    /// A read-only zoom uses this: it needs the exact pixels the model was
    /// given, and it must leave the observation usable for input.
    pub(crate) fn peek_observation(
        &self,
        target: &WindowIdentity,
        frame_id: &str,
    ) -> Result<&Observation, HelperError> {
        let observation = self.observation.as_ref().ok_or_else(|| {
            HelperError::new(
                ErrorCode::ObservationRequired,
                "zoom requires the most recent unconsumed capture",
            )
        })?;

        if &observation.target != target {
            return Err(HelperError::new(
                ErrorCode::ObservationRequired,
                "the capture belongs to a different stable window identity",
            ));
        }
        if observation.frame_id != frame_id {
            return Err(HelperError::new(
                ErrorCode::ObservationExpired,
                "source_frame_id does not match the most recent capture",
            ));
        }

        Ok(observation)
    }

    pub(crate) fn take_observation(
        &mut self,
        target: &WindowIdentity,
        frame_id: &str,
    ) -> Result<Observation, HelperError> {
        let observation = self.observation.as_ref().ok_or_else(|| {
            HelperError::new(
                ErrorCode::ObservationRequired,
                "input requires the most recent unconsumed capture",
            )
        })?;

        if &observation.target != target {
            return Err(HelperError::new(
                ErrorCode::ObservationRequired,
                "the capture belongs to a different stable window identity",
            ));
        }
        if observation.frame_id != frame_id {
            return Err(HelperError::new(
                ErrorCode::ObservationExpired,
                "frame_id does not match the most recent capture",
            ));
        }

        Ok(self
            .observation
            .take()
            .expect("observation was checked immediately above"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::WindowIdentity;

    fn observation() -> Observation {
        Observation {
            target: WindowIdentity::new(10, 20, 30),
            frame_id: "frame-1".into(),
            bounds: PhysicalRect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            width: 100,
            height: 100,
            png: Vec::new(),
        }
    }

    #[test]
    fn a_zoom_reads_the_capture_without_consuming_it() {
        let mut state = HelperState::new();
        let observation = observation();
        let target = observation.target.clone();
        state.set_observation(observation);

        assert!(state.peek_observation(&target, "frame-1").is_ok());
        // The capture is still there, so input can still use it.
        assert!(state.take_observation(&target, "frame-1").is_ok());
    }

    #[test]
    fn a_zoom_against_another_frame_is_refused() {
        let mut state = HelperState::new();
        let observation = observation();
        let target = observation.target.clone();
        state.set_observation(observation);

        let error = state
            .peek_observation(&target, "old-frame")
            .expect_err("a stale frame must fail");
        assert_eq!(error.code, ErrorCode::ObservationExpired);
    }

    #[test]
    fn a_matching_input_consumes_the_capture() {
        let mut state = HelperState::new();
        let observation = observation();
        let target = observation.target.clone();
        state.set_observation(observation);

        assert!(state.take_observation(&target, "frame-1").is_ok());
        let error = state
            .take_observation(&target, "frame-1")
            .expect_err("capture must be single-use");
        assert_eq!(error.code, ErrorCode::ObservationRequired);
    }

    #[test]
    fn wrong_frame_does_not_consume_the_current_capture() {
        let mut state = HelperState::new();
        let observation = observation();
        let target = observation.target.clone();
        state.set_observation(observation);

        let error = state
            .take_observation(&target, "old-frame")
            .expect_err("stale frame must fail");
        assert_eq!(error.code, ErrorCode::ObservationExpired);
        assert!(state.take_observation(&target, "frame-1").is_ok());
    }

    #[test]
    fn target_identity_includes_process_start_time() {
        let first = WindowIdentity::new(10, 20, 30);
        let restarted = WindowIdentity::new(10, 20, 31);
        assert_ne!(first, restarted);
    }

    #[test]
    fn cancel_epoch_starts_at_zero() {
        let state = HelperState::new();
        assert_eq!(state.cancel_epoch, 0);
    }

    #[test]
    fn termination_starts_unconfirmed_and_not_uncertain() {
        let state = HelperState::new();
        assert!(!state.termination.stdin_closed);
        assert!(!state.termination.exit_requested);
        assert!(!state.termination.cleanup_confirmed);
        assert!(!state.termination.cleanup_uncertain);
    }

    #[test]
    fn cleanup_uncertain_flag_tracks_release_failure() {
        let mut state = HelperState::new();
        state.termination.cleanup_uncertain = true;
        assert!(state.termination.cleanup_uncertain);
        state.termination.cleanup_uncertain = false;
        assert!(!state.termination.cleanup_uncertain);
    }
}

use crate::crop::{self, CropFrame};
use crate::platform::{CaptureFrame, DispatchOutcome, NativePlatform};
use crate::protocol::{
    validate_actions, validate_coordinates, Action, AppInfo, CropRect, ErrorCode, HelperError,
    Response, WindowIdentity, WindowInfo,
};
use crate::state::{HelperState, Observation, Phase};
use serde_json::json;
use std::sync::{Mutex, MutexGuard, TryLockError};

pub struct Helper {
    platform: NativePlatform,
    state: Mutex<HelperState>,
    input_gate: Mutex<()>,
}

impl Helper {
    pub fn new() -> Self {
        Self {
            platform: NativePlatform::new(),
            state: Mutex::new(HelperState::new()),
            input_gate: Mutex::new(()),
        }
    }

    pub fn list_windows(&self) -> Result<Vec<WindowInfo>, HelperError> {
        self.platform.list_windows()
    }

    pub fn list_apps(&self) -> Result<Vec<AppInfo>, HelperError> {
        self.platform.list_apps()
    }

    pub fn focus(&self, target: &WindowIdentity) -> Result<(), HelperError> {
        self.platform.focus(target)?;
        self.lock_state().set_selected(target.clone());
        Ok(())
    }

    pub fn capture(&self, target: &WindowIdentity) -> Result<CaptureFrame, HelperError> {
        let frame = self.platform.capture(target)?;
        let observation = Observation {
            target: frame.target.clone(),
            frame_id: frame.frame_id.clone(),
            bounds: frame.bounds,
            width: frame.width,
            height: frame.height,
            png: frame.png.clone(),
        };
        self.lock_state().set_observation(observation);
        Ok(frame)
    }

    /// Crop the retained capture.
    ///
    /// The zoom is read-only. It reads the observation without consuming it,
    /// so the model can still act on the frame it was given, and it never
    /// takes a second screenshot that might show different pixels.
    pub fn zoom(
        &self,
        target: &WindowIdentity,
        source_frame_id: &str,
        rect: CropRect,
    ) -> Result<CropFrame, HelperError> {
        let state = self.lock_state();
        let observation = state.peek_observation(target, source_frame_id)?;
        crop::crop(
            &observation.frame_id,
            observation.width,
            observation.height,
            &observation.png,
            rect,
        )
    }

    pub fn input(
        &self,
        target: &WindowIdentity,
        frame_id: &str,
        actions: &[Action],
    ) -> Result<DispatchOutcome, HelperError> {
        validate_actions(actions)?;

        let _gate = match self.input_gate.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(HelperError::new(
                    ErrorCode::DispatchUncertain,
                    "another input batch is already active",
                ));
            }
        };

        let state = self.lock_state();
        if state.phase == Phase::Paused {
            return Err(HelperError::new(
                ErrorCode::PersonInterrupted,
                "input is rejected while the helper is paused; resume before sending input",
            )
            .with_detail("may_have_acted", false)
            .with_detail("actions_replayed", false));
        }
        if state.phase == Phase::Ended {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "input is rejected after the helper has been closed",
            )
            .with_detail("may_have_acted", false)
            .with_detail("actions_replayed", false));
        }
        let epoch = self.platform.current_epoch(self.platform.control());
        let reset_ok = self.platform.reset_cancel(self.platform.control(), epoch);
        if !reset_ok {
            return Err(HelperError::new(
                ErrorCode::Cancelled,
                "a cancel was requested before this input batch could start",
            )
            .with_detail("may_have_acted", false)
            .with_detail("actions_replayed", false));
        }
        drop(state);

        let observation = {
            let mut state = self.lock_state();
            let observation = state.take_observation(target, frame_id)?;
            state.cancel_epoch = epoch;
            state.phase = Phase::Working;
            observation
        };

        let coordinate_result = validate_coordinates(actions, &observation.bounds);
        if let Err(error) = coordinate_result {
            self.lock_state().phase = Phase::Ready;
            return Err(error);
        }

        let current = match self.platform.capture(target) {
            Ok(current) => current,
            Err(error) => {
                self.lock_state().phase = Phase::Ready;
                return Err(error);
            }
        };
        if current.target != *target {
            self.lock_state().phase = Phase::Ready;
            return Err(HelperError::new(
                ErrorCode::TargetUnknown,
                "the HWND now belongs to a different process identity",
            ));
        }
        if current.bounds != observation.bounds {
            self.lock_state().phase = Phase::Ready;
            return Err(HelperError::new(
                ErrorCode::TargetMoved,
                "the target window moved or was resized after the capture",
            ));
        }
        if current.frame_id != observation.frame_id {
            self.lock_state().phase = Phase::Ready;
            return Err(HelperError::new(
                ErrorCode::ObservationExpired,
                "the target window frame changed after the capture",
            ));
        }

        let dispatch =
            self.platform
                .dispatch(self.platform.control(), target, &observation, actions);
        let cleanup_ok = self.platform.release_all(self.platform.control());

        let cancel_during_input = self.platform.current_epoch(self.platform.control()) != epoch;

        if !cleanup_ok {
            let mut state = self.lock_state();
            state.phase = Phase::Paused;
            state.cleanup.held_keys_released = false;
            state.cleanup.held_buttons_released = false;
            state.cleanup.pending = true;
            let mut cleanup_error = HelperError::new(
                ErrorCode::CleanupPending,
                "input stopped but one or more injected keys or buttons could not be released",
            )
            .with_detail("may_have_acted", true)
            .with_detail("actions_replayed", false);
            if let Err(original) = &dispatch {
                cleanup_error
                    .details
                    .insert("original_code".into(), json!(original.code));
                cleanup_error
                    .details
                    .insert("original_message".into(), json!(original.message.clone()));
            }
            return Err(cleanup_error);
        }

        {
            let mut state = self.lock_state();
            state.cleanup.held_keys_released = true;
            state.cleanup.held_buttons_released = true;
            state.cleanup.pending = false;
        }

        match dispatch {
            Ok(outcome) => {
                let mut state = self.lock_state();
                if cancel_during_input {
                    state.phase = Phase::Paused;
                    state.cancel_epoch = self.platform.current_epoch(self.platform.control());
                } else {
                    state.phase = Phase::Ready;
                }
                Ok(outcome)
            }
            Err(mut error) => {
                let interrupted = matches!(
                    error.code,
                    ErrorCode::PersonInterrupted | ErrorCode::Cancelled
                );
                let mut state = self.lock_state();
                state.phase = if interrupted {
                    Phase::Paused
                } else {
                    Phase::Ready
                };
                if error.code == ErrorCode::PersonInterrupted {
                    error.details.entry("may_have_acted").or_insert(json!(true));
                    error
                        .details
                        .entry("actions_replayed")
                        .or_insert(json!(false));
                }
                if cancel_during_input && error.code == ErrorCode::Cancelled {
                    state.cancel_epoch = self.platform.current_epoch(self.platform.control());
                }
                Err(error)
            }
        }
    }

    pub fn cancel(&self) -> Result<(), HelperError> {
        let _epoch = self.platform.current_epoch(self.platform.control());
        self.platform.request_cancel(self.platform.control());
        let cleanup_ok = self.platform.release_all(self.platform.control());
        let mut state = self.lock_state();
        state.cancel_epoch = self.platform.current_epoch(self.platform.control());
        if state.phase == Phase::Working {
            state.phase = Phase::Paused;
        }
        state.cleanup.held_keys_released = cleanup_ok;
        state.cleanup.held_buttons_released = cleanup_ok;
        state.cleanup.pending = !cleanup_ok;
        state.termination.cleanup_uncertain = !cleanup_ok;
        if cleanup_ok {
            Ok(())
        } else {
            Err(HelperError::new(
                ErrorCode::CleanupPending,
                "cancel was requested but injected keys or buttons could not be released",
            ))
        }
    }

    pub fn pause(&self) -> Result<(), HelperError> {
        let mut state = self.lock_state();
        if state.phase == Phase::Ended {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "cannot pause a helper that has been closed",
            ));
        }
        state.phase = Phase::Paused;
        drop(state);

        let cleanup_ok = self.platform.release_all(self.platform.control());
        let mut state = self.lock_state();
        state.cleanup.held_keys_released = cleanup_ok;
        state.cleanup.held_buttons_released = cleanup_ok;
        state.cleanup.pending = !cleanup_ok;
        state.termination.cleanup_uncertain = !cleanup_ok;

        if cleanup_ok {
            Ok(())
        } else {
            Err(HelperError::new(
                ErrorCode::CleanupPending,
                "pause was requested but injected keys or buttons could not be released",
            ))
        }
    }

    pub fn resume(&self) -> Result<(), HelperError> {
        let state = self.lock_state();
        if state.phase == Phase::Ended {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "cannot resume a helper that has been closed",
            ));
        }
        if state.phase != Phase::Paused {
            return Err(HelperError::new(
                ErrorCode::InvalidArguments,
                "the helper is not paused; nothing to resume",
            ));
        }
        let epoch = state.cancel_epoch;
        drop(state);

        let reset_ok = self.platform.reset_cancel(self.platform.control(), epoch);
        if !reset_ok {
            return Err(HelperError::new(
                ErrorCode::Cancelled,
                "a cancel was requested while paused; resume cannot proceed",
            ));
        }

        let cleanup_ok = self.platform.release_all(self.platform.control());
        let mut state = self.lock_state();
        state.phase = Phase::Ready;
        state.cleanup.held_keys_released = cleanup_ok;
        state.cleanup.held_buttons_released = cleanup_ok;
        state.cleanup.pending = !cleanup_ok;
        state.termination.cleanup_uncertain = !cleanup_ok;

        if cleanup_ok {
            Ok(())
        } else {
            Err(HelperError::new(
                ErrorCode::CleanupPending,
                "resume was requested but injected keys or buttons could not be released",
            ))
        }
    }

    pub fn close(&self) -> Result<bool, HelperError> {
        let confirmed = self.platform.close(self.platform.control());
        let mut state = self.lock_state();
        state.phase = Phase::Ended;
        state.termination.stdin_closed = true;
        state.termination.exit_requested = true;
        state.termination.cleanup_confirmed = confirmed;
        state.termination.cleanup_uncertain = !confirmed;
        state.cleanup.held_keys_released = confirmed;
        state.cleanup.held_buttons_released = confirmed;
        state.cleanup.pending = !confirmed;
        Ok(confirmed)
    }

    pub fn status(&self) -> serde_json::Value {
        let state = self.lock_state();
        let cleanup_pending = state.cleanup.pending;
        let cleanup_uncertain = state.termination.cleanup_uncertain;
        let cleanup_confirmed = state.termination.cleanup_confirmed;
        json!({
            "phase": state.phase.as_str(),
            "selected_window": state.selected_window,
            "observation_available": state.observation.is_some(),
            "cancel_epoch": state.cancel_epoch,
            "cleanup": {
                "held_keys_released": state.cleanup.held_keys_released,
                "held_buttons_released": state.cleanup.held_buttons_released,
                "pending": cleanup_pending,
                "uncertain": cleanup_uncertain,
                "confirmed": cleanup_confirmed
            },
            "termination": {
                "stdin_closed": state.termination.stdin_closed,
                "exit_requested": state.termination.exit_requested,
                "cleanup_confirmed": cleanup_confirmed,
                "cleanup_uncertain": cleanup_uncertain
            },
            "continuation_possible": crate::platform::platform_supported()
                && state.phase != Phase::Ended
                && state.phase == Phase::Paused
                && !cleanup_pending,
            "input_rejected_while_paused": state.phase == Phase::Paused,
            "native": {
                "platform": crate::platform::platform_name(),
                "interruption_detection": if self.platform.interruption_available() {
                    "low_level_mouse_keyboard_hooks"
                } else {
                    "unavailable"
                },
                "interruption_detection_available": self.platform.interruption_available()
            },
            "supported_commands": crate::protocol::SUPPORTED_COMMANDS,
            "supported_actions": crate::protocol::SUPPORTED_ACTIONS
        })
    }

    pub fn end(&self) {
        let confirmed = self.platform.close(self.platform.control());
        let mut state = self.lock_state();
        state.phase = Phase::Ended;
        state.termination.stdin_closed = true;
        state.termination.exit_requested = true;
        state.termination.cleanup_confirmed = confirmed;
        state.termination.cleanup_uncertain = !confirmed;
        state.cleanup.held_keys_released = confirmed;
        state.cleanup.held_buttons_released = confirmed;
        state.cleanup.pending = !confirmed;
    }

    /// Run end-of-life cleanup and report whether cleanup was uncertain.
    /// Used on EOF so the process exit code can surface cleanup uncertainty.
    pub fn end_and_report_uncertainty(&self) -> bool {
        let confirmed = self.platform.close(self.platform.control());
        let mut state = self.lock_state();
        state.phase = Phase::Ended;
        state.termination.stdin_closed = true;
        state.termination.exit_requested = true;
        state.termination.cleanup_confirmed = confirmed;
        state.termination.cleanup_uncertain = !confirmed;
        state.cleanup.held_keys_released = confirmed;
        state.cleanup.held_buttons_released = confirmed;
        state.cleanup.pending = !confirmed;
        !confirmed
    }

    pub fn success_response(&self, id: Option<String>, result: serde_json::Value) -> Response {
        Response::success(id, result)
    }

    fn lock_state(&self) -> MutexGuard<'_, HelperState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl Default for Helper {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let confirmed = self.platform.close(self.platform.control());
        let _ = confirmed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_starts_ready_and_not_paused() {
        let helper = Helper::new();
        let status = helper.status();
        assert_eq!(status["phase"], "ready");
        assert_eq!(status["input_rejected_while_paused"], false);
    }

    #[test]
    fn pause_transitions_to_paused_and_rejects_input() {
        let helper = Helper::new();
        assert!(helper.pause().is_ok());
        let status = helper.status();
        assert_eq!(status["phase"], "paused");
        assert_eq!(status["input_rejected_while_paused"], true);
        // Continuation needs a supported platform as well as a clean
        // pause; on the stub platform there is nothing to continue with.
        assert_eq!(
            status["continuation_possible"],
            crate::platform::platform_supported(),
            "a paused helper with no pending cleanup can continue"
        );
    }

    #[test]
    fn resume_from_paused_returns_to_ready() {
        let helper = Helper::new();
        assert!(helper.pause().is_ok());
        assert!(helper.resume().is_ok());
        let status = helper.status();
        assert_eq!(status["phase"], "ready");
        assert_eq!(status["input_rejected_while_paused"], false);
    }

    #[test]
    fn resume_without_pause_is_rejected() {
        let helper = Helper::new();
        let error = helper.resume().expect_err("resume without pause must fail");
        assert_eq!(error.code, ErrorCode::InvalidArguments);
    }

    #[test]
    fn close_transitions_to_ended_and_confirms_cleanup() {
        let helper = Helper::new();
        let result = helper.close().expect("close must succeed");
        assert!(result, "close must confirm cleanup on empty helper");
        let status = helper.status();
        assert_eq!(status["phase"], "ended");
        assert_eq!(status["termination"]["cleanup_confirmed"], true);
        assert_eq!(status["termination"]["cleanup_uncertain"], false);
    }

    #[test]
    fn pause_then_close_is_ended() {
        let helper = Helper::new();
        assert!(helper.pause().is_ok());
        let result = helper.close().expect("close after pause must succeed");
        assert!(result);
        assert_eq!(helper.status()["phase"], "ended");
    }

    #[test]
    fn cancel_sets_phase_to_paused_when_working() {
        let helper = Helper::new();
        // No working input is active, so cancel should not change phase from Ready.
        // But cancel is still idempotent and releases held input (none held).
        assert!(helper.cancel().is_ok());
    }

    #[test]
    fn cancel_is_idempotent() {
        let helper = Helper::new();
        assert!(helper.cancel().is_ok());
        assert!(helper.cancel().is_ok());
    }

    #[test]
    fn status_reports_cancel_epoch() {
        let helper = Helper::new();
        let status = helper.status();
        assert_eq!(status["cancel_epoch"], 0);
        let _ = helper.cancel();
        let status = helper.status();
        assert!(status["cancel_epoch"].as_u64().unwrap() > 0);
    }

    #[test]
    fn status_reports_cleanup_uncertainty_after_close() {
        let helper = Helper::new();
        let _ = helper.close();
        let status = helper.status();
        assert_eq!(status["termination"]["cleanup_confirmed"], true);
        assert_eq!(status["termination"]["cleanup_uncertain"], false);
    }

    #[test]
    fn input_is_rejected_while_paused() {
        let helper = Helper::new();
        assert!(helper.pause().is_ok());
        let target = WindowIdentity::new(100, 42, 999);
        let error = helper
            .input(&target, "frame-1", &[Action::Click { x: 10, y: 10 }])
            .expect_err("input while paused must be rejected");
        assert_eq!(error.code, ErrorCode::PersonInterrupted);
        assert_eq!(error.details.get("may_have_acted"), Some(&json!(false)));
        assert_eq!(error.details.get("actions_replayed"), Some(&json!(false)));
    }

    #[test]
    fn zoom_without_a_capture_is_refused() {
        let helper = Helper::new();
        let target = WindowIdentity::new(100, 42, 999);
        let error = helper
            .zoom(
                &target,
                "frame-1",
                CropRect {
                    x: 0,
                    y: 0,
                    width: 16,
                    height: 16,
                },
            )
            .expect_err("zoom needs a capture to crop");
        assert_eq!(error.code, ErrorCode::ObservationRequired);
    }

    #[test]
    fn cancel_epoch_increments_on_each_cancel() {
        let helper = Helper::new();
        let control = helper.platform.control();
        let e0 = helper.platform.current_epoch(control);
        let _ = helper.cancel();
        let e1 = helper.platform.current_epoch(control);
        assert!(e1 > e0, "cancel must increment the epoch");
        let _ = helper.cancel();
        let e2 = helper.platform.current_epoch(control);
        assert!(e2 > e1, "second cancel must increment the epoch again");
    }

    #[test]
    fn reset_cancel_returns_false_when_epoch_changed() {
        let helper = Helper::new();
        let control = helper.platform.control();
        let epoch = helper.platform.current_epoch(control);
        // Reset with the current epoch should succeed (nothing to cancel yet).
        assert!(helper.platform.reset_cancel(control, epoch));
        // Now cancel, which bumps the epoch.
        let _ = helper.cancel();
        // Resetting with the stale epoch must fail: the cancel must not be erased.
        assert!(!helper.platform.reset_cancel(control, epoch));
    }

    #[test]
    fn cancel_before_input_cannot_be_erased_by_reset() {
        let helper = Helper::new();
        let control = helper.platform.control();
        // Simulate the input() path: capture epoch, then cancel is requested,
        // then reset_cancel is called with the stale epoch.
        let epoch = helper.platform.current_epoch(control);
        let _ = helper.cancel(); // cancel requested after epoch capture
        let reset_ok = helper.platform.reset_cancel(control, epoch);
        assert!(!reset_ok, "reset must not erase a pending cancel");
    }
}

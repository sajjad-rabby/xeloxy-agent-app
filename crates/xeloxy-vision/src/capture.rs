//! Capture sessions and the privacy rules that govern them.
//!
//! Camera and screen capture are off by default. A session must be started
//! explicitly, runs for a bounded time, and stops immediately when the user
//! ends it. Frames stay in memory unless the user asks for them to be kept.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How a capture session collects frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    /// One frame, taken when the session starts.
    Snapshot,
    /// Frames taken on a timer the user controls.
    Periodic,
    /// A continuous stream of frames.
    Live,
}

impl CaptureMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            CaptureMode::Snapshot => "snapshot",
            CaptureMode::Periodic => "periodic",
            CaptureMode::Live => "live",
        }
    }

    /// True when the mode keeps sending frames after the first one.
    pub fn is_continuous(&self) -> bool {
        matches!(self, CaptureMode::Periodic | CaptureMode::Live)
    }
}

/// What is being captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureSource {
    Camera,
    Screen,
    Window,
    Region,
}

impl CaptureSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            CaptureSource::Camera => "camera",
            CaptureSource::Screen => "screen",
            CaptureSource::Window => "window",
            CaptureSource::Region => "region",
        }
    }
}

/// Where captured frames are allowed to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameDestination {
    /// Frames stay on this machine and are never sent to a provider.
    LocalOnly,
    /// Frames are sent to the selected vision model.
    VisionModel,
}

impl FrameDestination {
    pub fn as_str(&self) -> &'static str {
        match self {
            FrameDestination::LocalOnly => "local-only",
            FrameDestination::VisionModel => "vision-model",
        }
    }

    /// True when frames leave this machine.
    pub fn transmits(&self) -> bool {
        matches!(self, FrameDestination::VisionModel)
    }
}

/// Whether captured frames are kept after the session ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RetentionPolicy {
    /// Frames are discarded when the session ends. This is the default.
    Ephemeral,
    /// Frames are kept for the user to review.
    Keep,
}

impl RetentionPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            RetentionPolicy::Ephemeral => "ephemeral",
            RetentionPolicy::Keep => "keep",
        }
    }
}

/// The permission state of a capture session.
///
/// The wire form is the same as [`CaptureState::as_str`], so the interface
/// and the backend agree on the word for a state. Without it the state
/// arrives as `AwaitingPermission` and the consent the person gave is
/// never seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureState {
    /// Created but not yet granted.
    AwaitingPermission,
    /// Permission granted, capture running.
    Active,
    /// Stopped by the user or by the session limit.
    Stopped,
    /// Permission was refused.
    Denied,
    /// The device disappeared or could not be opened.
    Unavailable,
}

impl CaptureState {
    pub fn as_str(&self) -> &'static str {
        match self {
            CaptureState::AwaitingPermission => "awaiting-permission",
            CaptureState::Active => "active",
            CaptureState::Stopped => "stopped",
            CaptureState::Denied => "denied",
            CaptureState::Unavailable => "unavailable",
        }
    }

    /// True while the camera indicator must be visible.
    pub fn is_capturing(&self) -> bool {
        matches!(self, CaptureState::Active)
    }
}

/// A camera or screen the user can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureDevice {
    pub id: String,
    pub label: String,
    pub kind: CaptureSource,
}

/// The request that starts a capture session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureRequest {
    pub source: CaptureSource,
    pub mode: CaptureMode,
    /// Device id for camera capture.
    pub device_id: Option<String>,
    /// Frame interval for periodic capture, in milliseconds.
    pub interval_ms: Option<u64>,
    /// Maximum session length in seconds.
    pub max_duration_s: Option<u64>,
    pub destination: FrameDestination,
    pub retention: RetentionPolicy,
    /// The vision model the frames are sent to, when they are sent.
    pub model_id: Option<String>,
}

/// A running or finished capture session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureSession {
    pub id: String,
    pub request: CaptureRequest,
    pub state: CaptureState,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    pub frames_captured: u32,
    pub frames_sent: u32,
    pub frames_retained: u32,
    /// Set when the session stopped, explaining why.
    pub stop_reason: Option<String>,
    /// What the person was told before they allowed the camera.
    ///
    /// The consent names the destination, so the record says where the frames
    /// go and whether that is this machine or somewhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consent: Option<CaptureConsent>,
}

/// What the person agreed to when they allowed the camera.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureConsent {
    /// The provider the frames would be sent to.
    pub provider_id: String,
    /// The name of that provider, as it is shown.
    pub provider: String,
    /// True when the frames stay on this machine.
    pub local: bool,
    /// When the person allowed it.
    pub granted_at: u64,
    /// Set when the grant was withdrawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn_at: Option<u64>,
}

impl CaptureConsent {
    /// True while the grant stands.
    pub fn is_live(&self) -> bool {
        self.withdrawn_at.is_none()
    }
}

/// Longest a single capture session may run.
pub const MAX_SESSION_SECONDS: u64 = 600;
/// Shortest interval allowed between periodic frames.
pub const MIN_INTERVAL_MS: u64 = 250;
/// Longest interval allowed between periodic frames.
pub const MAX_INTERVAL_MS: u64 = 60_000;

/// Why a capture request was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureError {
    /// The request asked for a camera frame without a device.
    NoDeviceSelected,
    /// The requested device is not known.
    UnknownDevice,
    /// The session would run longer than allowed.
    SessionTooLong { seconds: u64, limit: u64 },
    /// The frame interval is outside the accepted range.
    IntervalOutOfRange { ms: u64 },
    /// The session is not in a state that allows the action.
    WrongState { state: CaptureState },
    /// The session id is not known.
    UnknownSession,
    /// Frames would be sent but no model was chosen.
    NoModelSelected,
    /// The session has no consent to withdraw.
    NoConsent,
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::NoDeviceSelected => write!(f, "no capture device was selected"),
            CaptureError::UnknownDevice => {
                write!(f, "the selected capture device is not available")
            }
            CaptureError::SessionTooLong { seconds, limit } => write!(
                f,
                "a capture session may run for at most {limit} seconds, not {seconds}"
            ),
            CaptureError::IntervalOutOfRange { ms } => write!(
                f,
                "the frame interval {ms} ms is outside the accepted range"
            ),
            CaptureError::WrongState { state } => {
                write!(f, "the capture session is {}", state.as_str())
            }
            CaptureError::UnknownSession => write!(f, "the capture session is not known"),
            CaptureError::NoModelSelected => {
                write!(f, "no vision model was selected for the frames")
            }
            CaptureError::NoConsent => {
                write!(f, "this capture session has no consent to withdraw")
            }
        }
    }
}

impl std::error::Error for CaptureError {}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Tracks the capture sessions of this workspace.
#[derive(Debug, Default)]
pub struct CaptureRegistry {
    sessions: BTreeMap<String, CaptureSession>,
    devices: Vec<CaptureDevice>,
    counter: u64,
}

impl CaptureRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the devices the host reported.
    pub fn set_devices(&mut self, devices: Vec<CaptureDevice>) {
        self.devices = devices;
    }

    pub fn devices(&self) -> &[CaptureDevice] {
        &self.devices
    }

    pub fn session(&self, id: &str) -> Option<&CaptureSession> {
        self.sessions.get(id)
    }

    pub fn sessions(&self) -> Vec<&CaptureSession> {
        self.sessions.values().collect()
    }

    /// True when any session is currently capturing.
    pub fn any_capturing(&self) -> bool {
        self.sessions.values().any(|s| s.state.is_capturing())
    }

    /// Validate a request and create a session in the awaiting-permission state.
    pub fn start(&mut self, request: CaptureRequest) -> Result<CaptureSession, CaptureError> {
        if request.source == CaptureSource::Camera {
            let device_id = request
                .device_id
                .as_deref()
                .ok_or(CaptureError::NoDeviceSelected)?;
            if !self.devices.iter().any(|d| d.id == device_id) {
                return Err(CaptureError::UnknownDevice);
            }
        }
        if request.destination.transmits() && request.model_id.is_none() {
            return Err(CaptureError::NoModelSelected);
        }
        let seconds = request.max_duration_s.unwrap_or(60);
        if seconds > MAX_SESSION_SECONDS {
            return Err(CaptureError::SessionTooLong {
                seconds,
                limit: MAX_SESSION_SECONDS,
            });
        }
        if request.mode == CaptureMode::Periodic {
            let interval = request.interval_ms.unwrap_or(1000);
            if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&interval) {
                return Err(CaptureError::IntervalOutOfRange { ms: interval });
            }
        }

        self.counter += 1;
        let id = format!("capture-{}", self.counter);
        let session = CaptureSession {
            id,
            request,
            state: CaptureState::AwaitingPermission,
            started_at: now_seconds(),
            ended_at: None,
            frames_captured: 0,
            frames_sent: 0,
            frames_retained: 0,
            stop_reason: None,
            consent: None,
        };
        self.sessions.insert(session.id.clone(), session.clone());
        Ok(session)
    }

    /// Record the consent a session was given.
    ///
    /// The grant says where the frames go, so the session's record answers
    /// the question the person asked when they allowed the camera.
    pub fn grant_consent(
        &mut self,
        id: &str,
        consent: CaptureConsent,
    ) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        session.consent = Some(consent);
        Ok(session.clone())
    }

    /// Withdraw the consent of a session.
    ///
    /// The grant is per session, so withdrawing it ends that session's
    /// permission to send frames and says so in the record.
    pub fn withdraw_consent(&mut self, id: &str) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        let Some(consent) = session.consent.as_mut() else {
            return Err(CaptureError::NoConsent);
        };
        if consent.withdrawn_at.is_some() {
            return Ok(session.clone());
        }
        consent.withdrawn_at = Some(now_seconds());
        session.state = CaptureState::Stopped;
        session.ended_at = Some(now_seconds());
        session.stop_reason = Some("the camera consent was withdrawn".to_string());
        Ok(session.clone())
    }

    /// True when a session may still send frames.
    ///
    /// A session without a live consent may not send anything, whatever its
    /// state says.
    pub fn may_send(&self, id: &str) -> bool {
        self.sessions
            .get(id)
            .map(|session| {
                session.state.is_capturing()
                    && session
                        .consent
                        .as_ref()
                        .map(|consent| consent.is_live())
                        .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    /// Record that the user granted permission, so capture may begin.
    pub fn grant(&mut self, id: &str) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        if session.state != CaptureState::AwaitingPermission {
            return Err(CaptureError::WrongState {
                state: session.state,
            });
        }
        session.state = CaptureState::Active;
        Ok(session.clone())
    }

    /// Record that the user refused permission.
    pub fn deny(&mut self, id: &str) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        if session.state != CaptureState::AwaitingPermission {
            return Err(CaptureError::WrongState {
                state: session.state,
            });
        }
        session.state = CaptureState::Denied;
        session.ended_at = Some(now_seconds());
        session.stop_reason = Some("permission denied".into());
        Ok(session.clone())
    }

    /// Record that the device could not be opened.
    pub fn mark_unavailable(
        &mut self,
        id: &str,
        reason: &str,
    ) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        session.state = CaptureState::Unavailable;
        session.ended_at = Some(now_seconds());
        session.stop_reason = Some(reason.to_string());
        Ok(session.clone())
    }

    /// Count a captured frame and apply the retention rule.
    pub fn record_frame(&mut self, id: &str, sent: bool) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        if !session.state.is_capturing() {
            return Err(CaptureError::WrongState {
                state: session.state,
            });
        }
        session.frames_captured += 1;
        if sent {
            session.frames_sent += 1;
        }
        if session.request.retention == RetentionPolicy::Keep {
            session.frames_retained += 1;
        }
        Ok(session.clone())
    }

    /// Stop a session. Frames are discarded unless retention says otherwise.
    pub fn stop(&mut self, id: &str, reason: &str) -> Result<CaptureSession, CaptureError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or(CaptureError::UnknownSession)?;
        if session.state == CaptureState::Stopped {
            return Ok(session.clone());
        }
        session.state = CaptureState::Stopped;
        session.ended_at = Some(now_seconds());
        session.stop_reason = Some(reason.to_string());
        if session.request.retention == RetentionPolicy::Ephemeral {
            session.frames_retained = 0;
        }
        Ok(session.clone())
    }

    /// Stop every running session, for example when XELOXY exits.
    pub fn stop_all(&mut self, reason: &str) -> usize {
        let mut stopped = 0;
        for session in self.sessions.values_mut() {
            if session.state.is_capturing() || session.state == CaptureState::AwaitingPermission {
                session.state = CaptureState::Stopped;
                session.ended_at = Some(now_seconds());
                session.stop_reason = Some(reason.to_string());
                if session.request.retention == RetentionPolicy::Ephemeral {
                    session.frames_retained = 0;
                }
                stopped += 1;
            }
        }
        stopped
    }

    /// Stop sessions that have run past their own time limit.
    pub fn expire(&mut self) -> usize {
        let now = now_seconds();
        let mut expired = 0;
        for session in self.sessions.values_mut() {
            if !session.state.is_capturing() {
                continue;
            }
            let limit = session.request.max_duration_s.unwrap_or(60);
            if now.saturating_sub(session.started_at) >= limit {
                session.state = CaptureState::Stopped;
                session.ended_at = Some(now);
                session.stop_reason = Some("session time limit reached".into());
                if session.request.retention == RetentionPolicy::Ephemeral {
                    session.frames_retained = 0;
                }
                expired += 1;
            }
        }
        expired
    }

    /// How long a session may still run.
    pub fn remaining(&self, id: &str) -> Option<Duration> {
        let session = self.sessions.get(id)?;
        if !session.state.is_capturing() {
            return None;
        }
        let limit = session.request.max_duration_s.unwrap_or(60);
        let elapsed = now_seconds().saturating_sub(session.started_at);
        Some(Duration::from_secs(limit.saturating_sub(elapsed)))
    }
}

//! Transport-agnostic computer takeover and crew broker.
//!
//! This module owns authority, leases, focus, observations, fencing, and
//! cleanup policy.  It deliberately does not render anything and it does not
//! persist native sessions.  A later native Windows bridge can implement
//! [`ComputerAdapter`] without giving model input authority over native ids.
//!
//! The distinction between trusted scope and operation arguments is part of
//! the API contract.  A bridge resolves the caller's OpenCode session and
//! canonical root outside the model-visible request, then passes that scope
//! in [`TrustedRequester`].  Model-visible arguments contain no native
//! session id, canonical root id, or broker request id.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, Mutex as AsyncMutex};
use uuid::Uuid;

pub const DEFAULT_OBSERVATION_TTL: Duration = Duration::from_secs(60);

/// Maximum crew ancestry depth.  A child may not be nested more than this many
/// levels below its canonical root, which bounds orphaned/deep chains and keeps
/// ancestry validation and fencing cheap.
pub const MAX_ANCESTRY_DEPTH: usize = 4;

/// Conservative cap on retained idempotent receipts.  Oldest entries are
/// evicted first so a long-running crew cannot grow the broker's memory
/// without bound.
pub const MAX_COMPLETED_REQUESTS: usize = 1000;

/// Conservative cap on retained observations.  Expired entries are purged on
/// access and the oldest entries are evicted once the cap is reached.
pub const MAX_OBSERVATIONS: usize = 2000;

/// The largest decoded PNG the broker will hold for one image.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// The largest total image payload the broker will hold at once.
///
/// Images live in their own bounded store rather than inside receipts, so a
/// long-running crew cannot pin thousands of screenshots in memory.
pub const MAX_TOTAL_IMAGE_BYTES: usize = 64 * 1024 * 1024;

/// The largest number of actions one batch may carry.
///
/// The native helper accepts the same number, and the model-facing plugin
/// refuses a larger batch before it reaches this broker.
pub const MAX_ACTIONS: usize = 8;

/// A future returned by a transport adapter.
pub type AdapterFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

macro_rules! broker_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(String);

        impl $name {
            /// The opaque broker id.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

broker_id!(GrantId, "A broker-generated computer grant id.");
broker_id!(LeaseId, "A broker-generated native lease id.");
broker_id!(ObservationId, "A broker-generated observation id.");
broker_id!(ImageId, "A broker-generated image id.");

/// A broker-generated idempotency request id.
///
/// This type intentionally has no public constructor or parser. A caller can
/// only replay an id that it received from the broker in a receipt.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct RequestId(String);

impl RequestId {
    /// The opaque broker id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl LeaseId {
    /// Parse an id previously returned by the broker.
    pub fn parse(value: &str) -> Option<Self> {
        (!value.is_empty()).then(|| Self(value.to_owned()))
    }
}

impl ObservationId {
    /// Parse an id previously returned by the broker.
    pub fn parse(value: &str) -> Option<Self> {
        (!value.is_empty()).then(|| Self(value.to_owned()))
    }
}

impl ImageId {
    /// Parse an id previously returned by the broker.
    pub fn parse(value: &str) -> Option<Self> {
        (!value.is_empty()).then(|| Self(value.to_owned()))
    }
}

/// A rectangle in capture-relative physical pixels.
///
/// The rectangle is validated against the source frame before the adapter is
/// called, so an out-of-range request never reaches the native helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ObservationRect {
    /// The smallest crop that is still useful.
    pub const MIN_EDGE: u32 = 8;

    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Whether the rectangle is inside `frame_width` by `frame_height`.
    ///
    /// The additions are checked, so a rectangle whose right or bottom edge
    /// would wrap is rejected rather than silently cropped.
    pub fn fits(&self, frame_width: u32, frame_height: u32) -> bool {
        if self.width < Self::MIN_EDGE || self.height < Self::MIN_EDGE {
            return false;
        }
        match self.x.checked_add(self.width) {
            Some(right) if right <= frame_width => {}
            _ => return false,
        }
        match self.y.checked_add(self.height) {
            Some(bottom) if bottom <= frame_height => {}
            _ => return false,
        }
        true
    }
}

/// Image metadata carried by a receipt.
///
/// A receipt never carries image bytes.  It names the image, and the caller
/// claims the bytes separately through the broker's fenced image API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSnapshot {
    pub image_id: ImageId,
    pub source_observation_id: ObservationId,
    pub frame: FrameIdentity,
    pub mime_type: String,
    pub byte_len: usize,
}

/// The bytes behind a broker-held image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedImage {
    pub image_id: ImageId,
    pub mime_type: String,
    pub png: Vec<u8>,
}

/// Stable broker error codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrokerErrorCode {
    InvalidArguments,
    MissingSession,
    SessionUnknown,
    SessionRequired,
    SessionOpen,
    ComputerBusy,
    WindowBusy,
    SessionPaused,
    ObservationRequired,
    ObservationExpired,
    OutOfBounds,
    RequestConflict,
    WindowMoved,
    WindowClosed,
    FocusLost,
    PersonInterrupted,
    DispatchUncertain,
    CleanupPending,
}

/// The stable error envelope exposed by the broker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerError {
    pub ok: bool,
    pub code: BrokerErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fresh_observation_required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions_replayed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub may_have_acted: Option<bool>,
}

impl BrokerError {
    fn new(code: BrokerErrorCode, message: impl Into<String>) -> Self {
        Self {
            ok: false,
            code,
            message: message.into(),
            next: None,
            fresh_observation_required: None,
            actions_replayed: None,
            may_have_acted: None,
        }
    }

    fn next(mut self, next: impl Into<String>) -> Self {
        self.next = Some(next.into());
        self
    }

    fn fresh_observation(mut self) -> Self {
        self.fresh_observation_required = Some(true);
        self
    }

    fn uncertain(mut self, may_have_acted: bool) -> Self {
        self.actions_replayed = Some(false);
        self.may_have_acted = Some(may_have_acted);
        self
    }

    pub fn invalid_arguments(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::InvalidArguments, message)
    }

    pub fn missing_session(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::MissingSession, message)
    }

    pub fn session_unknown(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::SessionUnknown, message)
    }

    pub fn session_required(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::SessionRequired, message)
    }

    pub fn session_open(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::SessionOpen, message)
    }

    pub fn computer_busy(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::ComputerBusy, message).next("retry")
    }

    pub fn window_busy(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::WindowBusy, message).next("retry")
    }

    pub fn session_paused(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::SessionPaused, message).next("continue")
    }

    pub fn observation_required(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::ObservationRequired, message)
            .next("observe")
            .fresh_observation()
    }

    pub fn observation_expired(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::ObservationExpired, message)
            .next("observe")
            .fresh_observation()
    }

    pub fn out_of_bounds(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::OutOfBounds, message).next("observe")
    }

    pub fn request_conflict(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::RequestConflict, message)
    }

    pub fn window_moved(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::WindowMoved, message)
            .next("observe")
            .fresh_observation()
    }

    pub fn window_closed(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::WindowClosed, message)
            .next("open")
            .fresh_observation()
    }

    pub fn focus_lost(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::FocusLost, message)
            .next("observe")
            .fresh_observation()
    }

    pub fn person_interrupted(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::PersonInterrupted, message)
            .next("observe")
            .fresh_observation()
    }

    pub fn dispatch_uncertain(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::DispatchUncertain, message)
            .next("observe")
            .fresh_observation()
            .uncertain(true)
    }

    pub fn cleanup_pending(message: impl Into<String>) -> Self {
        Self::new(BrokerErrorCode::CleanupPending, message)
            .next("retry_cleanup")
            .uncertain(true)
    }
}

/// The role a trusted session has in a crew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionRole {
    Root,
    Child,
}

/// Trusted call scope resolved by the bridge, outside model-visible input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedRequester {
    session_id: String,
    canonical_root_session_id: String,
    parent_session_id: Option<String>,
    chat_id: String,
    role: SessionRole,
}

impl TrustedRequester {
    /// Build trusted root scope.  The canonical root is always the root
    /// session itself.
    pub fn root(session_id: impl Into<String>, chat_id: impl Into<String>) -> Self {
        let session_id = session_id.into();
        Self {
            canonical_root_session_id: session_id.clone(),
            session_id,
            parent_session_id: None,
            chat_id: chat_id.into(),
            role: SessionRole::Root,
        }
    }

    /// Build trusted child scope.  `canonical_root_session_id` is a hint from
    /// trusted bridge state; the broker validates it against the canonical
    /// root grant and never accepts a model-selected root as authority.
    pub fn child(
        session_id: impl Into<String>,
        canonical_root_session_id: impl Into<String>,
        parent_session_id: Option<String>,
        chat_id: impl Into<String>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            canonical_root_session_id: canonical_root_session_id.into(),
            parent_session_id,
            chat_id: chat_id.into(),
            role: SessionRole::Child,
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn canonical_root_session_id(&self) -> &str {
        &self.canonical_root_session_id
    }

    pub fn parent_session_id(&self) -> Option<&str> {
        self.parent_session_id.as_deref()
    }

    pub fn chat_id(&self) -> &str {
        &self.chat_id
    }

    pub fn role(&self) -> SessionRole {
        self.role
    }
}

/// Model-visible member description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberProfile {
    pub display_name: String,
    pub app: String,
    pub intent: String,
}

impl MemberProfile {
    pub fn new(
        display_name: impl Into<String>,
        app: impl Into<String>,
        intent: impl Into<String>,
    ) -> Self {
        Self {
            display_name: display_name.into(),
            app: app.into(),
            intent: intent.into(),
        }
    }
}

/// One computer the requester can see.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredComputer {
    pub computer_id: String,
    pub adapter_id: String,
    /// The applications this computer currently has open.
    pub apps: Vec<AdapterApp>,
    /// The leases this requester can already see on the computer.
    pub lease_ids: Vec<LeaseId>,
}

/// What a discovery call found.
///
/// The report names computers, public app ids and broker-owned lease ids.
/// It never names a native session, a window handle or a process.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverReport {
    pub computers: Vec<DiscoveredComputer>,
}

/// Member state shown in the crew inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberState {
    Working,
    Waiting,
    Paused,
    Done,
}

/// A member as seen by the crew inventory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMember {
    pub trusted_session_id: String,
    pub display_name: String,
    pub app: String,
    pub state: MemberState,
    pub intent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameIdentity>,
    pub lease_ids: Vec<LeaseId>,
}

/// The inventory returned to a root or child.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewInventory {
    pub viewer_session_id: String,
    pub members: Vec<CrewMember>,
}

/// A grant for one trusted OpenCode session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub grant_id: GrantId,
    pub trusted_session_id: String,
    pub canonical_root_session_id: String,
    pub role: SessionRole,
    pub revision: u64,
    pub enabled: bool,
    pub state: MemberState,
}

/// Cleanup state retained on a native lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupState {
    Active,
    CleanupPending,
}

/// A public snapshot of a native lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseSnapshot {
    pub lease_id: LeaseId,
    pub grant_id: GrantId,
    pub adapter_id: String,
    pub native_session_id: String,
    pub computer_id: String,
    pub app: String,
    pub handoff_generation: u64,
    pub observation_generation: u64,
    pub cleanup_state: CleanupState,
    pub paused: bool,
    pub can_continue: bool,
}

/// Window/frame identity used to fence coordinate mapping.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameIdentity {
    pub window_id: String,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
}

/// A point in an observed frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// An input action.  Coordinate actions are checked against the observation.
///
/// The set mirrors the native helper's action set exactly, so a batch the
/// model asks for can be handed to the helper in one dispatch.  The broker
/// never widens it: an action the helper cannot perform is refused here
/// rather than being silently dropped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ComputerAction {
    Click {
        point: Point,
    },
    DoubleClick {
        point: Point,
    },
    TripleClick {
        point: Point,
    },
    RightClick {
        point: Point,
    },
    Move {
        point: Point,
    },
    Scroll {
        point: Point,
        delta_x: i32,
        delta_y: i32,
    },
    Drag {
        points: Vec<Point>,
    },
    Type {
        text: String,
    },
    Key {
        key: String,
    },
    Wait {
        duration_ms: u64,
    },
}

/// Model-visible arguments for opening an app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenArgs {
    pub adapter_id: String,
    pub computer_id: String,
    pub app: String,
}

impl OpenArgs {
    pub fn new(
        adapter_id: impl Into<String>,
        computer_id: impl Into<String>,
        app: impl Into<String>,
    ) -> Self {
        Self {
            adapter_id: adapter_id.into(),
            computer_id: computer_id.into(),
            app: app.into(),
        }
    }
}

/// Model-visible arguments for observing a broker-owned lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ObserveArgs {
    pub lease_id: LeaseId,
}

impl ObserveArgs {
    pub fn new(lease_id: LeaseId) -> Self {
        Self { lease_id }
    }
}

/// Model-visible arguments for an input action.
///
/// A batch is one dispatch against one observation.  The observation is
/// consumed once for the whole batch, not once per action, so a predictable
/// sequence of actions stays anchored to the frame the model was given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ActArgs {
    pub lease_id: LeaseId,
    pub observation_id: ObservationId,
    pub actions: Vec<ComputerAction>,
}

impl ActArgs {
    pub fn new(lease_id: LeaseId, observation_id: ObservationId, action: ComputerAction) -> Self {
        Self {
            lease_id,
            observation_id,
            actions: vec![action],
        }
    }

    /// Build a batch of actions against one observation.
    pub fn with_actions(
        lease_id: LeaseId,
        observation_id: ObservationId,
        actions: Vec<ComputerAction>,
    ) -> Self {
        Self {
            lease_id,
            observation_id,
            actions,
        }
    }
}

/// Model-visible arguments for a read-only, observation-bound zoom.
///
/// Zoom never consumes the observation, never mutates the native session, and
/// never exposes raw native identity. It crops the rectangle out of the
/// frame the caller was already given, so the pixels are the same pixels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ZoomArgs {
    pub lease_id: LeaseId,
    pub observation_id: ObservationId,
    pub rect: ObservationRect,
}

impl ZoomArgs {
    pub fn new(lease_id: LeaseId, observation_id: ObservationId, rect: ObservationRect) -> Self {
        Self {
            lease_id,
            observation_id,
            rect,
        }
    }
}

/// Model-visible arguments for continuing a paused lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContinueArgs {
    pub lease_id: LeaseId,
    pub handoff_generation: u64,
}

impl ContinueArgs {
    pub fn new(lease_id: LeaseId, handoff_generation: u64) -> Self {
        Self {
            lease_id,
            handoff_generation,
        }
    }
}

/// Model-visible arguments for closing one broker-owned lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CloseArgs {
    pub lease_id: LeaseId,
}

impl CloseArgs {
    pub fn new(lease_id: LeaseId) -> Self {
        Self { lease_id }
    }
}

/// A model-visible broker operation.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OperationRequest {
    Open(OpenArgs),
    Observe(ObserveArgs),
    Act(ActArgs),
    Zoom(ZoomArgs),
    Discover(DiscoverArgs),
    Status(StatusArgs),
    Takeover,
    Continue(ContinueArgs),
    EndTurn,
    Stop,
    Close(CloseArgs),
}

/// The operation kind recorded in a receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Open,
    Observe,
    Act,
    Zoom,
    Discover,
    Status,
    Takeover,
    Continue,
    EndTurn,
    Stop,
    Close,
}

impl OperationRequest {
    pub fn kind(&self) -> OperationKind {
        match self {
            Self::Open(_) => OperationKind::Open,
            Self::Observe(_) => OperationKind::Observe,
            Self::Act(_) => OperationKind::Act,
            Self::Zoom(_) => OperationKind::Zoom,
            Self::Discover(_) => OperationKind::Discover,
            Self::Status(_) => OperationKind::Status,
            Self::Takeover => OperationKind::Takeover,
            Self::Continue(_) => OperationKind::Continue,
            Self::EndTurn => OperationKind::EndTurn,
            Self::Stop => OperationKind::Stop,
            Self::Close(_) => OperationKind::Close,
        }
    }
}

/// A model-facing operation.
///
/// This type is deliberately incapable of expressing trusted desktop control
/// operations (`Takeover`, `Continue`, `Stop`, `EndTurn`, `Close`). Those are
/// reachable only through the trusted [`ComputerBroker::execute`] path, which
/// requires resolved [`TrustedRequester`] scope and is gated on grant role.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelOperationRequest {
    Open(OpenArgs),
    Observe(ObserveArgs),
    Act(ActArgs),
    Zoom(ZoomArgs),
    Discover(DiscoverArgs),
    Status(StatusArgs),
}

impl ModelOperationRequest {
    pub fn kind(&self) -> OperationKind {
        match self {
            Self::Open(_) => OperationKind::Open,
            Self::Observe(_) => OperationKind::Observe,
            Self::Act(_) => OperationKind::Act,
            Self::Zoom(_) => OperationKind::Zoom,
            Self::Discover(_) => OperationKind::Discover,
            Self::Status(_) => OperationKind::Status,
        }
    }
}

/// Arguments for discovering the computers and adapters visible to the
/// requester's crew.  No native identity is returned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiscoverArgs {}

impl DiscoverArgs {
    pub fn new() -> Self {
        Self {}
    }
}

impl Default for DiscoverArgs {
    fn default() -> Self {
        Self::new()
    }
}

/// Model-visible arguments for reading the status of one broker-owned lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StatusArgs {
    pub lease_id: LeaseId,
}

impl StatusArgs {
    pub fn new(lease_id: LeaseId) -> Self {
        Self { lease_id }
    }
}

/// Receipt completion state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Completed,
    Partial,
    Uncertain,
}

/// The idempotent result of a broker operation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Receipt {
    pub request_id: RequestId,
    pub operation: OperationKind,
    pub status: ReceiptStatus,
    pub lease_ids: Vec<LeaseId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation: Option<Observation>,
    /// The image this operation produced, if any.
    ///
    /// The receipt carries metadata only.  The bytes are claimed separately,
    /// so a retained receipt can never pin a screenshot in memory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageSnapshot>,
    /// What a discovery call found, if this was a discovery.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discover: Option<DiscoverReport>,
    /// How many actions the adapter applied, if this was an action batch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions_applied: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handoff_generation: Option<u64>,
    pub may_have_acted: bool,
    pub actions_replayed: bool,
    pub fresh_observation_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<BrokerError>,
}

/// One live observation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub observation_id: ObservationId,
    pub lease_id: LeaseId,
    pub handoff_generation: u64,
    pub observation_generation: u64,
    pub grant_revision: u64,
    pub frame: FrameIdentity,
    pub expires_at_unix_ms: u64,
    pub consumed: bool,
}

/// Adapter-level error categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterErrorCode {
    InvalidArguments,
    WindowBusy,
    WindowMoved,
    WindowClosed,
    FocusLost,
    PersonInterrupted,
    DispatchUncertain,
    Unavailable,
}

/// What an adapter can promise about the native resource after a failure.
///
/// The distinction matters when an open fails: the broker must know whether
/// it may release the computer, whether it must keep the computer reserved
/// because a helper is still running, or whether it simply cannot tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterRecovery {
    /// No native resource remains.  The broker may release the reservation.
    Clean,
    /// A native session is still running.  The broker keeps the reservation
    /// and records the handle so cleanup can be retried.
    NativeSession(String),
    /// The adapter cannot say.  The broker keeps the reservation.
    Unknown,
}

/// An error reported by a native adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterError {
    pub code: AdapterErrorCode,
    pub message: String,
    pub may_have_acted: bool,
    /// Whether the actions of a failed batch were replayed.
    pub actions_replayed: bool,
    /// What the adapter can promise about the native resource, if anything.
    pub recovery: AdapterRecovery,
}

impl AdapterError {
    pub fn new(code: AdapterErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            may_have_acted: false,
            actions_replayed: false,
            recovery: AdapterRecovery::Unknown,
        }
    }

    pub fn uncertain(code: AdapterErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            may_have_acted: true,
            actions_replayed: false,
            recovery: AdapterRecovery::Unknown,
        }
    }

    /// The adapter is certain that no native resource remains.
    pub fn clean(code: AdapterErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            may_have_acted: false,
            actions_replayed: false,
            recovery: AdapterRecovery::Clean,
        }
    }

    /// The adapter is certain that a native session is still running.
    pub fn with_native_session(
        code: AdapterErrorCode,
        native_session_id: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            may_have_acted: false,
            actions_replayed: false,
            recovery: AdapterRecovery::NativeSession(native_session_id.into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterOpenRequest {
    pub computer_id: String,
    pub app: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterOpenResult {
    pub native_session_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterObserveRequest {
    pub native_session_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterObservation {
    pub frame: FrameIdentity,
    /// The captured pixels, when the adapter has them.
    pub image: Option<AdapterImage>,
}

/// The captured pixels for one observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterImage {
    pub png: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterActRequest {
    pub native_session_id: String,
    pub observation_id: ObservationId,
    pub handoff_generation: u64,
    pub observation_generation: u64,
    pub frame: FrameIdentity,
    /// The batch of actions to perform, in order.
    ///
    /// The batch is dispatched once.  The helper applies the actions in the
    /// order they were given and reports how many of them it applied.
    pub actions: Vec<ComputerAction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterActResult {
    pub acted: bool,
    pub mapping_changed: bool,
    /// How many actions the adapter actually applied.
    pub actions_applied: usize,
}

/// One application the adapter can see, without any native identity.
///
/// The window handle, the process id and the process start time never leave
/// the adapter.  A model sees a public app id and a human-readable title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterApp {
    /// A stable, public identifier for the application.
    pub app_id: String,
    /// The window title the person sees.
    pub title: String,
}

/// The request for one read-only crop of an observed frame.
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterZoomRequest {
    pub native_session_id: String,
    pub observation_id: ObservationId,
    pub handoff_generation: u64,
    pub observation_generation: u64,
    /// The frame the crop is taken from.
    pub source_frame: FrameIdentity,
    pub rect: ObservationRect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdapterZoomResult {
    pub frame: FrameIdentity,
    pub image: AdapterImage,
    /// A crop never changes the coordinate mapping of the source frame.
    pub mapping_changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterStatus {
    pub can_continue: bool,
    pub paused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterCleanupResult {
    /// The helper process is gone.
    pub terminated: bool,
    /// The helper confirmed that its native cleanup finished.
    ///
    /// A lease is released only when both are true.  A helper that exited
    /// with an uncertain cleanup leaves its lease reserved.
    pub cleanup_confirmed: bool,
}

/// The number of helpers that confirmed their cleanup, and the number that
/// did not.
///
/// The two are kept apart on purpose.  A helper that is still alive is not
/// a finished one, and a shutdown report that rounds that away would
/// describe a native session that may still be doing something as though it
/// were gone.
pub fn cleanup_counts(results: &[(String, bool)]) -> (usize, usize) {
    let pending = results.iter().filter(|(_, confirmed)| !*confirmed).count();
    (results.len() - pending, pending)
}

/// The transport boundary for a native computer helper.
pub trait ComputerAdapter: Send + Sync {
    fn adapter_id(&self) -> &str;

    /// The public computer this adapter drives.
    ///
    /// The id is a label, not an authority: the broker still decides which
    /// requester may lease it.
    fn computer_id(&self) -> String;

    /// List the applications this adapter can currently see.
    ///
    /// Discovery is read-only.  It never starts a helper that would own a
    /// lease, and it never returns native identity.
    fn discover<'a>(&'a self) -> AdapterFuture<'a, Result<Vec<AdapterApp>, AdapterError>>;

    fn open<'a>(
        &'a self,
        request: AdapterOpenRequest,
    ) -> AdapterFuture<'a, Result<AdapterOpenResult, AdapterError>>;

    fn observe<'a>(
        &'a self,
        request: AdapterObserveRequest,
    ) -> AdapterFuture<'a, Result<AdapterObservation, AdapterError>>;

    fn act<'a>(
        &'a self,
        request: AdapterActRequest,
    ) -> AdapterFuture<'a, Result<AdapterActResult, AdapterError>>;

    fn zoom<'a>(
        &'a self,
        request: AdapterZoomRequest,
    ) -> AdapterFuture<'a, Result<AdapterZoomResult, AdapterError>>;

    fn status<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<AdapterStatus, AdapterError>>;

    fn close<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>>;

    fn pause<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>>;

    fn resume<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>>;

    fn cleanup<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<AdapterCleanupResult, AdapterError>>;

    /// Abort native input that may still be in flight.
    fn abort_input<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>>;

    /// Stop every helper this adapter still owns and report, for each one,
    /// whether its cleanup was confirmed.
    ///
    /// The application shutdown path calls this so a helper process is never
    /// left running after the window has gone.  An adapter that owns no
    /// process answers with an empty list.  A helper that is still alive
    /// when the list is built is reported as unconfirmed, because a lease
    /// whose native cleanup was not confirmed must not be described as
    /// finished.
    fn shutdown_all<'a>(&'a self) -> AdapterFuture<'a, Vec<(String, bool)>>;
}

/// Calls recorded by the in-memory fake adapter.
#[derive(Clone, Debug, PartialEq)]
pub enum FakeAdapterCall {
    Open {
        computer_id: String,
        app: String,
    },
    Observe {
        native_session_id: String,
    },
    Act {
        native_session_id: String,
        actions: Vec<ComputerAction>,
    },
    Discover,
    Zoom {
        native_session_id: String,
        observation_id: ObservationId,
        source_frame: FrameIdentity,
        rect: ObservationRect,
    },
    Status {
        native_session_id: String,
    },
    Close {
        native_session_id: String,
    },
    Pause {
        native_session_id: String,
    },
    Resume {
        native_session_id: String,
    },
    Cleanup {
        native_session_id: String,
    },
    AbortInput {
        native_session_id: String,
    },
}

#[derive(Default)]
struct FakeAdapterState {
    next_native: u64,
    sessions: HashMap<String, FakeAdapterSession>,
    calls: Vec<FakeAdapterCall>,
    cleanup_uncertain: bool,
    open_busy: bool,
    observe_delay: Duration,
    act_mapping_changed: bool,
    act_error: Option<AdapterErrorCode>,
    can_continue: bool,
    /// What the adapter reports when the application asks it to stop.
    shutdown_report: Vec<(String, bool)>,
}

#[derive(Default)]
struct FakeAdapterSession {
    paused: bool,
    closed: bool,
}

/// The width of the deterministic frame the fake adapter reports.
const FAKE_FRAME_WIDTH: u32 = 1920;
/// The height of the deterministic frame the fake adapter reports.
const FAKE_FRAME_HEIGHT: u32 = 1080;

/// The deterministic capture the fake adapter reports.
///
/// The bytes are generated once and shared, so a broker test that observes
/// many times does not pay for the same encoding every time.
fn fake_source_png() -> &'static Vec<u8> {
    static PNG: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    PNG.get_or_init(|| {
        let picture = image::RgbaImage::from_fn(FAKE_FRAME_WIDTH, FAKE_FRAME_HEIGHT, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 0x40, 0xff])
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(picture)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("the fake capture encodes");
        png
    })
}

/// A deterministic frame id for one fake crop.
fn fake_crop_frame_id(source_frame_id: &str, rect: &ObservationRect) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(b"xeloxy-fake-crop-v1");
    digest.update(source_frame_id.as_bytes());
    digest.update(rect.x.to_le_bytes());
    digest.update(rect.y.to_le_bytes());
    digest.update(rect.width.to_le_bytes());
    digest.update(rect.height.to_le_bytes());
    let value = digest.finalize();
    format!(
        "crop-{}",
        value
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

/// A deterministic in-memory adapter for broker tests.
pub struct FakeComputerAdapter {
    adapter_id: String,
    state: Mutex<FakeAdapterState>,
}

impl FakeComputerAdapter {
    pub fn new(adapter_id: impl Into<String>) -> Self {
        Self {
            adapter_id: adapter_id.into(),
            state: Mutex::new(FakeAdapterState {
                can_continue: true,
                ..FakeAdapterState::default()
            }),
        }
    }

    pub fn calls(&self) -> Vec<FakeAdapterCall> {
        self.lock_state().calls.clone()
    }

    pub fn set_cleanup_uncertain(&self, uncertain: bool) {
        self.lock_state().cleanup_uncertain = uncertain;
    }

    /// Say what this adapter reports when the application asks it to stop.
    ///
    /// The pair is the native session and whether its cleanup was
    /// confirmed.  The fake adapter owns no process, so the report is
    /// whatever a test needs it to be.
    pub fn set_shutdown_report(&self, report: Vec<(String, bool)>) {
        self.lock_state().shutdown_report = report;
    }

    pub fn set_open_busy(&self, busy: bool) {
        self.lock_state().open_busy = busy;
    }

    pub fn set_observe_delay(&self, delay: Duration) {
        self.lock_state().observe_delay = delay;
    }

    pub fn set_act_mapping_changed(&self, changed: bool) {
        self.lock_state().act_mapping_changed = changed;
    }

    pub fn set_act_error(&self, error: Option<AdapterErrorCode>) {
        self.lock_state().act_error = error;
    }

    pub fn set_can_continue(&self, can_continue: bool) {
        self.lock_state().can_continue = can_continue;
    }

    pub fn active_session_count(&self) -> usize {
        self.lock_state().sessions.len()
    }

    fn lock_state(&self) -> MutexGuard<'_, FakeAdapterState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl ComputerAdapter for FakeComputerAdapter {
    fn adapter_id(&self) -> &str {
        &self.adapter_id
    }

    fn computer_id(&self) -> String {
        format!("fake-computer:{}", self.adapter_id)
    }

    fn discover<'a>(&'a self) -> AdapterFuture<'a, Result<Vec<AdapterApp>, AdapterError>> {
        Box::pin(async move {
            self.lock_state().calls.push(FakeAdapterCall::Discover);
            Ok(vec![
                AdapterApp {
                    app_id: "notepad".to_owned(),
                    title: "Untitled - Notepad".to_owned(),
                },
                AdapterApp {
                    app_id: "paint".to_owned(),
                    title: "Untitled - Paint".to_owned(),
                },
            ])
        })
    }

    fn open<'a>(
        &'a self,
        request: AdapterOpenRequest,
    ) -> AdapterFuture<'a, Result<AdapterOpenResult, AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Open {
                computer_id: request.computer_id,
                app: request.app,
            });
            if state.open_busy {
                return Err(AdapterError::new(
                    AdapterErrorCode::WindowBusy,
                    "the fake adapter reports a busy window",
                ));
            }
            state.next_native += 1;
            let native_session_id = format!("{}-native-{}", self.adapter_id, state.next_native);
            state.sessions.insert(
                native_session_id.clone(),
                FakeAdapterSession {
                    paused: false,
                    closed: false,
                },
            );
            Ok(AdapterOpenResult { native_session_id })
        })
    }

    fn observe<'a>(
        &'a self,
        request: AdapterObserveRequest,
    ) -> AdapterFuture<'a, Result<AdapterObservation, AdapterError>> {
        Box::pin(async move {
            let delay = self.lock_state().observe_delay;
            self.lock_state().calls.push(FakeAdapterCall::Observe {
                native_session_id: request.native_session_id.clone(),
            });
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            if !self
                .lock_state()
                .sessions
                .contains_key(&request.native_session_id)
            {
                return Err(AdapterError::new(
                    AdapterErrorCode::WindowClosed,
                    "the fake native session is closed",
                ));
            }
            Ok(AdapterObservation {
                frame: FrameIdentity {
                    window_id: request.native_session_id.clone(),
                    frame_id: "frame-1".to_owned(),
                    width: FAKE_FRAME_WIDTH,
                    height: FAKE_FRAME_HEIGHT,
                },
                image: Some(AdapterImage {
                    png: fake_source_png().clone(),
                }),
            })
        })
    }

    fn act<'a>(
        &'a self,
        request: AdapterActRequest,
    ) -> AdapterFuture<'a, Result<AdapterActResult, AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            let applied = request.actions.len();
            state.calls.push(FakeAdapterCall::Act {
                native_session_id: request.native_session_id.clone(),
                actions: request.actions,
            });
            if let Some(code) = state.act_error {
                return Err(AdapterError::new(code, "the fake adapter action failed"));
            }
            Ok(AdapterActResult {
                acted: applied > 0,
                mapping_changed: state.act_mapping_changed,
                actions_applied: applied,
            })
        })
    }

    fn zoom<'a>(
        &'a self,
        request: AdapterZoomRequest,
    ) -> AdapterFuture<'a, Result<AdapterZoomResult, AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Zoom {
                native_session_id: request.native_session_id.clone(),
                observation_id: request.observation_id.clone(),
                source_frame: request.source_frame.clone(),
                rect: request.rect,
            });
            if !request
                .rect
                .fits(request.source_frame.width, request.source_frame.height)
            {
                return Err(AdapterError::new(
                    AdapterErrorCode::InvalidArguments,
                    "the zoom rectangle is outside the observed frame",
                ));
            }
            let source =
                image::load_from_memory(fake_source_png().as_slice()).map_err(|error| {
                    AdapterError::new(
                        AdapterErrorCode::Unavailable,
                        format!("the fake capture could not be decoded: {error}"),
                    )
                })?;
            let rgba = source.to_rgba8();
            let rect = request.rect;
            let cropped = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(
                rect.width,
                rect.height,
                |column, row| *rgba.get_pixel(rect.x + column, rect.y + row),
            ));
            let mut png = Vec::new();
            cropped
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|error| {
                    AdapterError::new(
                        AdapterErrorCode::Unavailable,
                        format!("the fake crop could not be encoded: {error}"),
                    )
                })?;
            Ok(AdapterZoomResult {
                frame: FrameIdentity {
                    window_id: request.source_frame.window_id.clone(),
                    frame_id: fake_crop_frame_id(&request.source_frame.frame_id, &rect),
                    width: rect.width,
                    height: rect.height,
                },
                image: AdapterImage { png },
                mapping_changed: false,
            })
        })
    }

    fn status<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<AdapterStatus, AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Status {
                native_session_id: native_session_id.to_owned(),
            });
            let session = state.sessions.get(native_session_id).ok_or_else(|| {
                AdapterError::new(AdapterErrorCode::WindowClosed, "the fake session is closed")
            })?;
            Ok(AdapterStatus {
                can_continue: state.can_continue,
                paused: session.paused,
            })
        })
    }

    fn close<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Close {
                native_session_id: native_session_id.to_owned(),
            });
            if let Some(session) = state.sessions.get_mut(native_session_id) {
                session.closed = true;
            }
            Ok(())
        })
    }

    fn pause<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Pause {
                native_session_id: native_session_id.to_owned(),
            });
            if let Some(session) = state.sessions.get_mut(native_session_id) {
                session.paused = true;
            }
            Ok(())
        })
    }

    fn resume<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Resume {
                native_session_id: native_session_id.to_owned(),
            });
            if let Some(session) = state.sessions.get_mut(native_session_id) {
                session.paused = false;
            }
            Ok(())
        })
    }

    fn cleanup<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<AdapterCleanupResult, AdapterError>> {
        Box::pin(async move {
            let mut state = self.lock_state();
            state.calls.push(FakeAdapterCall::Cleanup {
                native_session_id: native_session_id.to_owned(),
            });
            if state.cleanup_uncertain {
                // The helper is gone, but it did not confirm that its native
                // cleanup finished.  The broker keeps the lease reserved.
                return Ok(AdapterCleanupResult {
                    terminated: true,
                    cleanup_confirmed: false,
                });
            }
            state.sessions.remove(native_session_id);
            Ok(AdapterCleanupResult {
                terminated: true,
                cleanup_confirmed: true,
            })
        })
    }

    fn abort_input<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            self.lock_state().calls.push(FakeAdapterCall::AbortInput {
                native_session_id: native_session_id.to_owned(),
            });
            Ok(())
        })
    }

    fn shutdown_all<'a>(&'a self) -> AdapterFuture<'a, Vec<(String, bool)>> {
        Box::pin(async move {
            // The fake adapter owns no process, so the report is whatever a
            // test told it to answer with.  The default is an empty list,
            // which means "no helper was left running".
            self.lock_state().shutdown_report.clone()
        })
    }
}

#[derive(Clone)]
struct GrantRecord {
    grant: Grant,
    profile: MemberProfile,
    parent_session_id: Option<String>,
    chat_id: String,
    frame: Option<FrameIdentity>,
}

#[derive(Clone)]
struct LeaseRecord {
    lease_id: LeaseId,
    grant_id: GrantId,
    session_id: String,
    adapter_id: String,
    native_session_id: String,
    computer_id: String,
    app: String,
    handoff_generation: u64,
    observation_generation: u64,
    cleanup_state: CleanupState,
    paused: bool,
    paused_handoff_generation: Option<u64>,
    can_continue: bool,
}

impl LeaseRecord {
    fn snapshot(&self) -> LeaseSnapshot {
        LeaseSnapshot {
            lease_id: self.lease_id.clone(),
            grant_id: self.grant_id.clone(),
            adapter_id: self.adapter_id.clone(),
            native_session_id: self.native_session_id.clone(),
            computer_id: self.computer_id.clone(),
            app: self.app.clone(),
            handoff_generation: self.handoff_generation,
            observation_generation: self.observation_generation,
            cleanup_state: self.cleanup_state,
            paused: self.paused,
            can_continue: self.can_continue,
        }
    }
}

#[derive(Clone)]
struct Reservation {
    lease_id: LeaseId,
    session_id: String,
    /// The native session, once the adapter reported one.
    ///
    /// It is kept so an open that failed after the helper started can still
    /// be cleaned up instead of being silently abandoned.
    native_session_id: Option<String>,
    canceled: bool,
}

#[derive(Clone)]
struct ObservationRecord {
    observation: Observation,
    expires_at: tokio::time::Instant,
}

/// One retained image.
///
/// The bytes are held behind an `Arc` so a claim does not copy a screenshot.
#[derive(Clone)]
struct ImageRecord {
    source_observation_id: ObservationId,
    /// The frame the image was produced from.
    ///
    /// For a crop this is the full observed frame, not the cropped one.
    source_frame: FrameIdentity,
    mime_type: String,
    png: Arc<Vec<u8>>,
}

#[derive(Clone, Default)]
struct CrewHandoff {
    generation: u64,
    active: bool,
    transitioning: bool,
}

struct FocusWaiter {
    token: u64,
    sender: oneshot::Sender<()>,
}

#[derive(Default)]
struct FocusState {
    holder: Option<u64>,
    waiters: VecDeque<FocusWaiter>,
}

#[derive(Clone)]
struct CompletedRequest {
    session_id: String,
    chat_id: String,
    operation: OperationRequest,
    outcome: Result<Receipt, BrokerError>,
}

#[derive(Default)]
struct BrokerState {
    grants: HashMap<String, GrantRecord>,
    canonical_roots: HashMap<String, String>,
    leases: HashMap<LeaseId, LeaseRecord>,
    reservations: HashMap<String, Reservation>,
    observations: HashMap<ObservationId, ObservationRecord>,
    /// The order observations were made in, so eviction is FIFO.
    observation_order: VecDeque<ObservationId>,
    images: HashMap<ImageId, ImageRecord>,
    /// The order images were stored in, so eviction is FIFO.
    image_order: VecDeque<ImageId>,
    /// The total number of retained image bytes.
    image_bytes: usize,
    completed_requests: HashMap<RequestId, CompletedRequest>,
    completed_order: VecDeque<RequestId>,
    request_locks: HashMap<RequestId, Arc<AsyncMutex<()>>>,
    chat_locks: HashMap<String, Arc<AsyncMutex<()>>>,
    crew_locks: HashMap<String, Arc<AsyncMutex<()>>>,
    focus: HashMap<String, FocusState>,
    crew_handoff: HashMap<String, CrewHandoff>,
    next_focus_token: u64,
}

#[derive(Clone)]
struct BrokerConfig {
    observation_ttl: Duration,
}

struct BrokerInner {
    state: Mutex<BrokerState>,
    adapters: HashMap<String, Arc<dyn ComputerAdapter>>,
    config: BrokerConfig,
}

/// A permission to interact with one computer's focused window.
pub struct FocusPermit {
    inner: Arc<BrokerInner>,
    computer_id: String,
    token: u64,
}

impl std::fmt::Debug for FocusPermit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FocusPermit")
            .field("computer_id", &self.computer_id)
            .field("token", &self.token)
            .finish()
    }
}

impl Drop for FocusPermit {
    fn drop(&mut self) {
        release_focus(&self.inner, &self.computer_id, self.token);
    }
}

/// The in-memory broker.
#[derive(Clone)]
pub struct ComputerBroker {
    inner: Arc<BrokerInner>,
}

impl ComputerBroker {
    /// Create a broker with the production 60-second observation lifetime.
    pub fn new(adapters: Vec<Arc<dyn ComputerAdapter>>) -> Result<Self, BrokerError> {
        Self::with_observation_ttl(adapters, DEFAULT_OBSERVATION_TTL)
    }

    /// Create a broker with an explicit observation lifetime.  Production
    /// callers should use [`Self::new`].
    pub fn with_observation_ttl(
        adapters: Vec<Arc<dyn ComputerAdapter>>,
        observation_ttl: Duration,
    ) -> Result<Self, BrokerError> {
        let mut registered = HashMap::new();
        for adapter in adapters {
            let id = adapter.adapter_id().to_owned();
            if id.is_empty() {
                return Err(BrokerError::invalid_arguments(
                    "an adapter must have a non-empty id",
                ));
            }
            if registered.insert(id.clone(), adapter).is_some() {
                return Err(BrokerError::invalid_arguments(format!(
                    "adapter id {id:?} is registered more than once"
                )));
            }
        }
        Ok(Self {
            inner: Arc::new(BrokerInner {
                state: Mutex::new(BrokerState::default()),
                adapters: registered,
                config: BrokerConfig { observation_ttl },
            }),
        })
    }

    pub fn observation_ttl(&self) -> Duration {
        self.inner.config.observation_ttl
    }

    /// Grant the canonical root session.
    pub fn grant_root(
        &self,
        requester: &TrustedRequester,
        profile: MemberProfile,
    ) -> Result<Grant, BrokerError> {
        if requester.role != SessionRole::Root {
            return Err(BrokerError::invalid_arguments(
                "only a trusted root requester can create a root grant",
            ));
        }
        if requester.session_id.is_empty() {
            return Err(BrokerError::missing_session(
                "the trusted root session id is required",
            ));
        }
        if requester.canonical_root_session_id != requester.session_id {
            return Err(BrokerError::invalid_arguments(
                "a root grant must use itself as the canonical root",
            ));
        }
        if requester.chat_id.is_empty() {
            return Err(BrokerError::invalid_arguments(
                "the trusted chat id is required",
            ));
        }
        validate_profile(&profile)?;

        let mut state = self.lock_state();
        if state.grants.contains_key(&requester.session_id) {
            return Err(BrokerError::invalid_arguments(
                "the trusted session already has a computer grant",
            ));
        }
        if state
            .canonical_roots
            .contains_key(&requester.canonical_root_session_id)
        {
            return Err(BrokerError::invalid_arguments(
                "the canonical root already has a root grant",
            ));
        }
        let grant = Grant {
            grant_id: GrantId(Uuid::new_v4().to_string()),
            trusted_session_id: requester.session_id.clone(),
            canonical_root_session_id: requester.canonical_root_session_id.clone(),
            role: SessionRole::Root,
            revision: 1,
            enabled: true,
            state: MemberState::Waiting,
        };
        state.canonical_roots.insert(
            requester.canonical_root_session_id.clone(),
            requester.session_id.clone(),
        );
        state.grants.insert(
            requester.session_id.clone(),
            GrantRecord {
                grant: grant.clone(),
                profile,
                parent_session_id: None,
                chat_id: requester.chat_id.clone(),
                frame: None,
            },
        );
        Ok(grant)
    }

    /// Join a child to exactly one validated canonical root.
    pub fn join_crew(
        &self,
        requester: &TrustedRequester,
        profile: MemberProfile,
    ) -> Result<Grant, BrokerError> {
        if requester.role != SessionRole::Child {
            return Err(BrokerError::invalid_arguments(
                "only a trusted child requester can join a crew",
            ));
        }
        if requester.session_id.is_empty() {
            return Err(BrokerError::missing_session(
                "the trusted session id is required",
            ));
        }
        if requester.canonical_root_session_id.is_empty() {
            return Err(BrokerError::invalid_arguments(
                "the trusted canonical root hint is required",
            ));
        }
        if requester.canonical_root_session_id == requester.session_id {
            return Err(BrokerError::invalid_arguments(
                "a child cannot be its own canonical root",
            ));
        }
        if requester.chat_id.is_empty() {
            return Err(BrokerError::invalid_arguments(
                "the trusted chat id is required",
            ));
        }
        validate_profile(&profile)?;

        let mut state = self.lock_state();
        if state.grants.contains_key(&requester.session_id) {
            return Err(BrokerError::invalid_arguments(
                "the trusted session already joined a canonical root",
            ));
        }
        let canonical_root = state
            .grants
            .get(&requester.canonical_root_session_id)
            .ok_or_else(|| {
                BrokerError::session_unknown("the trusted canonical root is not granted")
            })?;
        if canonical_root.grant.role != SessionRole::Root
            || canonical_root.grant.canonical_root_session_id != requester.canonical_root_session_id
        {
            return Err(BrokerError::invalid_arguments(
                "the trusted root hint does not name the canonical root",
            ));
        }

        if let Some(parent_session_id) = requester.parent_session_id.as_deref() {
            if parent_session_id == requester.session_id {
                return Err(BrokerError::invalid_arguments(
                    "a session cannot be its own crew ancestor",
                ));
            }
            let parent = state.grants.get(parent_session_id).ok_or_else(|| {
                BrokerError::session_unknown("the trusted parent session is not granted")
            })?;
            if parent.grant.canonical_root_session_id != requester.canonical_root_session_id {
                return Err(BrokerError::invalid_arguments(
                    "the trusted parent belongs to a different canonical root",
                ));
            }
            let mut seen = HashSet::new();
            let mut cursor = parent.grant.trusted_session_id.clone();
            let mut depth: usize = 0;
            while let Some(record) = state.grants.get(&cursor) {
                if !seen.insert(cursor.clone()) {
                    return Err(BrokerError::invalid_arguments(
                        "the trusted crew ancestry already contains a cycle",
                    ));
                }
                if cursor == requester.session_id {
                    return Err(BrokerError::invalid_arguments(
                        "the trusted crew ancestry would create a cycle",
                    ));
                }
                let Some(parent_id) = record.parent_session_id.as_deref() else {
                    break;
                };
                cursor = parent_id.to_owned();
                depth = depth.saturating_add(1);
                if depth >= MAX_ANCESTRY_DEPTH {
                    return Err(BrokerError::invalid_arguments(
                        "the trusted crew ancestry exceeds the maximum depth",
                    ));
                }
            }
        }

        let grant = Grant {
            grant_id: GrantId(Uuid::new_v4().to_string()),
            trusted_session_id: requester.session_id.clone(),
            canonical_root_session_id: requester.canonical_root_session_id.clone(),
            role: SessionRole::Child,
            revision: 1,
            enabled: true,
            state: MemberState::Waiting,
        };
        state.grants.insert(
            requester.session_id.clone(),
            GrantRecord {
                grant: grant.clone(),
                profile,
                parent_session_id: requester.parent_session_id.clone(),
                chat_id: requester.chat_id.clone(),
                frame: None,
            },
        );
        Ok(grant)
    }

    /// Make sure a trusted session has a computer grant, without creating a
    /// second one.
    ///
    /// The bridge calls this for the canonical root and then for every
    /// descendant, root first.  An existing grant that matches the requested
    /// scope is returned unchanged; a grant that names a different canonical
    /// root or a different chat is refused rather than replaced, because a
    /// session that belongs to two crews has no honest owner.
    pub fn ensure_grant(
        &self,
        requester: &TrustedRequester,
        profile: MemberProfile,
    ) -> Result<Grant, BrokerError> {
        let existing = {
            let state = self.lock_state();
            state
                .grants
                .get(&requester.session_id)
                .map(|record| record.grant.clone())
        };
        if let Some(grant) = existing {
            if grant.role != requester.role
                || grant.canonical_root_session_id != requester.canonical_root_session_id
            {
                return Err(BrokerError::session_unknown(
                    "the trusted session already joined a different canonical root",
                ));
            }
            if requester.role == SessionRole::Child
                && grant.canonical_root_session_id == requester.session_id
            {
                return Err(BrokerError::session_unknown(
                    "the trusted child scope names itself as the canonical root",
                ));
            }
            return Ok(grant);
        }
        match requester.role {
            SessionRole::Root => self.grant_root(requester, profile),
            SessionRole::Child => self.join_crew(requester, profile),
        }
    }

    /// Change a crew member's grant revision.  Existing observations become
    /// stale immediately.
    pub fn revise_grant(
        &self,
        requester: &TrustedRequester,
        target_session_id: &str,
    ) -> Result<Grant, BrokerError> {
        let requester_grant = self.resolve_requester(requester)?;
        if requester_grant.grant.role != SessionRole::Root {
            return Err(BrokerError::invalid_arguments(
                "only the root can revise a crew grant",
            ));
        }
        let mut state = self.lock_state();
        let target = state.grants.get(target_session_id).ok_or_else(|| {
            BrokerError::session_unknown("the target crew session is not granted")
        })?;
        if target.grant.canonical_root_session_id != requester_grant.grant.canonical_root_session_id
        {
            return Err(BrokerError::session_unknown(
                "the target crew session belongs to another root",
            ));
        }
        let updated_grant = {
            let target = state.grants.get_mut(target_session_id).ok_or_else(|| {
                BrokerError::session_unknown("the target crew session is not granted")
            })?;
            target.grant.revision += 1;
            target.grant.clone()
        };
        let lease_ids = state
            .leases
            .values()
            .filter(|lease| lease.session_id == target_session_id)
            .map(|lease| lease.lease_id.clone())
            .collect::<Vec<_>>();
        for lease_id in lease_ids {
            invalidate_lease_observations_in_state(&mut state, &lease_id);
        }
        Ok(updated_grant)
    }

    /// Return the crew inventory visible to the requester.
    pub fn inventory(&self, requester: &TrustedRequester) -> Result<CrewInventory, BrokerError> {
        let grant = self.resolve_requester(requester)?;
        let state = self.lock_state();
        let mut members = Vec::new();
        for record in state.grants.values() {
            let visible = if grant.grant.role == SessionRole::Root {
                record.grant.canonical_root_session_id == grant.grant.canonical_root_session_id
            } else {
                record.grant.trusted_session_id == grant.grant.trusted_session_id
            };
            if !visible {
                continue;
            }
            let lease_ids = state
                .leases
                .values()
                .filter(|lease| lease.session_id == record.grant.trusted_session_id)
                .map(|lease| lease.lease_id.clone())
                .collect::<Vec<_>>();
            members.push(CrewMember {
                trusted_session_id: record.grant.trusted_session_id.clone(),
                display_name: record.profile.display_name.clone(),
                app: record.profile.app.clone(),
                state: record.grant.state,
                intent: record.profile.intent.clone(),
                frame: record.frame.clone(),
                lease_ids,
            });
        }
        members.sort_by(|left, right| left.trusted_session_id.cmp(&right.trusted_session_id));
        Ok(CrewInventory {
            viewer_session_id: requester.session_id.clone(),
            members,
        })
    }

    /// List leases currently owned by one session.
    pub fn leases_for_session(
        &self,
        requester: &TrustedRequester,
    ) -> Result<Vec<LeaseSnapshot>, BrokerError> {
        let grant = self.resolve_requester(requester)?;
        let state = self.lock_state();
        Ok(state
            .leases
            .values()
            .filter(|lease| lease.session_id == grant.grant.trusted_session_id)
            .map(|lease| lease.snapshot())
            .collect())
    }

    /// Claim the bytes behind one retained image.
    ///
    /// The claim re-checks the whole ownership chain before it returns any
    /// pixels: the caller's grant, the lease, the source observation's
    /// generation, its expiry, its single-use state, and the cleanup state.
    /// A takeover, a grant revision, an expiry, a consumed observation, or a
    /// cleanup in flight therefore withholds the image instead of leaking a
    /// screenshot the caller no longer owns.
    pub fn claim_image(
        &self,
        requester: &TrustedRequester,
        image_id: &ImageId,
    ) -> Result<ClaimedImage, BrokerError> {
        let grant = self.resolve_requester(requester)?;
        let state = self.lock_state();
        let record = state
            .images
            .get(image_id)
            .ok_or_else(|| BrokerError::observation_required("the image is no longer available"))?;
        let source = state
            .observations
            .get(&record.source_observation_id)
            .ok_or_else(|| {
                BrokerError::observation_required(
                    "the image's source observation is no longer available",
                )
            })?;
        let lease = state
            .leases
            .get(&source.observation.lease_id)
            .ok_or_else(|| BrokerError::session_unknown("the image's native lease is gone"))?;
        if lease.session_id != grant.grant.trusted_session_id {
            return Err(BrokerError::session_unknown(
                "the image belongs to another session",
            ));
        }
        if lease.cleanup_state == CleanupState::CleanupPending {
            return Err(BrokerError::cleanup_pending(
                "the native lease is awaiting confirmed cleanup",
            ));
        }
        if !grant.grant.enabled {
            return Err(BrokerError::session_required(
                "the computer grant has been disabled",
            ));
        }
        if source.observation.consumed {
            return Err(BrokerError::observation_required(
                "the image's source observation was already consumed",
            ));
        }
        if tokio::time::Instant::now() >= source.expires_at {
            return Err(BrokerError::observation_expired(
                "the image's source observation expired",
            ));
        }
        if source.observation.handoff_generation != lease.handoff_generation
            || source.observation.observation_generation != lease.observation_generation
            || source.observation.grant_revision != grant.grant.revision
        {
            return Err(BrokerError::observation_required(
                "the image belongs to an older lease, frame, or grant generation",
            ));
        }
        if record.source_frame != source.observation.frame {
            return Err(BrokerError::observation_required(
                "the image does not match its source observation's frame",
            ));
        }
        Ok(ClaimedImage {
            image_id: image_id.clone(),
            mime_type: record.mime_type.clone(),
            png: record.png.as_ref().clone(),
        })
    }

    /// Execute an operation with a broker-generated request id.
    pub async fn execute(
        &self,
        requester: &TrustedRequester,
        operation: OperationRequest,
    ) -> Result<Receipt, BrokerError> {
        let request_id = RequestId(Uuid::new_v4().to_string());
        self.execute_with_request(requester, &request_id, operation)
            .await
    }

    /// Execute or replay a trusted operation by broker-generated request id.
    ///
    /// Trusted control operations (`Takeover`, `Continue`, `EndTurn`, `Stop`,
    /// `Close`) preempt the per-chat serialization lock so a crew root can
    /// intervene even while an ordinary model chat operation holds its chat
    /// lock.  Model-facing operations use [`Self::execute_model_with_request`]
    /// instead and cannot express trusted control operations.
    ///
    /// The id can only be obtained from an earlier broker receipt.  Reusing
    /// it with identical input returns that receipt.  Reusing it with
    /// different input returns `request_conflict` before any dispatch.
    pub async fn execute_with_request(
        &self,
        requester: &TrustedRequester,
        request_id: &RequestId,
        operation: OperationRequest,
    ) -> Result<Receipt, BrokerError> {
        let request_lock = {
            let mut state = self.lock_state();
            state
                .request_locks
                .entry(request_id.clone())
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };
        let _request_guard = request_lock.lock().await;

        if let Some(completed) = self.lock_state().completed_requests.get(request_id) {
            if completed.session_id == requester.session_id
                && completed.chat_id == requester.chat_id
                && completed.operation == operation
            {
                return completed.outcome.clone();
            }
            return Err(BrokerError::request_conflict(
                "the broker request id was already used for different input",
            ));
        }

        let grant = match self.resolve_requester(requester) {
            Ok(grant) => grant,
            Err(error) => {
                self.remember_outcome(requester, request_id, operation, Err(error.clone()));
                return Err(error);
            }
        };

        // Trusted crew-control operations preempt ordinary per-chat model
        // locks so a root can stop/take over/end a turn even while a model
        // operation in the same chat holds the chat lock.  Shared state is
        // still serialized by `lock_state`, so skipping the chat lock here is
        // safe and only relaxes logical serialization.
        let is_control = Self::is_control_operation(&operation);
        // Resolve the per-chat lock (or create it) while holding the state
        // mutex, then keep its guard alive for the whole dispatch so model
        // operations serialize per chat.  Trusted control operations (takeover
        // / continue / end-turn / stop / close) skip this lock so a crew root
        // can preempt an ordinary model chat; shared state is still serialized
        // by `lock_state`.
        let chat_arc = if is_control {
            None
        } else {
            let mut state = self.lock_state();
            Some(
                state
                    .chat_locks
                    .entry(requester.chat_id.clone())
                    .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                    .clone(),
            )
        };
        let _chat_guard = match chat_arc.as_ref() {
            None => None,
            Some(arc) => Some(arc.lock().await),
        };

        let outcome = self.dispatch(&grant, request_id, operation.clone()).await;
        self.remember_outcome(requester, request_id, operation, outcome.clone());
        outcome
    }

    /// Execute or replay a model-facing operation by broker-generated request id.
    ///
    /// [`ModelOperationRequest`] cannot express trusted desktop control
    /// operations (`Takeover`, `Continue`, `Stop`, `EndTurn`), so the model is
    /// type-incapable of issuing them.  `Discover` and `Status` are exposed as
    /// model operations.  Operations are bound to the requester's canonical
    /// chat and serialized per chat.
    pub async fn execute_model_with_request(
        &self,
        requester: &TrustedRequester,
        request_id: &RequestId,
        operation: ModelOperationRequest,
    ) -> Result<Receipt, BrokerError> {
        let trusted = match operation {
            ModelOperationRequest::Open(args) => OperationRequest::Open(args),
            ModelOperationRequest::Observe(args) => OperationRequest::Observe(args),
            ModelOperationRequest::Act(args) => OperationRequest::Act(args),
            ModelOperationRequest::Zoom(args) => OperationRequest::Zoom(args),
            ModelOperationRequest::Discover(args) => OperationRequest::Discover(args),
            ModelOperationRequest::Status(args) => OperationRequest::Status(args),
        };
        self.execute_with_request(requester, request_id, trusted)
            .await
    }

    /// Execute a model-facing operation with a broker-generated request id.
    pub async fn execute_model(
        &self,
        requester: &TrustedRequester,
        operation: ModelOperationRequest,
    ) -> Result<Receipt, BrokerError> {
        let request_id = RequestId(Uuid::new_v4().to_string());
        self.execute_model_with_request(requester, &request_id, operation)
            .await
    }

    fn is_control_operation(operation: &OperationRequest) -> bool {
        matches!(
            operation,
            OperationRequest::Takeover
                | OperationRequest::Continue(_)
                | OperationRequest::EndTurn
                | OperationRequest::Stop
                | OperationRequest::Close(_)
        )
    }

    /// Acquire the per-computer FIFO focus slot.
    ///
    /// Most callers should use broker operations.  This lower-level method
    /// exists for a trusted bridge that must hold focus across a native
    /// transaction.  Dropping the returned permit releases the slot.
    pub async fn acquire_focus(
        &self,
        requester: &TrustedRequester,
        computer_id: &str,
    ) -> Result<FocusPermit, BrokerError> {
        let grant = self.resolve_requester(requester)?;
        self.authorize_computer(&grant, computer_id)?;
        self.acquire_focus_for_grant(computer_id).await
    }

    /// The number of queued focus waiters for a computer.
    pub fn focus_waiter_count(&self, computer_id: &str) -> usize {
        self.lock_state()
            .focus
            .get(computer_id)
            .map(|focus| focus.waiters.len())
            .unwrap_or(0)
    }

    /// Stop every helper this broker's adapters still own.
    ///
    /// The application shutdown path calls this so a native helper process
    /// is never left running after the window has gone.  Each helper is
    /// asked to close, its input is closed, and its exit is awaited; a
    /// helper that is gone *and* confirmed its cleanup is reported as
    /// finished, and anything else is reported as unconfirmed.
    ///
    /// The broker's own leases are released only for the helpers that
    /// confirmed their cleanup.  A helper that is still alive keeps its
    /// lease reserved, because a reserved lease is the honest description
    /// of a native session that may still be doing something.
    pub async fn shutdown_all(&self) -> Vec<(String, bool)> {
        let adapters: Vec<Arc<dyn ComputerAdapter>> =
            self.lock_state_adapters().into_values().collect();
        let mut results = Vec::new();
        for adapter in adapters {
            results.extend(adapter.shutdown_all().await);
        }
        results
    }

    /// The registered adapters, in a stable order.
    fn lock_state_adapters(&self) -> HashMap<String, Arc<dyn ComputerAdapter>> {
        self.inner.adapters.clone()
    }

    async fn dispatch(
        &self,
        grant: &GrantRecord,
        request_id: &RequestId,
        operation: OperationRequest,
    ) -> Result<Receipt, BrokerError> {
        match operation {
            OperationRequest::Open(args) => self.open(request_id, grant, args).await,
            OperationRequest::Observe(args) => self.observe(request_id, grant, args).await,
            OperationRequest::Act(args) => self.act(request_id, grant, args).await,
            OperationRequest::Zoom(args) => self.zoom(request_id, grant, args).await,
            OperationRequest::Discover(_) => self.discover(request_id, grant).await,
            OperationRequest::Status(args) => self.status(request_id, grant, args).await,
            OperationRequest::Takeover => self.takeover(request_id, grant).await,
            OperationRequest::Continue(args) => self.continue_lease(request_id, grant, args).await,
            OperationRequest::EndTurn => self.end_turn(request_id, grant).await,
            OperationRequest::Stop => self.stop(request_id, grant).await,
            OperationRequest::Close(args) => self.close(request_id, grant, args).await,
        }
    }

    /// Discover the adapters and computers visible to the requester's crew.
    ///
    /// The report names the computer, the public app ids and the broker-owned
    /// leases.  It never names a native session, a window handle or a
    /// process, and it never starts a helper that would own a lease.
    async fn discover(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
    ) -> Result<Receipt, BrokerError> {
        let mut adapters: Vec<(&String, &Arc<dyn ComputerAdapter>)> =
            self.inner.adapters.iter().collect();
        adapters.sort_by(|left, right| left.0.cmp(right.0));

        let mut computers = Vec::with_capacity(adapters.len());
        for (adapter_id, adapter) in adapters {
            let computer_id = adapter.computer_id();
            let apps = adapter
                .discover()
                .await
                .map_err(|error| map_adapter_error(error, OperationKind::Discover))?;
            let lease_ids = {
                let state = self.lock_state();
                state
                    .leases
                    .values()
                    .filter(|lease| lease.computer_id == computer_id)
                    .filter(|lease| {
                        grant.grant.role == SessionRole::Root
                            || lease.session_id == grant.grant.trusted_session_id
                    })
                    .map(|lease| lease.lease_id.clone())
                    .collect::<Vec<_>>()
            };
            computers.push(DiscoveredComputer {
                computer_id,
                adapter_id: adapter_id.clone(),
                apps,
                lease_ids,
            });
        }

        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Discover,
            status: ReceiptStatus::Completed,
            lease_ids: Vec::new(),
            observation: None,
            image: None,
            discover: Some(DiscoverReport { computers }),
            actions_applied: None,
            handoff_generation: None,
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: false,
            next: None,
            error: None,
        })
    }

    /// Read the status of one broker-owned lease without consuming it.
    async fn status(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: StatusArgs,
    ) -> Result<Receipt, BrokerError> {
        let lease = self.owned_lease(grant, &args.lease_id)?;
        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Status,
            status: ReceiptStatus::Completed,
            lease_ids: vec![lease.lease_id.clone()],
            observation: None,
            image: None,
            discover: None,
            actions_applied: None,
            handoff_generation: Some(lease.handoff_generation),
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: false,
            next: None,
            error: None,
        })
    }

    async fn open(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: OpenArgs,
    ) -> Result<Receipt, BrokerError> {
        if args.computer_id.is_empty() || args.app.is_empty() {
            return Err(BrokerError::invalid_arguments(
                "a computer id and app are required to open a lease",
            ));
        }
        let adapter = self
            .inner
            .adapters
            .get(&args.adapter_id)
            .cloned()
            .ok_or_else(|| {
                BrokerError::invalid_arguments(format!(
                    "adapter {:?} is not registered",
                    args.adapter_id
                ))
            })?;
        let lease_id = LeaseId(Uuid::new_v4().to_string());
        {
            let mut state = self.lock_state();
            let occupied = state.reservations.contains_key(&args.computer_id)
                || state
                    .leases
                    .values()
                    .any(|lease| lease.computer_id == args.computer_id);
            if occupied {
                return Err(BrokerError::computer_busy(
                    "the computer already has an active native lease",
                ));
            }
            state.reservations.insert(
                args.computer_id.clone(),
                Reservation {
                    lease_id: lease_id.clone(),
                    session_id: grant.grant.trusted_session_id.clone(),
                    native_session_id: None,
                    canceled: false,
                },
            );
        }

        let opened = adapter
            .open(AdapterOpenRequest {
                computer_id: args.computer_id.clone(),
                app: args.app.clone(),
            })
            .await;
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                // A failed open has to say what happened to the native
                // resource.  If the adapter is certain nothing remains, the
                // reservation is released.  If a helper is still running, the
                // reservation is kept and the handle is recorded so the
                // trusted cleanup-retry path can finish the job.  If the
                // adapter cannot say, the computer stays reserved.
                match error.recovery.clone() {
                    AdapterRecovery::Clean => {
                        let mut state = self.lock_state();
                        state.reservations.remove(&args.computer_id);
                    }
                    AdapterRecovery::NativeSession(native_session_id) => {
                        let cleanup = adapter.cleanup(&native_session_id).await.unwrap_or(
                            AdapterCleanupResult {
                                terminated: false,
                                cleanup_confirmed: false,
                            },
                        );
                        let mut state = self.lock_state();
                        if let Some(reservation) = state.reservations.get_mut(&args.computer_id) {
                            reservation.native_session_id = Some(native_session_id);
                        }
                        if cleanup.terminated && cleanup.cleanup_confirmed {
                            state.reservations.remove(&args.computer_id);
                        }
                    }
                    AdapterRecovery::Unknown => {}
                }
                return Err(map_adapter_error(error, OperationKind::Open));
            }
        };

        let mut canceled = false;
        {
            let mut state = self.lock_state();
            let reservation = state.reservations.get_mut(&args.computer_id);
            if let Some(reservation) = reservation {
                if reservation.lease_id == lease_id {
                    reservation.native_session_id = Some(opened.native_session_id.clone());
                    canceled = reservation.canceled;
                }
            }
            if !canceled {
                state.reservations.remove(&args.computer_id);
                let lease = LeaseRecord {
                    lease_id: lease_id.clone(),
                    grant_id: grant.grant.grant_id.clone(),
                    session_id: grant.grant.trusted_session_id.clone(),
                    adapter_id: args.adapter_id.clone(),
                    native_session_id: opened.native_session_id.clone(),
                    computer_id: args.computer_id.clone(),
                    app: args.app.clone(),
                    handoff_generation: 0,
                    observation_generation: 0,
                    cleanup_state: CleanupState::Active,
                    paused: false,
                    paused_handoff_generation: None,
                    can_continue: false,
                };
                state.leases.insert(lease_id.clone(), lease);
                if let Some(record) = state.grants.get_mut(&grant.grant.trusted_session_id) {
                    record.grant.state = MemberState::Working;
                    record.profile.app = args.app.clone();
                }
            }
        }

        if canceled {
            let cleanup =
                adapter
                    .cleanup(&opened.native_session_id)
                    .await
                    .unwrap_or(AdapterCleanupResult {
                        terminated: false,
                        cleanup_confirmed: false,
                    });
            let mut state = self.lock_state();
            if !cleanup.terminated {
                // Retain the computer as a CleanupPending lease so the
                // unresolved open still owns its computer and can be retried
                // through the trusted cleanup-retry path.
                state.reservations.remove(&args.computer_id);
                state.leases.insert(
                    lease_id.clone(),
                    LeaseRecord {
                        lease_id: lease_id.clone(),
                        grant_id: grant.grant.grant_id.clone(),
                        session_id: grant.grant.trusted_session_id.clone(),
                        adapter_id: args.adapter_id.clone(),
                        native_session_id: opened.native_session_id,
                        computer_id: args.computer_id.clone(),
                        app: args.app.clone(),
                        handoff_generation: 0,
                        observation_generation: 0,
                        cleanup_state: CleanupState::CleanupPending,
                        paused: false,
                        paused_handoff_generation: None,
                        can_continue: false,
                    },
                );
            } else {
                state.reservations.remove(&args.computer_id);
            }
            return Err(BrokerError::cleanup_pending(
                "the crew stopped while the native lease was opening",
            ));
        }

        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Open,
            status: ReceiptStatus::Completed,
            lease_ids: vec![lease_id],
            observation: None,
            image: None,
            discover: None,
            actions_applied: None,
            handoff_generation: None,
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: false,
            next: Some("observe".to_owned()),
            error: None,
        })
    }

    async fn observe(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: ObserveArgs,
    ) -> Result<Receipt, BrokerError> {
        let lease = self.owned_lease(grant, &args.lease_id)?;
        if lease.paused {
            return Err(BrokerError::session_paused(
                "the native lease is paused; continue it before observing",
            ));
        }
        if lease.cleanup_state == CleanupState::CleanupPending {
            return Err(BrokerError::cleanup_pending(
                "the native lease is awaiting confirmed cleanup",
            ));
        }
        let adapter = self.adapter(&lease.adapter_id)?;
        let _focus = self.acquire_focus_for_grant(&lease.computer_id).await?;
        let captured_generation = lease.handoff_generation;
        let captured_observation_generation = lease.observation_generation;
        let captured_revision = grant.grant.revision;

        let observed = adapter
            .observe(AdapterObserveRequest {
                native_session_id: lease.native_session_id.clone(),
            })
            .await;
        let observed = match observed {
            Ok(observed) => observed,
            Err(error) => return Err(map_adapter_error(error, OperationKind::Observe)),
        };
        let AdapterObservation {
            frame: observed_frame,
            image: observed_image,
        } = observed;

        let mut state = self.lock_state();
        let current = state.leases.get(&lease.lease_id).ok_or_else(|| {
            BrokerError::session_unknown("the native lease ended while observing")
        })?;
        let current_grant = state
            .grants
            .get(&lease.session_id)
            .map(|record| record.grant.clone())
            .ok_or_else(|| BrokerError::session_unknown("the native session grant is unknown"))?;
        if current.native_session_id != lease.native_session_id
            || current.handoff_generation != captured_generation
            || current.observation_generation != captured_observation_generation
            || current.paused
            || current_grant.revision != captured_revision
        {
            return Err(BrokerError::observation_required(
                "the observation completed after its lease or grant generation changed",
            ));
        }

        let generation = current.observation_generation.wrapping_add(1);
        let lease_id = lease.lease_id.clone();
        let session_id = lease.session_id.clone();
        if let Some(current_lease) = state.leases.get_mut(&lease_id) {
            current_lease.observation_generation = generation;
        }
        let old_observations = state
            .observations
            .values()
            .filter(|record| record.observation.lease_id == lease_id)
            .map(|record| record.observation.observation_id.clone())
            .collect::<Vec<_>>();
        invalidate_observations(&mut state, &old_observations);

        let expires_at = tokio::time::Instant::now() + self.inner.config.observation_ttl;
        let observation = Observation {
            observation_id: ObservationId(Uuid::new_v4().to_string()),
            lease_id: lease_id.clone(),
            handoff_generation: captured_generation,
            observation_generation: generation,
            grant_revision: captured_revision,
            frame: observed_frame,
            expires_at_unix_ms: unix_millis_after(self.inner.config.observation_ttl),
            consumed: false,
        };
        if let Some(record) = state.grants.get_mut(&session_id) {
            record.frame = Some(observation.frame.clone());
            record.grant.state = MemberState::Working;
        }
        state.observations.insert(
            observation.observation_id.clone(),
            ObservationRecord {
                observation: observation.clone(),
                expires_at,
            },
        );
        state
            .observation_order
            .push_back(observation.observation_id.clone());
        let image = match observed_image {
            Some(image) => Some(insert_image(
                &mut state,
                observation.observation_id.clone(),
                observation.frame.clone(),
                observation.frame.clone(),
                image.png,
            )?),
            None => None,
        };
        evict_observations(&mut state);
        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Observe,
            status: ReceiptStatus::Completed,
            lease_ids: vec![lease.lease_id.clone()],
            observation: Some(observation),
            image,
            discover: None,
            actions_applied: None,
            handoff_generation: Some(captured_generation),
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: false,
            next: None,
            error: None,
        })
    }

    async fn act(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: ActArgs,
    ) -> Result<Receipt, BrokerError> {
        if args.actions.is_empty() {
            return Err(BrokerError::invalid_arguments(
                "an action batch needs at least one action",
            ));
        }
        if args.actions.len() > MAX_ACTIONS {
            return Err(BrokerError::invalid_arguments(format!(
                "an action batch may carry at most {MAX_ACTIONS} actions"
            )));
        }
        let lease = self.owned_lease(grant, &args.lease_id)?;
        if lease.paused {
            return Err(BrokerError::session_paused(
                "the native lease is paused; continue it before acting",
            ));
        }
        if lease.cleanup_state == CleanupState::CleanupPending {
            return Err(BrokerError::cleanup_pending(
                "the native lease is awaiting confirmed cleanup",
            ));
        }
        let adapter = self.adapter(&lease.adapter_id)?;
        let _focus = self.acquire_focus_for_grant(&lease.computer_id).await?;

        let (observation, current_generation, current_revision) = {
            let mut state = self.lock_state();
            let current_lease = state
                .leases
                .get(&args.lease_id)
                .cloned()
                .ok_or_else(|| BrokerError::session_unknown("the native lease is unknown"))?;
            if current_lease.paused {
                return Err(BrokerError::session_paused(
                    "the native lease was paused before the action dispatch",
                ));
            }
            let current_grant = state
                .grants
                .get(&lease.session_id)
                .map(|record| record.grant.clone())
                .ok_or_else(|| {
                    BrokerError::session_unknown("the native session grant is unknown")
                })?;
            let record = state
                .observations
                .get(&args.observation_id)
                .cloned()
                .ok_or_else(|| {
                    BrokerError::observation_required(
                        "a live observation is required before a coordinate action",
                    )
                })?;
            if record.observation.consumed {
                return Err(BrokerError::observation_required(
                    "the observation was already consumed by an action",
                ));
            }
            if tokio::time::Instant::now() >= record.expires_at {
                return Err(BrokerError::observation_expired(
                    "the observation expired before the action dispatch",
                ));
            }
            if record.observation.lease_id != current_lease.lease_id
                || record.observation.handoff_generation != current_lease.handoff_generation
                || record.observation.observation_generation != current_lease.observation_generation
                || record.observation.grant_revision != current_grant.revision
            {
                return Err(BrokerError::observation_required(
                    "the observation belongs to an older lease, frame, or grant generation",
                ));
            }
            for action in &args.actions {
                validate_action_bounds(action, &record.observation.frame)?;
            }
            let observation = record.observation.clone();
            if let Some(record) = state.observations.get_mut(&args.observation_id) {
                record.observation.consumed = true;
            }
            (
                observation,
                current_lease.handoff_generation,
                current_grant.revision,
            )
        };

        let result = adapter
            .act(AdapterActRequest {
                native_session_id: lease.native_session_id.clone(),
                observation_id: observation.observation_id.clone(),
                handoff_generation: observation.handoff_generation,
                observation_generation: observation.observation_generation,
                frame: observation.frame.clone(),
                actions: args.actions.clone(),
            })
            .await;

        let mut fenced = false;
        {
            let state = self.lock_state();
            let grant_disabled = state
                .grants
                .get(&lease.session_id)
                .map(|record| !record.grant.enabled)
                .unwrap_or(true);
            if let Some(current) = state.leases.get(&lease.lease_id) {
                fenced = current.handoff_generation != current_generation
                    || current.cleanup_state == CleanupState::CleanupPending;
            }
            if let Some(current_grant) = state.grants.get(&lease.session_id) {
                fenced |= current_grant.grant.revision != current_revision;
            }
            fenced |= grant_disabled;
        }

        match result {
            Ok(result) if fenced => Ok(uncertain_receipt(
                request_id,
                OperationKind::Act,
                vec![lease.lease_id.clone()],
                "the action completed after takeover or grant revision fencing",
                result.acted,
            )),
            Ok(result) => {
                if result.mapping_changed {
                    let mut state = self.lock_state();
                    if let Some(current) = state.leases.get_mut(&lease.lease_id) {
                        current.observation_generation =
                            current.observation_generation.wrapping_add(1);
                    }
                    let observation_ids = state
                        .observations
                        .values()
                        .filter(|record| record.observation.lease_id == lease.lease_id)
                        .map(|record| record.observation.observation_id.clone())
                        .collect::<Vec<_>>();
                    invalidate_observations(&mut state, &observation_ids);
                }
                Ok(Receipt {
                    request_id: request_id.clone(),
                    operation: OperationKind::Act,
                    status: ReceiptStatus::Completed,
                    lease_ids: vec![lease.lease_id.clone()],
                    observation: None,
                    image: None,
                    discover: None,
                    actions_applied: Some(result.actions_applied),
                    handoff_generation: Some(current_generation),
                    may_have_acted: result.acted,
                    actions_replayed: false,
                    fresh_observation_required: result.mapping_changed,
                    next: result.mapping_changed.then(|| "observe".to_owned()),
                    error: None,
                })
            }
            Err(error) if fenced => Ok(uncertain_receipt(
                request_id,
                OperationKind::Act,
                vec![lease.lease_id.clone()],
                "the action result was withheld after takeover or grant revision fencing",
                error.may_have_acted,
            )),
            Err(error) => match error.code {
                AdapterErrorCode::WindowMoved => {
                    invalidate_lease_observations(&self.inner, &lease.lease_id);
                    Err(BrokerError::window_moved(error.message))
                }
                AdapterErrorCode::WindowClosed => {
                    invalidate_lease_observations(&self.inner, &lease.lease_id);
                    Err(BrokerError::window_closed(error.message))
                }
                AdapterErrorCode::FocusLost => Err(BrokerError::focus_lost(error.message)),
                AdapterErrorCode::PersonInterrupted => {
                    Err(BrokerError::person_interrupted(error.message))
                }
                AdapterErrorCode::DispatchUncertain | AdapterErrorCode::Unavailable => {
                    Ok(uncertain_receipt(
                        request_id,
                        OperationKind::Act,
                        vec![lease.lease_id.clone()],
                        &error.message,
                        error.may_have_acted,
                    ))
                }
                AdapterErrorCode::InvalidArguments => {
                    Err(BrokerError::invalid_arguments(error.message))
                }
                AdapterErrorCode::WindowBusy => Err(BrokerError::window_busy(error.message)),
            },
        }
    }

    async fn zoom(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: ZoomArgs,
    ) -> Result<Receipt, BrokerError> {
        let lease = self.owned_lease(grant, &args.lease_id)?;
        if lease.cleanup_state == CleanupState::CleanupPending {
            return Err(BrokerError::cleanup_pending(
                "the native lease is awaiting confirmed cleanup",
            ));
        }
        let adapter = self.adapter(&lease.adapter_id)?;

        // Zoom is observation-bound: it must be anchored to a live, unconsumed,
        // non-expired observation that matches the current lease and grant
        // generation.  It never consumes that observation.
        let (captured_generation, captured_observation_generation, captured_revision, source_frame) = {
            let state = self.lock_state();
            let record = state
                .observations
                .get(&args.observation_id)
                .cloned()
                .ok_or_else(|| {
                    BrokerError::observation_required(
                        "a live observation is required for a read-only zoom",
                    )
                })?;
            if record.observation.consumed {
                return Err(BrokerError::observation_required(
                    "the observation was already consumed by an action",
                ));
            }
            if tokio::time::Instant::now() >= record.expires_at {
                return Err(BrokerError::observation_expired(
                    "the observation expired before the zoom",
                ));
            }
            if record.observation.lease_id != lease.lease_id
                || record.observation.handoff_generation != lease.handoff_generation
                || record.observation.observation_generation != lease.observation_generation
                || record.observation.grant_revision != grant.grant.revision
            {
                return Err(BrokerError::observation_required(
                    "the observation belongs to an older lease, frame, or grant generation",
                ));
            }
            if !grant.grant.enabled {
                return Err(BrokerError::session_required(
                    "the computer grant has been disabled",
                ));
            }
            if !args.rect.fits(
                record.observation.frame.width,
                record.observation.frame.height,
            ) {
                return Err(BrokerError::out_of_bounds(format!(
                    "the zoom rectangle is outside the observed {}x{} frame",
                    record.observation.frame.width, record.observation.frame.height
                )));
            }
            (
                lease.handoff_generation,
                lease.observation_generation,
                grant.grant.revision,
                record.observation.frame.clone(),
            )
        };

        let result = adapter
            .zoom(AdapterZoomRequest {
                native_session_id: lease.native_session_id.clone(),
                observation_id: args.observation_id.clone(),
                handoff_generation: captured_generation,
                observation_generation: captured_observation_generation,
                source_frame: source_frame.clone(),
                rect: args.rect,
            })
            .await;
        let result = match result {
            Ok(result) => result,
            Err(error) => return Err(map_adapter_error(error, OperationKind::Zoom)),
        };

        // Late-result fencing: withhold the crop if the lease, the
        // observation, the grant, or the cleanup state changed while the
        // read-only zoom was in flight.
        {
            let state = self.lock_state();
            let current = state.leases.get(&lease.lease_id).ok_or_else(|| {
                BrokerError::session_unknown("the native lease ended while zooming")
            })?;
            let current_grant = state
                .grants
                .get(&lease.session_id)
                .map(|record| record.grant.clone())
                .ok_or_else(|| {
                    BrokerError::session_unknown("the native session grant is unknown")
                })?;
            if current.handoff_generation != captured_generation
                || current.observation_generation != captured_observation_generation
                || current.cleanup_state == CleanupState::CleanupPending
                || current_grant.revision != captured_revision
                || !current_grant.enabled
            {
                return Err(BrokerError::observation_required(
                    "the zoom completed after takeover, grant revision, or cleanup fencing",
                ));
            }
            let source = state
                .observations
                .get(&args.observation_id)
                .ok_or_else(|| {
                    BrokerError::observation_required(
                        "the zoom source observation was invalidated while the zoom was in flight",
                    )
                })?;
            if source.observation.consumed
                || source.observation.handoff_generation != captured_generation
                || source.observation.observation_generation != captured_observation_generation
                || source.observation.grant_revision != captured_revision
                || source.observation.frame != source_frame
                || tokio::time::Instant::now() >= source.expires_at
            {
                return Err(BrokerError::observation_required(
                    "the zoom source observation was invalidated while the zoom was in flight",
                ));
            }
        }

        // Read-only and non-consuming: the input observation is left
        // unconsumed, no observations are invalidated, the grant frame is not
        // updated, and no focus slot is taken.  The cropped pixels are kept
        // in the bounded image store and the receipt carries metadata only.
        let mut state = self.lock_state();
        let image = insert_image(
            &mut state,
            args.observation_id.clone(),
            source_frame.clone(),
            result.frame,
            result.image.png,
        )?;
        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Zoom,
            status: ReceiptStatus::Completed,
            lease_ids: vec![lease.lease_id.clone()],
            observation: None,
            image: Some(image),
            discover: None,
            actions_applied: None,
            handoff_generation: Some(captured_generation),
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: false,
            next: None,
            error: None,
        })
    }

    async fn takeover(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
    ) -> Result<Receipt, BrokerError> {
        if grant.grant.role != SessionRole::Root {
            return Err(BrokerError::invalid_arguments(
                "takeover is a root crew action",
            ));
        }
        let root_session_id = grant.grant.canonical_root_session_id.clone();
        let crew_lock = self.crew_lock(&root_session_id);
        let _crew_guard = crew_lock.lock().await;
        let (generation, lease_ids, already_active) = {
            let mut state = self.lock_state();
            let handoff = state
                .crew_handoff
                .entry(root_session_id.clone())
                .or_default();
            if handoff.active && !handoff.transitioning {
                (
                    handoff.generation,
                    state
                        .leases
                        .values()
                        .filter(|lease| {
                            state
                                .grants
                                .get(&lease.session_id)
                                .map(|record| {
                                    record.grant.canonical_root_session_id == root_session_id
                                })
                                .unwrap_or(false)
                        })
                        .map(|lease| lease.lease_id.clone())
                        .collect::<Vec<_>>(),
                    true,
                )
            } else {
                handoff.generation = handoff.generation.wrapping_add(1);
                handoff.active = true;
                handoff.transitioning = true;
                let generation = handoff.generation;
                let lease_ids = state
                    .leases
                    .values()
                    .filter(|lease| {
                        state
                            .grants
                            .get(&lease.session_id)
                            .map(|record| record.grant.canonical_root_session_id == root_session_id)
                            .unwrap_or(false)
                    })
                    .map(|lease| lease.lease_id.clone())
                    .collect::<Vec<_>>();
                for lease_id in &lease_ids {
                    let session_id = state
                        .leases
                        .get(lease_id)
                        .map(|lease| lease.session_id.clone());
                    invalidate_lease_observations_in_state(&mut state, lease_id);
                    if let Some(lease) = state.leases.get_mut(lease_id) {
                        lease.handoff_generation = generation;
                        lease.paused = true;
                        lease.paused_handoff_generation = None;
                    }
                    if let Some(session_id) = session_id {
                        if let Some(record) = state.grants.get_mut(&session_id) {
                            record.grant.state = MemberState::Paused;
                        }
                    }
                }
                (generation, lease_ids, false)
            }
        };

        if already_active {
            return Ok(Receipt {
                request_id: request_id.clone(),
                operation: OperationKind::Takeover,
                status: ReceiptStatus::Completed,
                lease_ids,
                observation: None,
                image: None,
                discover: None,
                actions_applied: None,
                handoff_generation: Some(generation),
                may_have_acted: false,
                actions_replayed: false,
                fresh_observation_required: false,
                next: None,
                error: None,
            });
        }

        let mut uncertain = false;
        let mut partial = false;
        for lease_id in &lease_ids {
            let lease = match self.lock_state().leases.get(lease_id).cloned() {
                Some(lease) => lease,
                None => continue,
            };
            let adapter = self.adapter(&lease.adapter_id)?;
            if let Err(error) = adapter.abort_input(&lease.native_session_id).await {
                uncertain |= error.may_have_acted;
                partial = true;
            }
            if let Err(error) = adapter.pause(&lease.native_session_id).await {
                uncertain |= error.may_have_acted;
                partial = true;
                continue;
            }
            let status = adapter.status(&lease.native_session_id).await;
            let mut state = self.lock_state();
            if let Some(current) = state.leases.get_mut(lease_id) {
                current.paused = true;
                current.paused_handoff_generation = Some(generation);
                match status {
                    Ok(status) => {
                        current.can_continue = status.can_continue;
                    }
                    Err(_) => {
                        partial = true;
                        uncertain = true;
                    }
                }
            }
        }
        {
            let mut state = self.lock_state();
            if let Some(handoff) = state.crew_handoff.get_mut(&root_session_id) {
                handoff.transitioning = false;
            }
        }

        let status = if uncertain {
            ReceiptStatus::Uncertain
        } else if partial {
            ReceiptStatus::Partial
        } else {
            ReceiptStatus::Completed
        };
        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Takeover,
            status,
            lease_ids,
            observation: None,
            image: None,
            discover: None,
            actions_applied: None,
            handoff_generation: Some(generation),
            may_have_acted: uncertain,
            actions_replayed: false,
            fresh_observation_required: true,
            next: Some("observe".to_owned()),
            error: uncertain.then(|| {
                BrokerError::dispatch_uncertain(
                    "takeover could not confirm every native abort and pause",
                )
            }),
        })
    }

    async fn continue_lease(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: ContinueArgs,
    ) -> Result<Receipt, BrokerError> {
        let root_session_id = grant.grant.canonical_root_session_id.clone();
        let crew_lock = self.crew_lock(&root_session_id);
        let _crew_guard = crew_lock.lock().await;
        let lease = self.owned_lease(grant, &args.lease_id)?;
        if lease.cleanup_state == CleanupState::CleanupPending {
            return Err(BrokerError::cleanup_pending(
                "the native lease is awaiting confirmed cleanup",
            ));
        }
        if !lease.paused
            || lease.paused_handoff_generation != Some(args.handoff_generation)
            || lease.handoff_generation != args.handoff_generation
        {
            return Err(BrokerError::session_paused(
                "the lease is not paused at the matching handoff generation",
            ));
        }
        let adapter = self.adapter(&lease.adapter_id)?;
        let status = adapter.status(&lease.native_session_id).await;
        let status = match status {
            Ok(status) => status,
            Err(error) => return Err(map_adapter_error(error, OperationKind::Continue)),
        };
        if !status.can_continue {
            return Err(BrokerError::person_interrupted(
                "the native lease cannot continue in its current state",
            ));
        }
        if !status.paused {
            return Err(BrokerError::focus_lost(
                "the native helper no longer reports the lease as paused",
            ));
        }

        let resumed = adapter.resume(&lease.native_session_id).await;
        if let Err(error) = resumed {
            return Ok(uncertain_receipt(
                request_id,
                OperationKind::Continue,
                vec![lease.lease_id.clone()],
                &error.message,
                error.may_have_acted,
            ));
        }
        {
            let mut state = self.lock_state();
            let current = state.leases.get(&lease.lease_id).cloned().ok_or_else(|| {
                BrokerError::session_unknown("the native lease ended while resuming")
            })?;
            if !current.paused
                || current.paused_handoff_generation != Some(args.handoff_generation)
                || current.handoff_generation != args.handoff_generation
            {
                return Ok(uncertain_receipt(
                    request_id,
                    OperationKind::Continue,
                    vec![lease.lease_id.clone()],
                    "the resume result was withheld after handoff fencing",
                    true,
                ));
            }
            invalidate_lease_observations_in_state(&mut state, &lease.lease_id);
            if let Some(current) = state.leases.get_mut(&lease.lease_id) {
                current.handoff_generation = current.handoff_generation.wrapping_add(1);
                current.paused = false;
                current.paused_handoff_generation = None;
                current.can_continue = false;
            }
            if let Some(record) = state.grants.get_mut(&grant.grant.trusted_session_id) {
                record.grant.state = MemberState::Working;
            }
            refresh_crew_handoff(&mut state, &root_session_id);
        }
        Ok(Receipt {
            request_id: request_id.clone(),
            operation: OperationKind::Continue,
            status: ReceiptStatus::Completed,
            lease_ids: vec![lease.lease_id.clone()],
            observation: None,
            image: None,
            discover: None,
            actions_applied: None,
            handoff_generation: Some(args.handoff_generation.wrapping_add(1)),
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: true,
            next: Some("observe".to_owned()),
            error: None,
        })
    }

    async fn end_turn(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
    ) -> Result<Receipt, BrokerError> {
        let root_session_id = grant.grant.canonical_root_session_id.clone();
        let crew_lock = self.crew_lock(&root_session_id);
        let _crew_guard = crew_lock.lock().await;
        let leases = self.leases_for_grant(grant);
        let mut retained = Vec::new();
        for lease in leases {
            if !self.cleanup_lease(&lease, true).await {
                retained.push(lease.lease_id.clone());
            }
        }
        {
            let mut state = self.lock_state();
            if let Some(record) = state.grants.get_mut(&grant.grant.trusted_session_id) {
                record.grant.state = MemberState::Done;
            }
            refresh_crew_handoff(&mut state, &root_session_id);
        }
        Ok(receipt_after_cleanup(
            request_id,
            OperationKind::EndTurn,
            retained,
            "one or more native leases still await confirmed cleanup",
        ))
    }

    async fn stop(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
    ) -> Result<Receipt, BrokerError> {
        if grant.grant.role != SessionRole::Root {
            return Err(BrokerError::invalid_arguments("stop is a root crew action"));
        }
        let root_session_id = grant.grant.canonical_root_session_id.clone();
        let crew_lock = self.crew_lock(&root_session_id);
        let _crew_guard = crew_lock.lock().await;
        let leases = {
            let mut state = self.lock_state();
            let session_ids = state
                .grants
                .values()
                .filter(|record| record.grant.canonical_root_session_id == root_session_id)
                .map(|record| record.grant.trusted_session_id.clone())
                .collect::<Vec<_>>();
            for session_id in &session_ids {
                if let Some(record) = state.grants.get_mut(session_id) {
                    record.grant.enabled = false;
                    record.grant.state = MemberState::Done;
                }
            }
            for reservation in state.reservations.values_mut() {
                if session_ids.contains(&reservation.session_id) {
                    reservation.canceled = true;
                }
            }
            let leases = state
                .leases
                .values()
                .filter(|lease| session_ids.contains(&lease.session_id))
                .cloned()
                .collect::<Vec<_>>();
            for lease in &leases {
                invalidate_lease_observations_in_state(&mut state, &lease.lease_id);
                if let Some(record) = state.leases.get_mut(&lease.lease_id) {
                    record.cleanup_state = CleanupState::CleanupPending;
                }
            }
            state.crew_handoff.remove(&root_session_id);
            leases
        };

        let mut retained = Vec::new();
        for lease in leases {
            if !self.cleanup_lease(&lease, false).await {
                retained.push(lease.lease_id.clone());
            }
        }
        let pending_reservations = self
            .lock_state()
            .reservations
            .values()
            .filter(|reservation| reservation.canceled)
            .count();
        if pending_reservations > 0 {
            retained.extend(
                self.lock_state()
                    .reservations
                    .values()
                    .filter(|reservation| reservation.canceled)
                    .map(|reservation| reservation.lease_id.clone()),
            );
        }
        Ok(receipt_after_cleanup(
            request_id,
            OperationKind::Stop,
            retained,
            "one or more native leases still await confirmed cleanup",
        ))
    }

    async fn close(
        &self,
        request_id: &RequestId,
        grant: &GrantRecord,
        args: CloseArgs,
    ) -> Result<Receipt, BrokerError> {
        let root_session_id = grant.grant.canonical_root_session_id.clone();
        let crew_lock = self.crew_lock(&root_session_id);
        let _crew_guard = crew_lock.lock().await;
        let lease = self.owned_lease(grant, &args.lease_id)?;
        let released = self.cleanup_lease(&lease, true).await;
        let retained = if released {
            Vec::new()
        } else {
            vec![lease.lease_id.clone()]
        };
        {
            let mut state = self.lock_state();
            if released {
                let has_other_lease = state.leases.values().any(|current| {
                    current.session_id == grant.grant.trusted_session_id
                        && current.lease_id != lease.lease_id
                });
                if !has_other_lease {
                    if let Some(record) = state.grants.get_mut(&grant.grant.trusted_session_id) {
                        record.grant.state = MemberState::Waiting;
                    }
                }
            }
            refresh_crew_handoff(&mut state, &root_session_id);
        }
        Ok(receipt_after_cleanup(
            request_id,
            OperationKind::Close,
            retained,
            "the native lease still awaits confirmed cleanup",
        ))
    }

    async fn cleanup_lease(&self, lease: &LeaseRecord, close_first: bool) -> bool {
        let adapter = match self.adapter(&lease.adapter_id) {
            Ok(adapter) => adapter,
            Err(_) => return false,
        };

        // Fence the lease before any native await.  While cleanup is in
        // flight no new observe, act, zoom, or image claim may start, so a
        // close or an end-turn cannot race a second operation into a native
        // session that is already being torn down.
        {
            let mut state = self.lock_state();
            if let Some(current) = state.leases.get_mut(&lease.lease_id) {
                current.cleanup_state = CleanupState::CleanupPending;
            }
            invalidate_lease_observations_in_state(&mut state, &lease.lease_id);
        }

        let _ = adapter.abort_input(&lease.native_session_id).await;
        if close_first {
            let _ = adapter.close(&lease.native_session_id).await;
        }
        let cleanup = adapter.cleanup(&lease.native_session_id).await;
        // The lease is released only when the helper process is gone *and* it
        // confirmed that its native cleanup finished.  A helper that exited
        // without confirming keeps the lease reserved.
        let released =
            matches!(cleanup, Ok(result) if result.terminated && result.cleanup_confirmed);
        let mut state = self.lock_state();
        if released {
            state.leases.remove(&lease.lease_id);
            let observation_ids = state
                .observations
                .values()
                .filter(|record| record.observation.lease_id == lease.lease_id)
                .map(|record| record.observation.observation_id.clone())
                .collect::<Vec<_>>();
            invalidate_observations(&mut state, &observation_ids);
        } else if let Some(current) = state.leases.get_mut(&lease.lease_id) {
            current.cleanup_state = CleanupState::CleanupPending;
        }
        released
    }

    /// Trusted cleanup retry.  Unlike [`Self::close`] and [`Self::stop`], this
    /// remains usable after a grant has been disabled (for example after
    /// `Stop`), so an uncertain native cleanup can be retried until it
    /// terminates.  It binds to the requester's canonical chat but does not
    /// require an enabled grant.
    pub async fn retry_lease_cleanup(
        &self,
        requester: &TrustedRequester,
        lease_id: &LeaseId,
    ) -> Result<Receipt, BrokerError> {
        if requester.session_id.is_empty() || requester.chat_id.is_empty() {
            return Err(BrokerError::missing_session(
                "the trusted session id and chat id are required",
            ));
        }
        let grant = {
            let state = self.lock_state();
            let record = state
                .grants
                .get(&requester.session_id)
                .cloned()
                .ok_or_else(|| {
                    BrokerError::session_unknown("the trusted session has no computer grant")
                })?;
            if record.grant.role != requester.role
                || record.grant.canonical_root_session_id != requester.canonical_root_session_id
                || record.grant.trusted_session_id != requester.session_id
                || record.chat_id != requester.chat_id
            {
                return Err(BrokerError::session_unknown(
                    "the trusted session scope does not match its canonical grant",
                ));
            }
            record
        };
        let crew_lock = self.crew_lock(&grant.grant.canonical_root_session_id);
        let _crew_guard = crew_lock.lock().await;
        let lease = {
            let state = self.lock_state();
            state
                .leases
                .get(lease_id)
                .cloned()
                .ok_or_else(|| BrokerError::session_unknown("the native lease is unknown"))?
        };
        if lease.session_id != grant.grant.trusted_session_id {
            return Err(BrokerError::session_unknown(
                "the native lease belongs to another session",
            ));
        }

        let terminated = self.cleanup_lease(&lease, true).await;
        {
            let mut state = self.lock_state();
            refresh_crew_handoff(&mut state, &grant.grant.canonical_root_session_id);
        }
        let request_id = RequestId(Uuid::new_v4().to_string());
        if terminated {
            Ok(Receipt {
                request_id,
                operation: OperationKind::Close,
                status: ReceiptStatus::Completed,
                lease_ids: Vec::new(),
                observation: None,
                image: None,
                discover: None,
                actions_applied: None,
                handoff_generation: None,
                may_have_acted: false,
                actions_replayed: false,
                fresh_observation_required: false,
                next: None,
                error: None,
            })
        } else {
            Ok(Receipt {
                request_id,
                operation: OperationKind::Close,
                status: ReceiptStatus::Uncertain,
                lease_ids: vec![lease.lease_id.clone()],
                observation: None,
                image: None,
                discover: None,
                actions_applied: None,
                handoff_generation: None,
                may_have_acted: true,
                actions_replayed: false,
                fresh_observation_required: false,
                next: Some("retry_cleanup".to_owned()),
                error: Some(BrokerError::cleanup_pending(
                    "the native lease still awaits confirmed cleanup",
                )),
            })
        }
    }

    fn resolve_requester(&self, requester: &TrustedRequester) -> Result<GrantRecord, BrokerError> {
        if requester.session_id.is_empty() {
            return Err(BrokerError::missing_session(
                "the trusted session id is required",
            ));
        }
        let state = self.lock_state();
        let record = state
            .grants
            .get(&requester.session_id)
            .cloned()
            .ok_or_else(|| {
                BrokerError::session_unknown("the trusted session has no computer grant")
            })?;
        if record.grant.role != requester.role
            || record.grant.canonical_root_session_id != requester.canonical_root_session_id
            || record.grant.trusted_session_id != requester.session_id
            || record.chat_id != requester.chat_id
        {
            return Err(BrokerError::session_unknown(
                "the trusted session scope does not match its canonical grant",
            ));
        }
        if !record.grant.enabled {
            return Err(BrokerError::session_required(
                "the computer grant has been disabled",
            ));
        }
        Ok(record)
    }

    fn owned_lease(
        &self,
        grant: &GrantRecord,
        lease_id: &LeaseId,
    ) -> Result<LeaseRecord, BrokerError> {
        let state = self.lock_state();
        let lease = state
            .leases
            .get(lease_id)
            .cloned()
            .ok_or_else(|| BrokerError::session_unknown("the native lease is unknown"))?;
        if lease.session_id != grant.grant.trusted_session_id {
            return Err(BrokerError::session_unknown(
                "the native lease belongs to another session",
            ));
        }
        Ok(lease)
    }

    fn leases_for_grant(&self, grant: &GrantRecord) -> Vec<LeaseRecord> {
        self.lock_state()
            .leases
            .values()
            .filter(|lease| lease.session_id == grant.grant.trusted_session_id)
            .cloned()
            .collect()
    }

    fn authorize_computer(
        &self,
        grant: &GrantRecord,
        computer_id: &str,
    ) -> Result<(), BrokerError> {
        let state = self.lock_state();
        let permitted = state.leases.values().any(|lease| {
            lease.computer_id == computer_id
                && (grant.grant.role == SessionRole::Root
                    || lease.session_id == grant.grant.trusted_session_id)
        });
        if permitted {
            Ok(())
        } else {
            Err(BrokerError::session_unknown(
                "the computer has no lease visible to the trusted session",
            ))
        }
    }

    async fn acquire_focus_for_grant(&self, computer_id: &str) -> Result<FocusPermit, BrokerError> {
        let (sender, receiver) = oneshot::channel();
        let token = {
            let mut state = self.lock_state();
            state.next_focus_token = state.next_focus_token.wrapping_add(1);
            let token = state.next_focus_token;
            let focus = state.focus.entry(computer_id.to_owned()).or_default();
            if focus.holder.is_none() {
                focus.holder = Some(token);
                let _ = sender.send(());
            } else {
                focus.waiters.push_back(FocusWaiter { token, sender });
            }
            token
        };

        let mut guard = FocusWaitGuard {
            inner: Arc::clone(&self.inner),
            computer_id: computer_id.to_owned(),
            token,
            armed: true,
        };
        match receiver.await {
            Ok(()) => {
                guard.armed = false;
                Ok(FocusPermit {
                    inner: Arc::clone(&self.inner),
                    computer_id: computer_id.to_owned(),
                    token,
                })
            }
            Err(_) => {
                guard.armed = false;
                Err(BrokerError::person_interrupted(
                    "the focus request was interrupted before it was granted",
                ))
            }
        }
    }

    fn adapter(&self, adapter_id: &str) -> Result<Arc<dyn ComputerAdapter>, BrokerError> {
        self.inner.adapters.get(adapter_id).cloned().ok_or_else(|| {
            BrokerError::invalid_arguments(format!("adapter {adapter_id:?} is not registered"))
        })
    }

    fn crew_lock(&self, root_session_id: &str) -> Arc<AsyncMutex<()>> {
        let mut state = self.lock_state();
        state
            .crew_locks
            .entry(root_session_id.to_owned())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    fn remember_outcome(
        &self,
        requester: &TrustedRequester,
        request_id: &RequestId,
        operation: OperationRequest,
        outcome: Result<Receipt, BrokerError>,
    ) {
        let mut state = self.lock_state();
        state.completed_requests.insert(
            request_id.clone(),
            CompletedRequest {
                session_id: requester.session_id.clone(),
                chat_id: requester.chat_id.clone(),
                operation,
                outcome,
            },
        );
        state.completed_order.push_back(request_id.clone());
        while state.completed_requests.len() > MAX_COMPLETED_REQUESTS {
            if let Some(oldest) = state.completed_order.pop_front() {
                state.completed_requests.remove(&oldest);
            } else {
                break;
            }
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, BrokerState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

struct FocusWaitGuard {
    inner: Arc<BrokerInner>,
    computer_id: String,
    token: u64,
    armed: bool,
}

impl Drop for FocusWaitGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut wake = false;
        if let Some(focus) = state.focus.get_mut(&self.computer_id) {
            focus.waiters.retain(|waiter| waiter.token != self.token);
            if focus.holder == Some(self.token) {
                focus.holder = None;
                wake = true;
            }
        }
        if wake {
            wake_next_focus(&mut state, &self.computer_id);
        }
    }
}

fn release_focus(inner: &BrokerInner, computer_id: &str, token: u64) {
    let mut state = inner
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut wake = false;
    if let Some(focus) = state.focus.get_mut(computer_id) {
        if focus.holder == Some(token) {
            focus.holder = None;
            wake = true;
        }
    }
    if wake {
        wake_next_focus(&mut state, computer_id);
    }
}

fn wake_next_focus(state: &mut BrokerState, computer_id: &str) {
    loop {
        let Some(focus) = state.focus.get_mut(computer_id) else {
            return;
        };
        let Some(waiter) = focus.waiters.pop_front() else {
            return;
        };
        focus.holder = Some(waiter.token);
        if waiter.sender.send(()).is_ok() {
            return;
        }
        focus.holder = None;
    }
}

fn evict_observations(state: &mut BrokerState) {
    let now = tokio::time::Instant::now();
    let expired: Vec<ObservationId> = state
        .observations
        .iter()
        .filter(|(_, record)| now >= record.expires_at)
        .map(|(id, _)| id.clone())
        .collect();
    for id in expired {
        state.observations.remove(&id);
        state.observation_order.retain(|entry| entry != &id);
        remove_images_for_observation(state, &id);
    }
    while state.observations.len() > MAX_OBSERVATIONS {
        let Some(oldest) = state.observation_order.pop_front() else {
            break;
        };
        state.observations.remove(&oldest);
        remove_images_for_observation(state, &oldest);
    }
}

fn invalidate_observations(state: &mut BrokerState, observation_ids: &[ObservationId]) {
    for observation_id in observation_ids {
        if let Some(record) = state.observations.get_mut(observation_id) {
            record.observation.consumed = true;
        }
        // The image behind an invalidated observation is withheld, so a
        // takeover or a consumed observation cannot still deliver pixels.
        remove_images_for_observation(state, observation_id);
    }
}

/// Read the dimensions recorded in a PNG's `IHDR` chunk.
///
/// Only the header is inspected.  The broker does not decode the picture to
/// check its size; it checks the declared geometry against the frame the
/// adapter reported, which is enough to catch a mismatched capture.
fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 24 || !png.starts_with(SIGNATURE) {
        return None;
    }
    if &png[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// Store one image in the bounded store and return its metadata.
///
/// The bytes are held behind an `Arc` so a claim does not copy a screenshot,
/// and the receipt keeps only the metadata.
fn insert_image(
    state: &mut BrokerState,
    source_observation_id: ObservationId,
    source_frame: FrameIdentity,
    frame: FrameIdentity,
    png: Vec<u8>,
) -> Result<ImageSnapshot, BrokerError> {
    if png.is_empty() {
        return Err(BrokerError::invalid_arguments(
            "the captured image carries no bytes",
        ));
    }
    if png.len() > MAX_IMAGE_BYTES {
        return Err(BrokerError::invalid_arguments(format!(
            "the captured image is {} bytes, above the {} byte limit",
            png.len(),
            MAX_IMAGE_BYTES
        )));
    }
    let (width, height) = png_dimensions(&png).ok_or_else(|| {
        BrokerError::invalid_arguments("the captured image is not a PNG with an IHDR header")
    })?;
    if width != frame.width || height != frame.height {
        return Err(BrokerError::invalid_arguments(format!(
            "the captured image is {}x{} but its frame claims {}x{}",
            width, height, frame.width, frame.height
        )));
    }

    let byte_len = png.len();
    let image_id = ImageId(Uuid::new_v4().to_string());
    let mime_type = "image/png".to_owned();
    state.images.insert(
        image_id.clone(),
        ImageRecord {
            source_observation_id: source_observation_id.clone(),
            source_frame,
            mime_type: mime_type.clone(),
            png: Arc::new(png),
        },
    );
    state.image_order.push_back(image_id.clone());
    state.image_bytes = state.image_bytes.saturating_add(byte_len);
    evict_images(state);

    Ok(ImageSnapshot {
        image_id,
        source_observation_id,
        frame,
        mime_type,
        byte_len,
    })
}

/// Remove one image and release its bytes.
fn remove_image(state: &mut BrokerState, image_id: &ImageId) -> bool {
    let Some(record) = state.images.remove(image_id) else {
        return false;
    };
    state.image_bytes = state.image_bytes.saturating_sub(record.png.len());
    state.image_order.retain(|entry| entry != image_id);
    true
}

/// Remove every image that belongs to one observation.
fn remove_images_for_observation(state: &mut BrokerState, observation_id: &ObservationId) {
    let image_ids: Vec<ImageId> = state
        .images
        .iter()
        .filter(|(_, record)| &record.source_observation_id == observation_id)
        .map(|(id, _)| id.clone())
        .collect();
    for image_id in image_ids {
        remove_image(state, &image_id);
    }
}

/// Keep the image store inside its byte budget.
///
/// Images whose source observation is gone are dropped first, then the oldest
/// remaining image is evicted until the store fits.
fn evict_images(state: &mut BrokerState) {
    let orphaned: Vec<ImageId> = state
        .images
        .iter()
        .filter(|(_, record)| {
            !state
                .observations
                .contains_key(&record.source_observation_id)
        })
        .map(|(id, _)| id.clone())
        .collect();
    for image_id in orphaned {
        remove_image(state, &image_id);
    }
    while state.image_bytes > MAX_TOTAL_IMAGE_BYTES {
        let Some(oldest) = state.image_order.pop_front() else {
            break;
        };
        remove_image(state, &oldest);
    }
}

fn refresh_crew_handoff(state: &mut BrokerState, root_session_id: &str) {
    let Some(handoff) = state.crew_handoff.get(root_session_id) else {
        return;
    };
    let generation = handoff.generation;
    let has_paused_lease = state.leases.values().any(|lease| {
        lease.handoff_generation == generation
            && lease.paused
            && state
                .grants
                .get(&lease.session_id)
                .map(|record| record.grant.canonical_root_session_id == root_session_id)
                .unwrap_or(false)
    });
    if let Some(handoff) = state.crew_handoff.get_mut(root_session_id) {
        handoff.active = has_paused_lease;
        handoff.transitioning = false;
    }
}

fn invalidate_lease_observations_in_state(state: &mut BrokerState, lease_id: &LeaseId) {
    let observation_ids = state
        .observations
        .values()
        .filter(|record| record.observation.lease_id == *lease_id)
        .map(|record| record.observation.observation_id.clone())
        .collect::<Vec<_>>();
    invalidate_observations(state, &observation_ids);
}

fn invalidate_lease_observations(inner: &BrokerInner, lease_id: &LeaseId) {
    let mut state = inner
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    invalidate_lease_observations_in_state(&mut state, lease_id);
    if let Some(lease) = state.leases.get_mut(lease_id) {
        lease.observation_generation = lease.observation_generation.wrapping_add(1);
    }
}

fn validate_profile(profile: &MemberProfile) -> Result<(), BrokerError> {
    if profile.display_name.trim().is_empty() || profile.app.trim().is_empty() {
        return Err(BrokerError::invalid_arguments(
            "a crew member needs a display name and app",
        ));
    }
    Ok(())
}

fn validate_action_bounds(
    action: &ComputerAction,
    frame: &FrameIdentity,
) -> Result<(), BrokerError> {
    let check = |point: Point| {
        if point.x < 0
            || point.y < 0
            || point.x >= frame.width as i32
            || point.y >= frame.height as i32
        {
            Err(BrokerError::out_of_bounds(format!(
                "point ({}, {}) is outside the observed {}x{} frame",
                point.x, point.y, frame.width, frame.height
            )))
        } else {
            Ok(())
        }
    };
    match action {
        ComputerAction::Click { point }
        | ComputerAction::DoubleClick { point }
        | ComputerAction::TripleClick { point }
        | ComputerAction::RightClick { point }
        | ComputerAction::Move { point }
        | ComputerAction::Scroll { point, .. } => check(*point),
        ComputerAction::Drag { points } => {
            if points.len() < 2 {
                return Err(BrokerError::invalid_arguments(
                    "a drag needs at least two points",
                ));
            }
            if points.len() > MAX_ACTIONS * 32 {
                return Err(BrokerError::invalid_arguments(
                    "a drag path has too many points",
                ));
            }
            for point in points {
                check(*point)?;
            }
            Ok(())
        }
        ComputerAction::Type { text } => {
            if text.is_empty() || text.len() > 8_000 {
                return Err(BrokerError::invalid_arguments(
                    "typed text must be between 1 and 8000 characters",
                ));
            }
            Ok(())
        }
        ComputerAction::Key { key } => {
            if key.is_empty() || key.len() > 16 {
                return Err(BrokerError::invalid_arguments(
                    "a key name must be between 1 and 16 characters",
                ));
            }
            Ok(())
        }
        ComputerAction::Wait { duration_ms } => {
            if !(50..=3_000).contains(duration_ms) {
                return Err(BrokerError::invalid_arguments(
                    "a wait must be between 50 and 3000 milliseconds",
                ));
            }
            Ok(())
        }
    }
}

fn map_adapter_error(error: AdapterError, operation: OperationKind) -> BrokerError {
    match error.code {
        AdapterErrorCode::InvalidArguments => BrokerError::invalid_arguments(error.message),
        AdapterErrorCode::WindowBusy => BrokerError::window_busy(error.message),
        AdapterErrorCode::WindowMoved => BrokerError::window_moved(error.message),
        AdapterErrorCode::WindowClosed => BrokerError::window_closed(error.message),
        AdapterErrorCode::FocusLost => BrokerError::focus_lost(error.message),
        AdapterErrorCode::PersonInterrupted => BrokerError::person_interrupted(error.message),
        AdapterErrorCode::DispatchUncertain | AdapterErrorCode::Unavailable => {
            if operation == OperationKind::Open {
                BrokerError::session_open(error.message)
            } else {
                BrokerError::dispatch_uncertain(error.message)
            }
        }
    }
}

fn uncertain_receipt(
    request_id: &RequestId,
    operation: OperationKind,
    lease_ids: Vec<LeaseId>,
    message: &str,
    may_have_acted: bool,
) -> Receipt {
    Receipt {
        request_id: request_id.clone(),
        operation,
        status: ReceiptStatus::Uncertain,
        lease_ids,
        observation: None,
        image: None,
        discover: None,
        actions_applied: None,
        handoff_generation: None,
        may_have_acted,
        actions_replayed: false,
        fresh_observation_required: true,
        next: Some("observe".to_owned()),
        error: Some(BrokerError::dispatch_uncertain(message)),
    }
}

fn receipt_after_cleanup(
    request_id: &RequestId,
    operation: OperationKind,
    retained: Vec<LeaseId>,
    message: &str,
) -> Receipt {
    if retained.is_empty() {
        Receipt {
            request_id: request_id.clone(),
            operation,
            status: ReceiptStatus::Completed,
            lease_ids: Vec::new(),
            observation: None,
            image: None,
            discover: None,
            actions_applied: None,
            handoff_generation: None,
            may_have_acted: false,
            actions_replayed: false,
            fresh_observation_required: false,
            next: None,
            error: None,
        }
    } else {
        Receipt {
            request_id: request_id.clone(),
            operation,
            status: ReceiptStatus::Uncertain,
            lease_ids: retained,
            observation: None,
            image: None,
            discover: None,
            actions_applied: None,
            handoff_generation: None,
            may_have_acted: true,
            actions_replayed: false,
            fresh_observation_required: false,
            next: Some("retry_cleanup".to_owned()),
            error: Some(BrokerError::cleanup_pending(message)),
        }
    }
}

fn unix_millis_after(duration: Duration) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    now.as_millis()
        .saturating_add(duration.as_millis())
        .min(u64::MAX as u128) as u64
}

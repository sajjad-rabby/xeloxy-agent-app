//! The authenticated loopback bridge between the OpenCode computer plugin and
//! the broker.
//!
//! The plugin runs inside the OpenCode sidecar.  It owns no native identity,
//! no lease id and no bridge credential of its own: it forwards a model
//! request plus a trusted session scope to this bridge over loopback HTTP,
//! authenticated with a bearer token that exists only for the lifetime of the
//! process.
//!
//! This module owns the parts the broker cannot:
//!
//! * the bearer check, which happens before any broker state is touched;
//! * the independent verification of the caller's OpenCode ancestry against
//!   the persisted XELOXY conversation binding;
//! * the choice of the conversation's lease, so a model can never name one;
//! * the translation between the plugin's wire format and the broker's
//!   receipts.
//!
//! The bridge is deliberately *not* a webview route.  The ordinary API is
//! guarded by a browser origin check; this endpoint is guarded by a secret
//! that only the sidecar's environment holds.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use uuid::Uuid;

use xeloxy_engine::client::EngineClient;

use crate::computer_broker::{
    ActArgs, BrokerError, BrokerErrorCode, CleanupState, CloseArgs, ComputerAction, ComputerBroker,
    DiscoverArgs, LeaseId, MemberProfile, ModelOperationRequest, ObservationId, ObservationRect,
    ObserveArgs, OpenArgs, OperationRequest, Point, ReceiptStatus, StatusArgs, TrustedRequester,
    ZoomArgs,
};
use crate::sessions::SessionStore;
use crate::state::SharedState;

/// The protocol marker the plugin and the bridge agree on.
pub const BRIDGE_PROTOCOL: &str = "xeloxy.computer-use/1";

/// The only path the bridge answers on.
pub const BRIDGE_PATH: &str = "/v1/computer/calls";

/// The environment variable that carries the bridge URL to the sidecar.
pub const BRIDGE_URL_ENV: &str = "XELOXY_COMPUTER_BRIDGE_URL";

/// The environment variable that carries the bridge token to the sidecar.
pub const BRIDGE_TOKEN_ENV: &str = "XELOXY_COMPUTER_BRIDGE_TOKEN";

/// The largest request body the bridge reads.
pub const MAX_BODY_BYTES: usize = 1_048_576;

/// The largest crew ancestry the bridge walks.
///
/// The chain may hold this many ancestors below the canonical root, so the
/// chain itself is at most one longer.
pub const MAX_ANCESTRY_DEPTH: usize = 4;

/// The largest number of actions one bridge call may carry.
pub const MAX_ACTIONS: usize = 8;

/// The engine whose sessions the bridge trusts.
const TRUSTED_ENGINE: &str = "opencode";

/// The in-memory state of the bridge.
#[derive(Clone)]
pub struct ComputerBridge {
    broker: Arc<ComputerBroker>,
    /// The bearer token.  It is generated per launch and never written down.
    token: String,
    /// The lease each conversation currently owns.
    ///
    /// The bridge remembers the lease so a model never has to name one, and
    /// so a second conversation can never reach the first conversation's
    /// window.
    leases: Arc<RwLock<HashMap<String, LeaseId>>>,
    /// The engine client the bridge asks about session ancestry.
    ///
    /// Production leaves this unset and asks the supervisor for a client on
    /// every call, so a sidecar that moved to another port is still the one
    /// that is asked.  The integration tests point it at a stub sidecar
    /// instead of starting a real one.
    client: Arc<RwLock<Option<EngineClient>>>,
}

impl ComputerBridge {
    /// Create a bridge with a fresh, per-launch bearer token.
    pub fn new(broker: Arc<ComputerBroker>) -> Self {
        let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        Self::with_token(broker, token)
    }

    /// Create a bridge with a known token.
    ///
    /// Tests use this so the token is predictable.  Production callers use
    /// [`Self::new`], which mints a fresh one.
    pub fn with_token(broker: Arc<ComputerBroker>, token: String) -> Self {
        Self {
            broker,
            token,
            leases: Arc::new(RwLock::new(HashMap::new())),
            client: Arc::new(RwLock::new(None)),
        }
    }

    /// Ask a particular engine client about the session ancestry.
    ///
    /// Production does not call this: the bridge asks the supervisor, so the
    /// client always points at the sidecar that is actually running.  The
    /// integration tests call it with a client aimed at a stub sidecar, so
    /// the ancestry walk can be exercised without starting an engine.
    pub async fn use_client(&self, client: EngineClient) {
        *self.client.write().await = Some(client);
    }

    /// The engine client the bridge should use, if one was named.
    pub async fn client(&self) -> Option<EngineClient> {
        self.client.read().await.clone()
    }

    /// The broker this bridge drives.
    pub fn broker(&self) -> &Arc<ComputerBroker> {
        &self.broker
    }

    /// The bearer token the sidecar has to present.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The loopback URL the sidecar has to call.
    pub fn url(&self, port: u16) -> String {
        format!("http://127.0.0.1:{port}{BRIDGE_PATH}")
    }

    /// The environment entries the sidecar needs to reach the bridge.
    ///
    /// The token travels through the engine's runtime environment, which is
    /// redacted in every log and never written to the configuration file.
    pub fn runtime_env(&self, port: u16) -> Vec<(String, String)> {
        vec![
            (BRIDGE_URL_ENV.to_owned(), self.url(port)),
            (BRIDGE_TOKEN_ENV.to_owned(), self.token.clone()),
        ]
    }

    /// Remember which lease a conversation owns.
    pub async fn remember_lease(&self, conversation_id: &str, lease_id: &LeaseId) {
        self.leases
            .write()
            .await
            .insert(conversation_id.to_owned(), lease_id.clone());
    }

    /// Forget a conversation's lease.
    pub async fn forget_lease(&self, conversation_id: &str) {
        self.leases.write().await.remove(conversation_id);
    }

    /// The lease a conversation owns, if the bridge remembers one.
    pub async fn remembered_lease(&self, conversation_id: &str) -> Option<LeaseId> {
        self.leases.read().await.get(conversation_id).cloned()
    }
}

/// A bridge failure, with the status and the machine-readable code.
struct BridgeError {
    status: StatusCode,
    code: String,
    message: String,
    next: Option<String>,
    fresh_observation_required: Option<bool>,
    actions_replayed: Option<bool>,
    may_have_acted: Option<bool>,
}

impl BridgeError {
    fn new(status: StatusCode, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            next: None,
            fresh_observation_required: None,
            actions_replayed: None,
            may_have_acted: None,
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_arguments", message)
    }

    fn forbidden(code: &str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, code, message)
    }

    fn with_next(mut self, next: impl Into<String>) -> Self {
        self.next = Some(next.into());
        self
    }

    fn into_response(self) -> Response {
        let mut error = json!({
            "code": self.code,
            "message": self.message,
        });
        if let Some(next) = self.next {
            error["next"] = Value::String(next);
        }
        if let Some(fresh) = self.fresh_observation_required {
            error["fresh_observation_required"] = Value::Bool(fresh);
        }
        if let Some(replayed) = self.actions_replayed {
            error["actions_replayed"] = Value::Bool(replayed);
        }
        if let Some(acted) = self.may_have_acted {
            error["may_have_acted"] = Value::Bool(acted);
        }
        (self.status, Json(json!({ "error": error }))).into_response()
    }
}

/// Translate a broker failure into a bridge failure.
fn from_broker(error: BrokerError) -> BridgeError {
    let status = match error.code {
        BrokerErrorCode::InvalidArguments => StatusCode::BAD_REQUEST,
        BrokerErrorCode::MissingSession
        | BrokerErrorCode::SessionUnknown
        | BrokerErrorCode::SessionRequired => StatusCode::FORBIDDEN,
        BrokerErrorCode::SessionOpen | BrokerErrorCode::DispatchUncertain => {
            StatusCode::BAD_GATEWAY
        }
        BrokerErrorCode::CleanupPending => StatusCode::SERVICE_UNAVAILABLE,
        BrokerErrorCode::ComputerBusy
        | BrokerErrorCode::WindowBusy
        | BrokerErrorCode::SessionPaused
        | BrokerErrorCode::ObservationRequired
        | BrokerErrorCode::ObservationExpired
        | BrokerErrorCode::OutOfBounds
        | BrokerErrorCode::RequestConflict
        | BrokerErrorCode::WindowMoved
        | BrokerErrorCode::WindowClosed
        | BrokerErrorCode::FocusLost
        | BrokerErrorCode::PersonInterrupted => StatusCode::CONFLICT,
    };
    let mut bridge = BridgeError::new(status, broker_code(error.code), error.message);
    bridge.next = error.next;
    bridge.fresh_observation_required = error.fresh_observation_required;
    bridge.actions_replayed = error.actions_replayed;
    bridge.may_have_acted = error.may_have_acted;
    bridge
}

/// The stable wire name of a broker error code.
fn broker_code(code: BrokerErrorCode) -> String {
    serde_json::to_value(code)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "invalid_arguments".to_owned())
}

/// The request envelope the plugin sends.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BridgeEnvelope {
    protocol: String,
    operation: String,
    trusted_scope: ScopeEnvelope,
    arguments: Value,
}

/// The trusted scope the plugin sends.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeEnvelope {
    session_id: String,
    canonical_root_session_id: String,
    #[serde(default)]
    parent_session_id: Option<String>,
}

/// The model arguments of `computer_open`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenArguments {
    app_id: String,
    purpose: String,
    #[serde(default)]
    screenshot: Option<bool>,
}

/// The model arguments of `computer_observe`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObserveArguments {
    #[serde(default)]
    include_image: Option<bool>,
    #[serde(default)]
    elements: Option<String>,
    #[serde(default)]
    menus: Option<bool>,
}

/// The model arguments of `computer_act`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActArguments {
    observation_id: String,
    #[serde(default)]
    action: Option<Value>,
    #[serde(default)]
    actions: Option<Vec<Value>>,
    #[serde(default)]
    intent: Option<String>,
    #[serde(default)]
    screenshot: Option<bool>,
    #[serde(default)]
    pacing: Option<String>,
    #[serde(default)]
    retry_ms: Option<u64>,
}

/// The model arguments of `computer_zoom`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ZoomArguments {
    observation_id: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// The empty arguments of `computer_discover`, `computer_status` and
/// `computer_close`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArguments {}

/// The verified authority behind one bridge call.
struct VerifiedScope {
    conversation_id: String,
    canonical_root_session_id: String,
    /// The root requester.  The bridge acts under the conversation's root
    /// authority, so a descendant reaches the conversation's own lease and
    /// never a sibling's.
    root: TrustedRequester,
    /// The verified ancestry, from the requesting session up to the top.
    chain: Vec<ChainEntry>,
}

/// One session in the verified ancestry.
#[derive(Clone)]
struct ChainEntry {
    id: String,
    title: Option<String>,
}

/// Answer one bridge call.
///
/// The bearer token is checked before the body is read and before any broker
/// state is touched.  An unauthenticated caller learns nothing about the
/// broker, the leases or the conversations.
pub async fn handle(State(state): State<SharedState>, headers: HeaderMap, body: Bytes) -> Response {
    let bridge = state.computer_bridge.clone();
    if !authorized(&headers, bridge.token()) {
        return BridgeError::new(
            StatusCode::UNAUTHORIZED,
            "bridge_unauthorized",
            "The XELOXY computer bridge rejected this plugin's credentials.",
        )
        .into_response();
    }
    match call(&state, &bridge, body).await {
        Ok(response) => response.into_response(),
        Err(error) => error.into_response(),
    }
}

/// Whether the request carries the bridge's bearer token.
///
/// The comparison is constant time over the SHA-256 digests, so neither the
/// token's contents nor its length leak through the response time.
fn authorized(headers: &HeaderMap, token: &str) -> bool {
    let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(presented) = value.strip_prefix("Bearer ") else {
        return false;
    };
    let presented = presented.trim();
    if presented.is_empty() {
        return false;
    }
    let left = Sha256::digest(presented.as_bytes());
    let right = Sha256::digest(token.as_bytes());
    let mut difference = 0u8;
    for (left, right) in left.iter().zip(right.iter()) {
        difference |= left ^ right;
    }
    difference == 0
}

/// Read one bridge call and answer it.
async fn call(
    state: &SharedState,
    bridge: &ComputerBridge,
    body: Bytes,
) -> Result<Json<Value>, BridgeError> {
    if body.len() > MAX_BODY_BYTES {
        return Err(BridgeError::invalid(
            "The computer bridge request is larger than the bridge accepts.",
        ));
    }
    let envelope: BridgeEnvelope = serde_json::from_slice(&body).map_err(|error| {
        BridgeError::invalid(format!("The computer bridge request is malformed: {error}"))
    })?;
    if envelope.protocol != BRIDGE_PROTOCOL {
        return Err(BridgeError::invalid(
            "The computer bridge request used an unknown protocol.",
        ));
    }

    let client = engine_client(state, bridge).await?;
    let sessions = state.sessions.read().await;
    let scope = verify_scope(&client, &sessions, &envelope.trusted_scope).await?;
    drop(sessions);

    ensure_crew(bridge.broker(), &scope)?;

    match envelope.operation.as_str() {
        "computer_discover" => discover(bridge, &scope, &envelope.arguments).await,
        "computer_open" => open(bridge, &scope, &envelope.arguments).await,
        "computer_observe" => observe(bridge, &scope, &envelope.arguments).await,
        "computer_act" => act(bridge, &scope, &envelope.arguments).await,
        "computer_zoom" => zoom(bridge, &scope, &envelope.arguments).await,
        "computer_status" => status(bridge, &scope, &envelope.arguments).await,
        "computer_close" => close(bridge, &scope, &envelope.arguments).await,
        other => Err(BridgeError::invalid(format!(
            "Unknown computer operation \"{other}\"."
        ))),
    }
}

/// Build a client for the local sidecar.
///
/// A client that was named explicitly is used as it is; otherwise the
/// supervisor is asked, so the bridge always talks to the sidecar that is
/// actually running.
async fn engine_client(
    state: &SharedState,
    bridge: &ComputerBridge,
) -> Result<EngineClient, BridgeError> {
    if let Some(client) = bridge.client().await {
        return Ok(client);
    }
    xeloxy_engine::dispatcher_for(&state.engine)
        .map(|dispatcher| dispatcher.client().clone())
        .map_err(|error| {
            BridgeError::forbidden(
                "session_unknown",
                format!("The OpenCode sidecar is unavailable: {error}"),
            )
        })
}

/// Whether a session id is usable as an identifier.
fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.chars().any(|character| character.is_control())
}

/// Verify the caller's scope against the engine and the durable binding.
///
/// The plugin's scope is a hint.  The bridge walks the ancestry itself, finds
/// the topmost session that XELOXY has bound to a conversation, and checks
/// that every bound session in the chain names the same conversation.  A
/// model that invents a root, a parent or a conversation therefore gets
/// nothing.
async fn verify_scope(
    client: &EngineClient,
    sessions: &SessionStore,
    scope: &ScopeEnvelope,
) -> Result<VerifiedScope, BridgeError> {
    if !valid_id(&scope.session_id)
        || !valid_id(&scope.canonical_root_session_id)
        || scope
            .parent_session_id
            .as_deref()
            .is_some_and(|parent| !valid_id(parent))
    {
        return Err(BridgeError::invalid(
            "The trusted scope carries an invalid session id.",
        ));
    }
    if scope.parent_session_id.as_deref() == Some(scope.session_id.as_str()) {
        return Err(BridgeError::invalid(
            "The trusted scope names the requesting session as its own parent.",
        ));
    }

    let chain = ancestry(client, &scope.session_id).await?;

    if !chain
        .iter()
        .any(|entry| entry.id == scope.canonical_root_session_id)
    {
        return Err(BridgeError::forbidden(
            "session_unknown",
            "The claimed canonical root is not in the verified session ancestry.",
        ));
    }
    if let Some(parent) = scope.parent_session_id.as_deref() {
        if !chain.iter().any(|entry| entry.id == parent) {
            return Err(BridgeError::forbidden(
                "session_unknown",
                "The claimed parent session is not in the verified session ancestry.",
            ));
        }
    }

    let mut conversation: Option<String> = None;
    let mut canonical_root: Option<String> = None;
    for entry in chain.iter().rev() {
        let Some(bound) = sessions.conversation_for_engine_session(TRUSTED_ENGINE, &entry.id)
        else {
            continue;
        };
        match &conversation {
            Some(existing) if existing != &bound => {
                return Err(BridgeError::forbidden(
                    "session_unknown",
                    "The session ancestry is bound to more than one conversation.",
                ));
            }
            Some(_) => {}
            None => {
                conversation = Some(bound);
                canonical_root = Some(entry.id.clone());
            }
        }
    }

    let conversation_id = conversation.ok_or_else(|| {
        BridgeError::forbidden(
            "session_unknown",
            "This conversation is not bound to an OpenCode session.",
        )
    })?;
    let canonical_root_session_id = canonical_root.ok_or_else(|| {
        BridgeError::forbidden(
            "session_unknown",
            "This conversation has no canonical root session.",
        )
    })?;

    Ok(VerifiedScope {
        conversation_id: conversation_id.clone(),
        canonical_root_session_id: canonical_root_session_id.clone(),
        root: TrustedRequester::root(canonical_root_session_id, conversation_id.clone()),
        chain,
    })
}

/// Walk the `parentID` ancestry of one session.
///
/// The walk is bounded, refuses a cycle, and stops at the top of the chain.
async fn ancestry(client: &EngineClient, session_id: &str) -> Result<Vec<ChainEntry>, BridgeError> {
    let mut chain: Vec<ChainEntry> = Vec::new();
    let mut current = session_id.to_owned();
    loop {
        let session = client.session(&current).await.map_err(|error| {
            BridgeError::forbidden(
                "session_unknown",
                format!("The OpenCode sidecar could not be asked about the session: {error}"),
            )
        })?;
        let Some(session) = session else {
            if chain.is_empty() {
                return Err(BridgeError::forbidden(
                    "session_unknown",
                    "The requesting OpenCode session does not exist.",
                ));
            }
            break;
        };
        if chain.iter().any(|entry| entry.id == session.id) {
            return Err(BridgeError::forbidden(
                "session_unknown",
                "The OpenCode session ancestry contains a cycle.",
            ));
        }
        chain.push(ChainEntry {
            id: session.id.clone(),
            title: session.title.clone(),
        });
        let Some(parent) = session.parent_id.clone() else {
            break;
        };
        if chain.len() > MAX_ANCESTRY_DEPTH {
            return Err(BridgeError::forbidden(
                "session_unknown",
                "The OpenCode session ancestry exceeds the supported depth.",
            ));
        }
        current = parent;
    }
    Ok(chain)
}

/// Make sure the conversation's crew has its grants, root first.
///
/// The broker refuses a child whose parent is not granted, so the walk goes
/// from the canonical root down to the requesting session.
fn ensure_crew(broker: &ComputerBroker, scope: &VerifiedScope) -> Result<(), BridgeError> {
    let Some(root_index) = scope
        .chain
        .iter()
        .position(|entry| entry.id == scope.canonical_root_session_id)
    else {
        return Err(BridgeError::forbidden(
            "session_unknown",
            "The canonical root session is not in the verified ancestry.",
        ));
    };
    for index in (0..=root_index).rev() {
        let entry = &scope.chain[index];
        let profile = MemberProfile::new(
            display_name(entry, index == root_index),
            "computer",
            "XELOXY computer control",
        );
        let requester = if index == root_index {
            TrustedRequester::root(entry.id.clone(), scope.conversation_id.clone())
        } else {
            let parent = scope
                .chain
                .get(index + 1)
                .map(|entry| entry.id.clone())
                .ok_or_else(|| {
                    BridgeError::forbidden(
                        "session_unknown",
                        "The verified ancestry has no parent for this session.",
                    )
                })?;
            TrustedRequester::child(
                entry.id.clone(),
                scope.canonical_root_session_id.clone(),
                Some(parent),
                scope.conversation_id.clone(),
            )
        };
        broker
            .ensure_grant(&requester, profile)
            .map_err(from_broker)?;
    }
    Ok(())
}

/// The name a crew member is shown under.
fn display_name(entry: &ChainEntry, is_root: bool) -> String {
    if is_root {
        return "XELOXY".to_owned();
    }
    match entry.title.as_deref() {
        Some(title) if !title.trim().is_empty() => title.trim().to_owned(),
        _ => "XELOXY agent".to_owned(),
    }
}

/// Choose the lease a conversation acts on.
///
/// The bridge remembers the lease it opened for the conversation.  When it
/// does not remember one, the conversation's canonical root is asked for the
/// leases it owns.  A sibling conversation's lease is never selected.
async fn select_lease(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
) -> Result<LeaseId, BridgeError> {
    if let Some(lease_id) = bridge.remembered_lease(&scope.conversation_id).await {
        return Ok(lease_id);
    }
    let leases = bridge
        .broker()
        .leases_for_session(&scope.root)
        .map_err(from_broker)?;
    let Some(lease) = leases.first() else {
        return Err(BridgeError::forbidden(
            "session_unknown",
            "This conversation has no active computer lease.",
        )
        .with_next("open"));
    };
    bridge
        .remember_lease(&scope.conversation_id, &lease.lease_id)
        .await;
    Ok(lease.lease_id.clone())
}

/// Read the arguments of a call, refusing anything unexpected.
fn arguments<T: for<'de> Deserialize<'de>>(value: &Value) -> Result<T, BridgeError> {
    if !value.is_object() {
        return Err(BridgeError::invalid(
            "The computer bridge arguments must be an object.",
        ));
    }
    serde_json::from_value(value.clone()).map_err(|error| {
        BridgeError::invalid(format!(
            "The computer bridge arguments are not valid for this operation: {error}"
        ))
    })
}

/// `computer_discover` — list the computers and apps this conversation can
/// reach.
async fn discover(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let _arguments: EmptyArguments = arguments(raw)?;
    let receipt = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Discover(DiscoverArgs::new()),
        )
        .await
        .map_err(from_broker)?;
    let report = receipt.discover.unwrap_or_default();
    let mut text = String::new();
    if report.computers.is_empty() {
        text.push_str("No XELOXY computer is available on this machine.");
    }
    for computer in &report.computers {
        text.push_str(&format!(
            "Computer {} (adapter {}).\n",
            computer.computer_id, computer.adapter_id
        ));
        if computer.apps.is_empty() {
            text.push_str("  No application is running that this conversation can select.\n");
        }
        for app in &computer.apps {
            text.push_str(&format!("  app_id {} — {}\n", app.app_id, app.title));
        }
        text.push_str(&format!(
            "  Leases already open on this computer: {}.\n",
            computer.lease_ids.len()
        ));
    }
    Ok(text_response(text))
}

/// `computer_open` — select an application for this conversation.
async fn open(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let parsed: OpenArguments = arguments(raw)?;
    if parsed.app_id.trim().is_empty() || parsed.app_id.len() > 256 {
        return Err(BridgeError::invalid(
            "The app_id must be between 1 and 256 characters.",
        ));
    }
    if parsed.purpose.trim().is_empty() || parsed.purpose.len() > 500 {
        return Err(BridgeError::invalid(
            "The purpose must be between 1 and 500 characters.",
        ));
    }

    let discovery = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Discover(DiscoverArgs::new()),
        )
        .await
        .map_err(from_broker)?;
    let report = discovery.discover.unwrap_or_default();
    let Some(computer) = report.computers.first() else {
        return Err(BridgeError::forbidden(
            "session_unknown",
            "No XELOXY computer is available on this machine.",
        ));
    };
    let title = computer
        .apps
        .iter()
        .find(|app| app.app_id == parsed.app_id)
        .map(|app| app.title.clone());

    let receipt = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Open(OpenArgs::new(
                computer.adapter_id.clone(),
                computer.computer_id.clone(),
                title.clone().unwrap_or_else(|| parsed.app_id.clone()),
            )),
        )
        .await
        .map_err(from_broker)?;
    let Some(lease_id) = receipt.lease_ids.first().cloned() else {
        return Err(BridgeError::new(
            StatusCode::BAD_GATEWAY,
            "dispatch_uncertain",
            "The native lease was opened but no lease id was returned.",
        ));
    };
    bridge
        .remember_lease(&scope.conversation_id, &lease_id)
        .await;

    let text = format!(
        "Opened {} for this conversation.\n",
        title.unwrap_or_else(|| parsed.app_id.clone())
    );
    let mut content = vec![text_part(text)];
    if parsed.screenshot == Some(true) {
        if let Ok(observation) = observe_once(bridge, scope, &lease_id).await {
            content.push(text_part(observation.text));
            if let Some(image) = observation.image {
                content.push(image_part(image));
            }
        }
    }
    Ok(Json(json!({ "content": content })))
}

/// `computer_observe` — take a fresh observation of the conversation's window.
async fn observe(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let parsed: ObserveArguments = arguments(raw)?;
    if let Some(elements) = parsed.elements.as_deref() {
        if !matches!(elements, "interactive" | "all" | "none") {
            return Err(BridgeError::invalid(
                "The elements argument must be interactive, all or none.",
            ));
        }
    }
    let lease_id = select_lease(bridge, scope).await?;
    let observation = observe_once(bridge, scope, &lease_id).await?;
    let include_image = parsed.include_image != Some(false);
    let mut text = observation.text;
    if parsed.elements.is_some() || parsed.menus == Some(true) {
        text.push_str(
            "\nThis native helper returns pixels only, so it has no separate element or menu listing.",
        );
    }
    let mut content = vec![text_part(text)];
    if include_image {
        if let Some(image) = observation.image {
            content.push(image_part(image));
        }
    }
    Ok(Json(json!({ "content": content })))
}

/// One observation, with its image when the broker has one.
struct ObservationAnswer {
    text: String,
    image: Option<Vec<u8>>,
}

/// Take one observation and describe it.
async fn observe_once(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    lease_id: &LeaseId,
) -> Result<ObservationAnswer, BridgeError> {
    let receipt = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Observe(ObserveArgs::new(lease_id.clone())),
        )
        .await
        .map_err(from_broker)?;
    let observation = receipt.observation.ok_or_else(|| {
        BridgeError::new(
            StatusCode::BAD_GATEWAY,
            "dispatch_uncertain",
            "The observation completed without an observation capability.",
        )
    })?;
    let text = format!(
        "Observation {}. Frame {}x{}. Pass this observation_id to computer_act; it may be used once.",
        observation.observation_id.as_str(),
        observation.frame.width,
        observation.frame.height
    );
    let image = match receipt.image {
        Some(snapshot) => {
            let claimed = bridge
                .broker()
                .claim_image(&scope.root, &snapshot.image_id)
                .map_err(from_broker)?;
            Some(claimed.png)
        }
        None => None,
    };
    Ok(ObservationAnswer { text, image })
}

/// `computer_act` — perform one action or one predictable batch.
async fn act(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let parsed: ActArguments = arguments(raw)?;
    let actions = match (parsed.action, parsed.actions) {
        (Some(_), Some(_)) => {
            return Err(BridgeError::invalid(
                "Provide exactly one of action or actions.",
            ));
        }
        (Some(action), None) => vec![parse_action(&action)?],
        (None, Some(actions)) => {
            if actions.is_empty() || actions.len() > MAX_ACTIONS {
                return Err(BridgeError::invalid(format!(
                    "An action batch must carry between 1 and {MAX_ACTIONS} actions."
                )));
            }
            actions
                .iter()
                .map(parse_action)
                .collect::<Result<Vec<_>, _>>()?
        }
        (None, None) => {
            return Err(BridgeError::invalid(
                "Provide exactly one of action or actions.",
            ));
        }
    };
    let observation_id = ObservationId::parse(&parsed.observation_id).ok_or_else(|| {
        BridgeError::invalid("The observation_id is not a valid observation capability.")
    })?;
    if let Some(pacing) = parsed.pacing.as_deref() {
        if !matches!(pacing, "fast" | "wait" | "wait_retry") {
            return Err(BridgeError::invalid(
                "The pacing argument must be fast, wait or wait_retry.",
            ));
        }
    }
    if let Some(retry_ms) = parsed.retry_ms {
        if !(100..=5_000).contains(&retry_ms) {
            return Err(BridgeError::invalid(
                "The retry_ms argument must be between 100 and 5000.",
            ));
        }
    }
    let lease_id = select_lease(bridge, scope).await?;
    let receipt = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Act(ActArgs::with_actions(
                lease_id.clone(),
                observation_id,
                actions,
            )),
        )
        .await
        .map_err(from_broker)?;
    let applied = receipt.actions_applied.unwrap_or(0);
    let mut text = format!("Applied {applied} action(s).");
    if let Some(intent) = parsed.intent.as_deref() {
        text.push_str(&format!(" Intent: {intent}."));
    }
    if let Some(pacing) = parsed.pacing.as_deref() {
        text.push_str(&format!(" Pacing: {pacing}."));
    }
    if receipt.fresh_observation_required {
        text.push_str(" The window changed, so observe again before the next action.");
    }
    let mut content = vec![text_part(text)];
    if parsed.screenshot == Some(true) {
        match observe_once(bridge, scope, &lease_id).await {
            Ok(observation) => {
                content.push(text_part(observation.text));
                if let Some(image) = observation.image {
                    content.push(image_part(image));
                }
            }
            Err(error) => content.push(text_part(format!(
                "The follow-up observation failed: {}",
                error.message
            ))),
        }
    }
    Ok(Json(json!({ "content": content })))
}

/// `computer_zoom` — read a rectangle of the observation at full resolution.
async fn zoom(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let parsed: ZoomArguments = arguments(raw)?;
    let observation_id = ObservationId::parse(&parsed.observation_id).ok_or_else(|| {
        BridgeError::invalid("The observation_id is not a valid observation capability.")
    })?;
    let lease_id = select_lease(bridge, scope).await?;
    let receipt = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Zoom(ZoomArgs::new(
                lease_id,
                observation_id,
                ObservationRect::new(parsed.x, parsed.y, parsed.width, parsed.height),
            )),
        )
        .await
        .map_err(from_broker)?;
    let text = format!(
        "Zoomed {}x{} at ({}, {}).",
        parsed.width, parsed.height, parsed.x, parsed.y
    );
    let mut content = vec![text_part(text)];
    if let Some(snapshot) = receipt.image {
        let claimed = bridge
            .broker()
            .claim_image(&scope.root, &snapshot.image_id)
            .map_err(from_broker)?;
        content.push(image_part(claimed.png));
    }
    Ok(Json(json!({ "content": content })))
}

/// `computer_status` — report the state of the conversation's lease.
async fn status(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let _arguments: EmptyArguments = arguments(raw)?;
    let lease_id = select_lease(bridge, scope).await?;
    let receipt = bridge
        .broker()
        .execute_model(
            &scope.root,
            ModelOperationRequest::Status(StatusArgs::new(lease_id.clone())),
        )
        .await
        .map_err(from_broker)?;
    let mut text = String::from("The conversation's computer lease is live.\n");
    if let Some(lease) = bridge
        .broker()
        .leases_for_session(&scope.root)
        .map_err(from_broker)?
        .into_iter()
        .find(|lease| lease.lease_id == lease_id)
    {
        text.push_str(&format!(
            "Application {} on computer {} is {}{}.\n",
            lease.app,
            lease.computer_id,
            if lease.paused { "paused" } else { "running" },
            if lease.cleanup_state == CleanupState::CleanupPending {
                ", awaiting confirmed cleanup"
            } else {
                ""
            }
        ));
    }
    if receipt.fresh_observation_required {
        text.push_str("The previous observation is stale; observe again.\n");
    }
    Ok(text_response(text))
}

/// `computer_close` — close the conversation's lease and confirm cleanup.
async fn close(
    bridge: &ComputerBridge,
    scope: &VerifiedScope,
    raw: &Value,
) -> Result<Json<Value>, BridgeError> {
    let _arguments: EmptyArguments = arguments(raw)?;
    let lease_id = select_lease(bridge, scope).await?;
    let receipt = bridge
        .broker()
        .execute(
            &scope.root,
            OperationRequest::Close(CloseArgs::new(lease_id)),
        )
        .await
        .map_err(from_broker)?;
    bridge.forget_lease(&scope.conversation_id).await;
    let text = if receipt.status == ReceiptStatus::Uncertain {
        "The lease is closing, but the helper has not confirmed its cleanup yet.".to_owned()
    } else {
        "The conversation's computer lease is closed and its cleanup is confirmed.".to_owned()
    };
    Ok(text_response(text))
}

/// Build a text-only answer.
fn text_response(text: impl Into<String>) -> Json<Value> {
    Json(json!({ "content": [text_part(text.into())] }))
}

/// One text part of an answer.
fn text_part(text: String) -> Value {
    json!({ "type": "text", "text": text })
}

/// One image part of an answer.
fn image_part(png: Vec<u8>) -> Value {
    json!({
        "type": "image",
        "data": BASE64.encode(png),
        "mimeType": "image/png",
    })
}

/// Read one action out of the model arguments.
fn parse_action(value: &Value) -> Result<ComputerAction, BridgeError> {
    let object = value
        .as_object()
        .ok_or_else(|| BridgeError::invalid("Each action must be an object."))?;
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| BridgeError::invalid("Each action must have a string type."))?;
    match kind {
        "move" => {
            only_keys(object, &["type", "x", "y"])?;
            Ok(ComputerAction::Move {
                point: point(object)?,
            })
        }
        "click" => {
            only_keys(object, &["type", "x", "y"])?;
            Ok(ComputerAction::Click {
                point: point(object)?,
            })
        }
        "double_click" => {
            only_keys(object, &["type", "x", "y"])?;
            Ok(ComputerAction::DoubleClick {
                point: point(object)?,
            })
        }
        "triple_click" => {
            only_keys(object, &["type", "x", "y"])?;
            Ok(ComputerAction::TripleClick {
                point: point(object)?,
            })
        }
        "right_click" => {
            only_keys(object, &["type", "x", "y"])?;
            Ok(ComputerAction::RightClick {
                point: point(object)?,
            })
        }
        "scroll" => {
            only_keys(object, &["type", "x", "y", "delta_x", "delta_y"])?;
            Ok(ComputerAction::Scroll {
                point: point(object)?,
                delta_x: integer(object, "delta_x", -1_200, 1_200)? as i32,
                delta_y: integer(object, "delta_y", -1_200, 1_200)? as i32,
            })
        }
        "drag" => {
            only_keys(object, &["type", "path", "smooth"])?;
            let raw = object
                .get("path")
                .and_then(Value::as_array)
                .ok_or_else(|| BridgeError::invalid("A drag path must be an array."))?;
            if raw.len() < 2 || raw.len() > 256 {
                return Err(BridgeError::invalid(
                    "A drag path must contain between 2 and 256 points.",
                ));
            }
            let points = raw
                .iter()
                .map(|entry| {
                    let entry = entry.as_object().ok_or_else(|| {
                        BridgeError::invalid("Drag path entries must be objects.")
                    })?;
                    only_keys(entry, &["x", "y"])?;
                    Ok(Point {
                        x: coordinate(entry, "x")?,
                        y: coordinate(entry, "y")?,
                    })
                })
                .collect::<Result<Vec<_>, BridgeError>>()?;
            Ok(ComputerAction::Drag { points })
        }
        "type" => {
            only_keys(object, &["type", "text"])?;
            let text = object
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| BridgeError::invalid("A type action needs text."))?;
            if text.is_empty() || text.len() > 8_000 {
                return Err(BridgeError::invalid(
                    "Typed text must be between 1 and 8000 characters.",
                ));
            }
            Ok(ComputerAction::Type {
                text: text.to_owned(),
            })
        }
        "key" => {
            only_keys(object, &["type", "key"])?;
            let key = object
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| BridgeError::invalid("A key action needs a key name."))?;
            if key.is_empty() || key.len() > 16 {
                return Err(BridgeError::invalid(
                    "A key name must be between 1 and 16 characters.",
                ));
            }
            Ok(ComputerAction::Key {
                key: key.to_owned(),
            })
        }
        "wait" => {
            only_keys(object, &["type", "ms"])?;
            let milliseconds = integer(object, "ms", 50, 3_000)?;
            Ok(ComputerAction::Wait {
                duration_ms: milliseconds as u64,
            })
        }
        other => Err(BridgeError::invalid(format!(
            "Unsupported action type \"{other}\"."
        ))),
    }
}

/// Refuse any key the action does not define.
fn only_keys(object: &serde_json::Map<String, Value>, allowed: &[&str]) -> Result<(), BridgeError> {
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(BridgeError::invalid(format!(
                "Unexpected action field \"{key}\"."
            )));
        }
    }
    Ok(())
}

/// Read the `x` and `y` of a coordinate action.
fn point(object: &serde_json::Map<String, Value>) -> Result<Point, BridgeError> {
    Ok(Point {
        x: coordinate(object, "x")?,
        y: coordinate(object, "y")?,
    })
}

/// Read one bounded coordinate.
fn coordinate(object: &serde_json::Map<String, Value>, key: &str) -> Result<i32, BridgeError> {
    let value = integer(object, key, 0, 100_000)?;
    Ok(value as i32)
}

/// Read one bounded integer.
fn integer(
    object: &serde_json::Map<String, Value>,
    key: &str,
    minimum: i64,
    maximum: i64,
) -> Result<i64, BridgeError> {
    let value = object
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| BridgeError::invalid(format!("The {key} field must be an integer.")))?;
    if value < minimum || value > maximum {
        return Err(BridgeError::invalid(format!(
            "The {key} field must be between {minimum} and {maximum}."
        )));
    }
    Ok(value)
}

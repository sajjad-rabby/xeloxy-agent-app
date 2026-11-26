//! The trusted desktop takeover controls.
//!
//! The webview may ask what the computer is doing, take the computer over,
//! give it back, end the agent's turn, or end the computer session. Every
//! one of those is a Tauri IPC command rather than an HTTP route, because
//! the authority comes from the desktop shell and not from the loopback
//! origin check that guards the ordinary API.
//!
//! The rules the commands follow are narrow:
//!
//! * only the main webview may ask; the sender label is checked first and
//!   anything else is refused;
//! * the conversation is named, and nothing else is: the engine session,
//!   the lease and the native identity are resolved on this side of the
//!   wire, so a conversation can never reach another conversation's window;
//! * nothing that names a native session, a bearer token, a provider key or
//!   a raw adapter error ever leaves this module.
//!
//! The answers are typed rather than free text. A conversation with no
//! engine session has no computer controls at all, and that is an answer
//! (`not_available`) rather than an error the interface has to parse.

use std::sync::Arc;

use serde::Serialize;
use tauri::{State, WebviewWindow};
use xeloxy_ui::computer_broker::{
    BrokerError, BrokerErrorCode, CloseArgs, ComputerBroker, ContinueArgs, LeaseSnapshot,
    MemberProfile, MemberState, OperationRequest, Receipt, ReceiptStatus, TrustedRequester,
};
use xeloxy_ui::state::SharedState;

/// The engine whose sessions may drive the computer.
const TRUSTED_ENGINE: &str = "opencode";

/// The only webview label that may drive the computer controls.
const MAIN_WINDOW_LABEL: &str = "main";

/// The code that says the command did what it was asked.
const CODE_OK: &str = "ok";

/// The code that says there is nothing here to control.
const CODE_NOT_AVAILABLE: &str = "not_available";

/// The code that says only part of the request was carried out.
const CODE_PARTIAL: &str = "partial";

/// The code that says the computer could not confirm what happened.
const CODE_UNCERTAIN: &str = "uncertain";

/// The sentence used when a conversation has no computer session.
const MESSAGE_NO_SESSION: &str = "This conversation has no computer session.";

/// The sentence used when the sender is not the main window.
const MESSAGE_WRONG_WINDOW: &str =
    "The computer controls are only available in the XELOXY main window.";

/// The window the crew is working in.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerWindowDto {
    /// The width of the window, in pixels.
    pub width: u32,
    /// The height of the window, in pixels.
    pub height: u32,
}

/// One member of the computer crew.
///
/// Only what a person needs to see is here: the name, the application and
/// what the member is doing. No session id and no lease id ever reaches the
/// interface.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerCrewMemberDto {
    /// The name the member is shown under.
    pub display_name: String,
    /// The application the member is working in.
    pub app: String,
    /// What the member is doing: working, waiting, paused or done.
    pub state: String,
}

/// The crew as the interface shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerCrewDto {
    /// Whether the computer controls apply to this conversation at all.
    pub available: bool,
    /// A stable code the interface branches on.
    pub code: String,
    /// One short sentence the interface can show as it is.
    pub message: String,
    /// The members, by name, application and state.
    pub members: Vec<ComputerCrewMemberDto>,
}

/// What the computer is showing right now.
///
/// The answer is read-only. Nothing here observes the screen, because an
/// observation belongs to the agent: taking one would throw away the
/// agent's own observation and make its next click fail for no reason.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerSnapshotDto {
    /// Whether the computer controls apply to this conversation at all.
    pub available: bool,
    /// A stable code the interface branches on.
    pub code: String,
    /// One short sentence the interface can show as it is.
    pub message: String,
    /// The application the conversation's computer session is on.
    pub app: Option<String>,
    /// Whether the person holds the computer right now.
    pub paused: Option<bool>,
    /// The last window the broker saw.
    pub window: Option<ComputerWindowDto>,
}

/// The answer to "take the computer over".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerTakeoverDto {
    /// Whether the computer controls apply to this conversation at all.
    pub available: bool,
    /// A stable code the interface branches on.
    pub code: String,
    /// One short sentence the interface can show as it is.
    pub message: String,
    /// Whether the crew is paused now.
    pub paused: bool,
    /// How many computer sessions were paused.
    pub paused_sessions: usize,
}

/// The answer to "give the computer back".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerContinueDto {
    /// Whether the computer controls apply to this conversation at all.
    pub available: bool,
    /// A stable code the interface branches on.
    pub code: String,
    /// One short sentence the interface can show as it is.
    pub message: String,
    /// Whether the crew is running again.
    pub resumed: bool,
}

/// The answer to "end the computer session".
///
/// The two cleanup flags are kept apart on purpose. A helper that is gone
/// and a helper that has not confirmed its cleanup are not the same thing,
/// and rounding them into one would describe a native session that may
/// still be doing something as though it were finished.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerStopDto {
    /// Whether the computer controls apply to this conversation at all.
    pub available: bool,
    /// A stable code the interface branches on.
    pub code: String,
    /// One short sentence the interface can show as it is.
    pub message: String,
    /// Whether the native session is gone and its cleanup was confirmed.
    pub cleanup_confirmed: bool,
    /// Whether the native session is still waiting for confirmed cleanup.
    pub cleanup_pending: bool,
}

/// The answer to "end the agent turn".
///
/// The two flags are kept apart on purpose. Ending the agent's computer
/// turn and stopping a run that is still writing are two different things,
/// and one does not imply the other.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerEndTurnDto {
    /// Whether the computer controls apply to this conversation at all.
    pub available: bool,
    /// A stable code the interface branches on.
    pub code: String,
    /// One short sentence the interface can show as it is.
    pub message: String,
    /// Whether the agent's computer turn ended.
    pub ended_turn: bool,
    /// Whether a running agent turn was asked to stop.
    pub run_stopped: bool,
}

/// The trusted scope of one conversation's computer controls.
struct ComputerScope {
    /// The conversation the controls belong to.
    conversation_id: String,
    /// The root requester: the conversation's own OpenCode session.
    requester: TrustedRequester,
}

/// Why a scope could not be resolved.
enum ScopeFailure {
    /// The conversation has no engine session, so there is nothing to drive.
    NoSession,
    /// The broker refused the conversation's grant.
    Broker(BrokerError),
}

/// What a broker call answered.
struct BrokerOutcome {
    /// The stable code.
    code: String,
    /// The short sentence.
    message: String,
}

impl BrokerOutcome {
    /// The answer to a refusal.
    fn from_error(error: &BrokerError) -> Self {
        Self {
            code: broker_code(error.code).to_owned(),
            message: broker_message(error).to_owned(),
        }
    }

    /// The answer to a receipt.
    fn from_receipt(receipt: &Receipt, done: &str) -> Self {
        if let Some(error) = receipt.error.as_ref() {
            return Self::from_error(error);
        }
        match receipt.status {
            ReceiptStatus::Completed => Self {
                code: CODE_OK.to_owned(),
                message: done.to_owned(),
            },
            ReceiptStatus::Partial => Self {
                code: CODE_PARTIAL.to_owned(),
                message: "The computer could only be changed in part.".to_owned(),
            },
            ReceiptStatus::Uncertain => Self {
                code: CODE_UNCERTAIN.to_owned(),
                message: "The computer could not confirm what happened.".to_owned(),
            },
        }
    }
}

/// Whether a sender label is allowed to drive the computer controls.
///
/// The rule is one word long: only the main window may ask. A second
/// window, a preview, or anything else the shell might add later is not the
/// main window, and is refused.
fn sender_is_main(label: &str) -> bool {
    label == MAIN_WINDOW_LABEL
}

/// Refuse a sender that is not the main window.
fn require_main_sender(window: &WebviewWindow) -> Result<(), String> {
    if sender_is_main(window.label()) {
        return Ok(());
    }
    Err(MESSAGE_WRONG_WINDOW.to_owned())
}

/// The trusted root requester for a conversation.
///
/// A conversation with no engine session has no computer controls at all,
/// so the answer is "not available" rather than a failure.
fn root_requester(
    conversation_id: &str,
    engine_session_id: Option<&str>,
) -> Option<TrustedRequester> {
    let session_id = engine_session_id?.trim();
    if session_id.is_empty() {
        return None;
    }
    Some(TrustedRequester::root(
        session_id.to_owned(),
        conversation_id,
    ))
}

/// Resolve the conversation's trusted computer scope.
///
/// The engine session is looked up in the session store and the requester is
/// built from that session's id and the conversation id, so the broker sees
/// the same chat the conversation already owns. The grant is made sure of
/// before anything is dispatched, and making sure of it twice is harmless.
async fn resolve_scope(
    state: &SharedState,
    conversation_id: &str,
) -> Result<ComputerScope, ScopeFailure> {
    let engine_session_id = {
        let sessions = state.sessions.read().await;
        sessions
            .engine_session(conversation_id, TRUSTED_ENGINE)
            .map(|session| session.session_id)
    };
    let Some(requester) = root_requester(conversation_id, engine_session_id.as_deref()) else {
        return Err(ScopeFailure::NoSession);
    };
    let broker = Arc::clone(state.computer_bridge.broker());
    let profile = MemberProfile::new("XELOXY", "computer", "XELOXY computer control");
    broker
        .ensure_grant(&requester, profile)
        .map_err(ScopeFailure::Broker)?;
    Ok(ComputerScope {
        conversation_id: conversation_id.to_owned(),
        requester,
    })
}

/// The lease the conversation's controls act on.
///
/// The bridge remembers the lease it opened for the conversation. The
/// remembered lease is the one the controls use: a conversation never names
/// a lease, and one conversation can never reach another's.
async fn remembered_lease(
    broker: &ComputerBroker,
    state: &SharedState,
    scope: &ComputerScope,
) -> Result<Option<LeaseSnapshot>, BrokerError> {
    let Some(lease_id) = state
        .computer_bridge
        .remembered_lease(&scope.conversation_id)
        .await
    else {
        return Ok(None);
    };
    let leases = broker.leases_for_session(&scope.requester)?;
    Ok(leases.into_iter().find(|lease| lease.lease_id == lease_id))
}

/// The lease the conversation's controls act on, with a fallback.
///
/// When the bridge does not remember a lease yet, the conversation's own
/// root session is asked for the lease it owns, and the answer is
/// remembered so the next call finds the same one.
async fn current_lease(
    broker: &ComputerBroker,
    state: &SharedState,
    scope: &ComputerScope,
) -> Result<Option<LeaseSnapshot>, BrokerError> {
    if let Some(lease) = remembered_lease(broker, state, scope).await? {
        return Ok(Some(lease));
    }
    let leases = broker.leases_for_session(&scope.requester)?;
    let Some(lease) = leases.into_iter().next() else {
        return Ok(None);
    };
    state
        .computer_bridge
        .remember_lease(&scope.conversation_id, &lease.lease_id)
        .await;
    Ok(Some(lease))
}

/// The stable wire name of a broker error code.
fn broker_code(code: BrokerErrorCode) -> &'static str {
    match code {
        BrokerErrorCode::InvalidArguments => "invalid_arguments",
        BrokerErrorCode::MissingSession => "missing_session",
        BrokerErrorCode::SessionUnknown => "session_unknown",
        BrokerErrorCode::SessionRequired => "session_required",
        BrokerErrorCode::SessionOpen => "session_open",
        BrokerErrorCode::ComputerBusy => "computer_busy",
        BrokerErrorCode::WindowBusy => "window_busy",
        BrokerErrorCode::SessionPaused => "session_paused",
        BrokerErrorCode::ObservationRequired => "observation_required",
        BrokerErrorCode::ObservationExpired => "observation_expired",
        BrokerErrorCode::OutOfBounds => "out_of_bounds",
        BrokerErrorCode::RequestConflict => "request_conflict",
        BrokerErrorCode::WindowMoved => "window_moved",
        BrokerErrorCode::WindowClosed => "window_closed",
        BrokerErrorCode::FocusLost => "focus_lost",
        BrokerErrorCode::PersonInterrupted => "person_interrupted",
        BrokerErrorCode::DispatchUncertain => "dispatch_uncertain",
        BrokerErrorCode::CleanupPending => "cleanup_pending",
    }
}

/// A short, safe sentence for a broker failure.
///
/// The broker's own message is never returned: it may carry text from the
/// native helper. The sentences here say what happened in the interface's
/// own words.
fn broker_message(error: &BrokerError) -> &'static str {
    match error.code {
        BrokerErrorCode::InvalidArguments => "The computer controls refused the request.",
        BrokerErrorCode::MissingSession
        | BrokerErrorCode::SessionUnknown
        | BrokerErrorCode::SessionRequired => "This conversation has no computer session.",
        BrokerErrorCode::SessionOpen => "The computer session could not be opened.",
        BrokerErrorCode::ComputerBusy | BrokerErrorCode::WindowBusy => {
            "The computer is busy with something else."
        }
        BrokerErrorCode::SessionPaused => "The computer session is paused.",
        BrokerErrorCode::ObservationRequired | BrokerErrorCode::ObservationExpired => {
            "The computer has to be looked at again."
        }
        BrokerErrorCode::OutOfBounds => "The point is outside the window.",
        BrokerErrorCode::RequestConflict => "Another computer request is already running.",
        BrokerErrorCode::WindowMoved => "The window moved.",
        BrokerErrorCode::WindowClosed => "The window was closed.",
        BrokerErrorCode::FocusLost => "The window lost the focus.",
        BrokerErrorCode::PersonInterrupted => "The computer session was interrupted.",
        BrokerErrorCode::DispatchUncertain => "The computer could not confirm what happened.",
        BrokerErrorCode::CleanupPending => "The computer session is still being cleaned up.",
    }
}

/// What a crew member is doing, as the interface writes it.
fn member_state(state: MemberState) -> String {
    match state {
        MemberState::Working => "working",
        MemberState::Waiting => "waiting",
        MemberState::Paused => "paused",
        MemberState::Done => "done",
    }
    .to_owned()
}

/// What the computer is doing right now.
///
/// The answer is read-only: it reports the lease the conversation owns and
/// the last frame the broker saw, and it never observes the screen itself.
#[tauri::command]
pub async fn computer_snapshot(
    window: WebviewWindow,
    state: State<'_, SharedState>,
    conversation_id: String,
) -> Result<ComputerSnapshotDto, String> {
    require_main_sender(&window)?;
    let state = Arc::clone(state.inner());
    let scope = match resolve_scope(&state, &conversation_id).await {
        Ok(scope) => scope,
        Err(ScopeFailure::NoSession) => return Ok(ComputerSnapshotDto::not_available()),
        Err(ScopeFailure::Broker(error)) => return Ok(ComputerSnapshotDto::failed(&error)),
    };
    let broker = Arc::clone(state.computer_bridge.broker());
    let lease = match current_lease(&broker, &state, &scope).await {
        Ok(Some(lease)) => lease,
        Ok(None) => return Ok(ComputerSnapshotDto::not_available()),
        Err(error) => return Ok(ComputerSnapshotDto::failed(&error)),
    };
    let window = match broker.inventory(&scope.requester) {
        Ok(inventory) => inventory
            .members
            .into_iter()
            .find(|member| member.trusted_session_id == scope.requester.session_id())
            .and_then(|member| member.frame)
            .map(|frame| ComputerWindowDto {
                width: frame.width,
                height: frame.height,
            }),
        Err(error) => return Ok(ComputerSnapshotDto::failed(&error)),
    };
    Ok(ComputerSnapshotDto {
        available: true,
        code: CODE_OK.to_owned(),
        message: "The computer session is open.".to_owned(),
        app: Some(lease.app.clone()),
        paused: Some(lease.paused),
        window,
    })
}

/// The crew the conversation is working with.
///
/// The list carries names, applications and states. The ids behind them stay
/// in the broker.
#[tauri::command]
pub async fn computer_crew(
    window: WebviewWindow,
    state: State<'_, SharedState>,
    conversation_id: String,
) -> Result<ComputerCrewDto, String> {
    require_main_sender(&window)?;
    let state = Arc::clone(state.inner());
    let scope = match resolve_scope(&state, &conversation_id).await {
        Ok(scope) => scope,
        Err(ScopeFailure::NoSession) => return Ok(ComputerCrewDto::not_available()),
        Err(ScopeFailure::Broker(error)) => return Ok(ComputerCrewDto::failed(&error)),
    };
    let broker = Arc::clone(state.computer_bridge.broker());
    let inventory = match broker.inventory(&scope.requester) {
        Ok(inventory) => inventory,
        Err(error) => return Ok(ComputerCrewDto::failed(&error)),
    };
    let members = inventory
        .members
        .into_iter()
        .map(|member| ComputerCrewMemberDto {
            display_name: member.display_name,
            app: member.app,
            state: member_state(member.state),
        })
        .collect();
    Ok(ComputerCrewDto {
        available: true,
        code: CODE_OK.to_owned(),
        message: "The crew is listed.".to_owned(),
        members,
    })
}

/// Take the computer over.
///
/// The person takes the computer from the agent: the agent's input is
/// aborted, its observations are thrown away and the crew is paused. The
/// command reaches the broker directly rather than through the chat, so it
/// works while the agent is mid-run.
#[tauri::command]
pub async fn computer_takeover(
    window: WebviewWindow,
    state: State<'_, SharedState>,
    conversation_id: String,
) -> Result<ComputerTakeoverDto, String> {
    require_main_sender(&window)?;
    let state = Arc::clone(state.inner());
    let scope = match resolve_scope(&state, &conversation_id).await {
        Ok(scope) => scope,
        Err(ScopeFailure::NoSession) => return Ok(ComputerTakeoverDto::not_available()),
        Err(ScopeFailure::Broker(error)) => return Ok(ComputerTakeoverDto::failed(&error)),
    };
    let broker = Arc::clone(state.computer_bridge.broker());
    if let Err(error) = current_lease(&broker, &state, &scope).await {
        return Ok(ComputerTakeoverDto::failed(&error));
    }
    let receipt = match broker
        .execute(&scope.requester, OperationRequest::Takeover)
        .await
    {
        Ok(receipt) => receipt,
        Err(error) => return Ok(ComputerTakeoverDto::failed(&error)),
    };
    let outcome = BrokerOutcome::from_receipt(&receipt, "You have the computer.");
    Ok(ComputerTakeoverDto {
        available: true,
        code: outcome.code,
        message: outcome.message,
        paused: true,
        paused_sessions: receipt.lease_ids.len(),
    })
}

/// Give the computer back to the agent.
///
/// The lease the bridge remembers for the conversation is the one that is
/// handed back, and the handoff generation it was paused at is the one the
/// broker is told about, so a lease that moved on in the meantime is
/// refused rather than resumed blindly.
#[tauri::command]
pub async fn computer_continue(
    window: WebviewWindow,
    state: State<'_, SharedState>,
    conversation_id: String,
) -> Result<ComputerContinueDto, String> {
    require_main_sender(&window)?;
    let state = Arc::clone(state.inner());
    let scope = match resolve_scope(&state, &conversation_id).await {
        Ok(scope) => scope,
        Err(ScopeFailure::NoSession) => return Ok(ComputerContinueDto::not_available()),
        Err(ScopeFailure::Broker(error)) => return Ok(ComputerContinueDto::failed(&error)),
    };
    let broker = Arc::clone(state.computer_bridge.broker());
    let lease = match remembered_lease(&broker, &state, &scope).await {
        Ok(Some(lease)) => lease,
        Ok(None) => return Ok(ComputerContinueDto::not_available()),
        Err(error) => return Ok(ComputerContinueDto::failed(&error)),
    };
    let receipt = match broker
        .execute(
            &scope.requester,
            OperationRequest::Continue(ContinueArgs::new(
                lease.lease_id.clone(),
                lease.handoff_generation,
            )),
        )
        .await
    {
        Ok(receipt) => receipt,
        Err(error) => return Ok(ComputerContinueDto::failed(&error)),
    };
    let resumed = receipt.status == ReceiptStatus::Completed && receipt.error.is_none();
    let outcome = BrokerOutcome::from_receipt(&receipt, "The computer is back with the agent.");
    Ok(ComputerContinueDto {
        available: true,
        code: outcome.code,
        message: outcome.message,
        resumed,
    })
}

/// End the computer session.
///
/// The close is scoped to the lease the bridge remembers for the
/// conversation, so one conversation can never close another's window. The
/// lease is forgotten only when the native helper confirmed its cleanup: a
/// lease that is still waiting keeps its place, and the answer says so.
#[tauri::command]
pub async fn computer_stop(
    window: WebviewWindow,
    state: State<'_, SharedState>,
    conversation_id: String,
) -> Result<ComputerStopDto, String> {
    require_main_sender(&window)?;
    let state = Arc::clone(state.inner());
    let scope = match resolve_scope(&state, &conversation_id).await {
        Ok(scope) => scope,
        Err(ScopeFailure::NoSession) => return Ok(ComputerStopDto::not_available()),
        Err(ScopeFailure::Broker(error)) => return Ok(ComputerStopDto::failed(&error)),
    };
    let broker = Arc::clone(state.computer_bridge.broker());
    let lease = match remembered_lease(&broker, &state, &scope).await {
        Ok(Some(lease)) => lease,
        Ok(None) => return Ok(ComputerStopDto::not_available()),
        Err(error) => return Ok(ComputerStopDto::failed(&error)),
    };
    let receipt = match broker
        .execute(
            &scope.requester,
            OperationRequest::Close(CloseArgs::new(lease.lease_id.clone())),
        )
        .await
    {
        Ok(receipt) => receipt,
        Err(error) => {
            let pending = error.code == BrokerErrorCode::CleanupPending;
            let outcome = BrokerOutcome::from_error(&error);
            return Ok(ComputerStopDto {
                available: true,
                code: outcome.code,
                message: outcome.message,
                cleanup_confirmed: false,
                cleanup_pending: pending,
            });
        }
    };
    let cleanup_confirmed = receipt.status == ReceiptStatus::Completed
        && receipt.lease_ids.is_empty()
        && receipt.error.is_none();
    let cleanup_pending = receipt.status == ReceiptStatus::Uncertain
        || receipt
            .error
            .as_ref()
            .map(|error| error.code == BrokerErrorCode::CleanupPending)
            .unwrap_or(false)
        || !receipt.lease_ids.is_empty();
    if cleanup_confirmed {
        state
            .computer_bridge
            .forget_lease(&scope.conversation_id)
            .await;
    }
    let outcome = BrokerOutcome::from_receipt(&receipt, "The computer session has ended.");
    Ok(ComputerStopDto {
        available: true,
        code: outcome.code,
        message: outcome.message,
        cleanup_confirmed,
        cleanup_pending,
    })
}

/// End the agent's turn.
///
/// The turn ends in two places, and the answer keeps them apart: the agent's
/// computer turn is released by the broker, and a run that is still writing
/// is asked to stop. The grant and the handoff stay as they were, so the
/// conversation can carry on afterwards.
#[tauri::command]
pub async fn computer_end_turn(
    window: WebviewWindow,
    state: State<'_, SharedState>,
    conversation_id: String,
) -> Result<ComputerEndTurnDto, String> {
    require_main_sender(&window)?;
    let state = Arc::clone(state.inner());
    let scope = match resolve_scope(&state, &conversation_id).await {
        Ok(scope) => scope,
        Err(ScopeFailure::NoSession) => return Ok(ComputerEndTurnDto::not_available()),
        Err(ScopeFailure::Broker(error)) => return Ok(ComputerEndTurnDto::failed(&error)),
    };
    /* The run is asked to stop first, so the agent does not open another
     * window while the one it has is being released. */
    let run_stopped = state.chat_cancels.cancel(&scope.conversation_id).await;
    let broker = Arc::clone(state.computer_bridge.broker());
    let receipt = match broker
        .execute(&scope.requester, OperationRequest::EndTurn)
        .await
    {
        Ok(receipt) => receipt,
        Err(error) => {
            let outcome = BrokerOutcome::from_error(&error);
            return Ok(ComputerEndTurnDto {
                available: true,
                code: outcome.code,
                message: outcome.message,
                ended_turn: false,
                run_stopped,
            });
        }
    };
    let outcome = BrokerOutcome::from_receipt(&receipt, "The agent turn has ended.");
    Ok(ComputerEndTurnDto {
        available: true,
        code: outcome.code,
        message: outcome.message,
        ended_turn: true,
        run_stopped,
    })
}

impl ComputerSnapshotDto {
    /// The answer for a conversation with no computer session.
    fn not_available() -> Self {
        Self {
            available: false,
            code: CODE_NOT_AVAILABLE.to_owned(),
            message: MESSAGE_NO_SESSION.to_owned(),
            app: None,
            paused: None,
            window: None,
        }
    }

    /// The answer for a refusal.
    fn failed(error: &BrokerError) -> Self {
        let outcome = BrokerOutcome::from_error(error);
        Self {
            available: true,
            code: outcome.code,
            message: outcome.message,
            app: None,
            paused: None,
            window: None,
        }
    }
}

impl ComputerCrewDto {
    /// The answer for a conversation with no computer session.
    fn not_available() -> Self {
        Self {
            available: false,
            code: CODE_NOT_AVAILABLE.to_owned(),
            message: MESSAGE_NO_SESSION.to_owned(),
            members: Vec::new(),
        }
    }

    /// The answer for a refusal.
    fn failed(error: &BrokerError) -> Self {
        let outcome = BrokerOutcome::from_error(error);
        Self {
            available: true,
            code: outcome.code,
            message: outcome.message,
            members: Vec::new(),
        }
    }
}

impl ComputerTakeoverDto {
    /// The answer for a conversation with no computer session.
    fn not_available() -> Self {
        Self {
            available: false,
            code: CODE_NOT_AVAILABLE.to_owned(),
            message: MESSAGE_NO_SESSION.to_owned(),
            paused: false,
            paused_sessions: 0,
        }
    }

    /// The answer for a refusal.
    fn failed(error: &BrokerError) -> Self {
        let outcome = BrokerOutcome::from_error(error);
        Self {
            available: true,
            code: outcome.code,
            message: outcome.message,
            paused: false,
            paused_sessions: 0,
        }
    }
}

impl ComputerContinueDto {
    /// The answer for a conversation with no computer session.
    fn not_available() -> Self {
        Self {
            available: false,
            code: CODE_NOT_AVAILABLE.to_owned(),
            message: MESSAGE_NO_SESSION.to_owned(),
            resumed: false,
        }
    }

    /// The answer for a refusal.
    fn failed(error: &BrokerError) -> Self {
        let outcome = BrokerOutcome::from_error(error);
        Self {
            available: true,
            code: outcome.code,
            message: outcome.message,
            resumed: false,
        }
    }
}

impl ComputerStopDto {
    /// The answer for a conversation with no computer session.
    fn not_available() -> Self {
        Self {
            available: false,
            code: CODE_NOT_AVAILABLE.to_owned(),
            message: MESSAGE_NO_SESSION.to_owned(),
            cleanup_confirmed: false,
            cleanup_pending: false,
        }
    }

    /// The answer for a refusal.
    fn failed(error: &BrokerError) -> Self {
        let outcome = BrokerOutcome::from_error(error);
        Self {
            available: true,
            code: outcome.code,
            message: outcome.message,
            cleanup_confirmed: false,
            cleanup_pending: error.code == BrokerErrorCode::CleanupPending,
        }
    }
}

impl ComputerEndTurnDto {
    /// The answer for a conversation with no computer session.
    fn not_available() -> Self {
        Self {
            available: false,
            code: CODE_NOT_AVAILABLE.to_owned(),
            message: MESSAGE_NO_SESSION.to_owned(),
            ended_turn: false,
            run_stopped: false,
        }
    }

    /// The answer for a refusal.
    fn failed(error: &BrokerError) -> Self {
        let outcome = BrokerOutcome::from_error(error);
        Self {
            available: true,
            code: outcome.code,
            message: outcome.message,
            ended_turn: false,
            run_stopped: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers as they go over the wire.
    fn answers() -> Vec<String> {
        vec![
            serde_json::to_string(&ComputerSnapshotDto {
                available: true,
                code: CODE_OK.to_owned(),
                message: "The computer session is open.".to_owned(),
                app: Some("notepad".to_owned()),
                paused: Some(false),
                window: Some(ComputerWindowDto {
                    width: 1280,
                    height: 720,
                }),
            })
            .unwrap(),
            serde_json::to_string(&ComputerCrewDto {
                available: true,
                code: CODE_OK.to_owned(),
                message: "The crew is listed.".to_owned(),
                members: vec![ComputerCrewMemberDto {
                    display_name: "XELOXY".to_owned(),
                    app: "computer".to_owned(),
                    state: "working".to_owned(),
                }],
            })
            .unwrap(),
            serde_json::to_string(&ComputerTakeoverDto {
                available: true,
                code: CODE_OK.to_owned(),
                message: "You have the computer.".to_owned(),
                paused: true,
                paused_sessions: 1,
            })
            .unwrap(),
            serde_json::to_string(&ComputerContinueDto {
                available: true,
                code: CODE_OK.to_owned(),
                message: "The computer is back with the agent.".to_owned(),
                resumed: true,
            })
            .unwrap(),
            serde_json::to_string(&ComputerStopDto {
                available: true,
                code: CODE_OK.to_owned(),
                message: "The computer session has ended.".to_owned(),
                cleanup_confirmed: true,
                cleanup_pending: false,
            })
            .unwrap(),
            serde_json::to_string(&ComputerEndTurnDto {
                available: true,
                code: CODE_OK.to_owned(),
                message: "The agent turn has ended.".to_owned(),
                ended_turn: true,
                run_stopped: true,
            })
            .unwrap(),
        ]
    }

    #[test]
    fn an_answer_never_names_a_native_session() {
        for answer in answers() {
            assert!(!answer.contains("native_session_id"), "{answer}");
            assert!(!answer.contains("nativeSessionId"), "{answer}");
        }
    }

    #[test]
    fn an_answer_never_carries_a_credential() {
        for answer in answers() {
            assert!(!answer.contains("bearer"), "{answer}");
            assert!(!answer.contains("token"), "{answer}");
            assert!(!answer.contains("api_key"), "{answer}");
            assert!(!answer.contains("apiKey"), "{answer}");
        }
    }

    #[test]
    fn only_the_main_window_may_drive_the_computer() {
        assert!(sender_is_main("main"));
        assert!(!sender_is_main("main-2"));
        assert!(!sender_is_main("Main"));
        assert!(!sender_is_main(""));
        assert!(!sender_is_main("settings"));
        assert!(!sender_is_main("secondary"));
    }

    #[test]
    fn a_conversation_without_an_engine_session_has_no_computer_controls() {
        assert!(root_requester("conversation-1", None).is_none());
        assert!(root_requester("conversation-1", Some("   ")).is_none());
        assert!(root_requester("conversation-1", Some("session-1")).is_some());
    }

    #[test]
    fn a_missing_engine_session_is_a_typed_answer() {
        let answer = ComputerSnapshotDto::not_available();
        assert!(!answer.available);
        assert_eq!(answer.code, CODE_NOT_AVAILABLE);
        let json = serde_json::to_value(&answer).unwrap();
        assert_eq!(json["code"], "not_available");
        assert_eq!(json["available"], false);
    }

    #[test]
    fn the_cleanup_flags_are_kept_apart() {
        let confirmed = ComputerStopDto {
            available: true,
            code: CODE_OK.to_owned(),
            message: "The computer session has ended.".to_owned(),
            cleanup_confirmed: true,
            cleanup_pending: false,
        };
        assert!(confirmed.cleanup_confirmed);
        assert!(!confirmed.cleanup_pending);

        let pending = ComputerStopDto::failed(&BrokerError::cleanup_pending("the helper is alive"));
        assert!(!pending.cleanup_confirmed);
        assert!(pending.cleanup_pending);
        assert_eq!(pending.code, "cleanup_pending");
    }
}

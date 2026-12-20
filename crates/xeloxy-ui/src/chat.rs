//! The chat path.
//!
//! One message goes in, one answer comes out, and everything that happened
//! is written to XELOXY's own store. The engine that answered is recorded
//! with the run, so the user can always see which engine served a message.
//!
//! The rules this path follows:
//!
//! * XELOXY owns the conversation. The engine's own session id is adapter
//!   metadata and is stored beside the conversation, never instead of it.
//! * The engine is chosen once, before the message is sent, and the choice
//!   is recorded. A fallback is visible.
//! * A tool that needs approval asks the shared gate. The gate is the only
//!   thing that can allow it.

use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use xeloxy_core::{AppEvent, AvatarState, Delivery, EngineChoice, ImagePart, RoutingMode};
use xeloxy_engine::Readiness;
use xeloxy_rig::{
    build_model, RigEngine, RigEngineConfig, RigPermissionHook, ToolCapabilities, Turn,
};
use xeloxy_security::ApprovalGate;
use xeloxy_tasks::{ConversationMessage, EngineSession, MessagePart, RunBinding, RunStatus};

use crate::chat_cancel::RunPermit;
use crate::engine_router::{self, EngineSelection};
use crate::readiness::EnginePath;
use crate::state::SharedState;

/// The engine name the OpenCode session binding is stored under.
const ENGINE_OPENCODE: &str = "opencode";

/// Models whose readiness check recently failed, with the time of the failure.
///
/// The readiness cache keeps only the latest check. Checking a fallback model
/// replaces the failed result, so the next message would wait for the same
/// failing model to time out again. This record skips that wait.
static FAILED_MODELS: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());
const FAILED_MODEL_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn model_recently_failed(model: &str) -> bool {
    FAILED_MODELS
        .lock()
        .map(|failed| {
            failed
                .iter()
                .any(|(id, at)| id == model && at.elapsed() < FAILED_MODEL_RETRY_AFTER)
        })
        .unwrap_or(false)
}

fn remember_failed_model(model: &str) {
    if let Ok(mut failed) = FAILED_MODELS.lock() {
        failed.retain(|(id, at)| id != model && at.elapsed() < FAILED_MODEL_RETRY_AFTER);
        failed.push((model.to_string(), std::time::Instant::now()));
    }
}

/// How many earlier messages a model is given.
///
/// The canonical record keeps every message. This is the window the model
/// reads: a conversation that runs for hours would otherwise re-send its
/// whole history on every turn, and the cost would grow with it.
const HISTORY_MESSAGES: usize = 20;

/// A message the user sent.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatRequest {
    /// What the user typed.
    pub message: String,
    /// The conversation the message belongs to.
    ///
    /// A message without one starts a new conversation in the profile
    /// folder.
    #[serde(default)]
    pub conversation: Option<String>,
    /// A model id (`provider/model`) for this message only.
    #[serde(default)]
    pub model: Option<String>,
    /// A reasoning effort for this message only.
    #[serde(default)]
    pub effort: Option<String>,
    /// The engine choice for this message.
    ///
    /// The interface sends the choice the chat was set to, so a reopened
    /// chat keeps the engine it had instead of taking the app-wide one.
    #[serde(default)]
    pub engine: Option<String>,
    /// A caller-chosen id for this message, so live fragments can be matched
    /// to the reply that finishes.
    #[serde(default)]
    pub run_id: Option<String>,
    /// A frame from the camera, base64 encoded.
    ///
    /// The interface sends the frame the camera saw while it is on, so a
    /// model that can see looks at the picture and reads the words in the
    /// same turn.
    #[serde(default)]
    pub image: Option<String>,
    /// The capture session the frame came from.
    ///
    /// The interface names the session, so the consent that is honoured is
    /// the one the person gave for that camera. A message without one still
    /// needs a live consent, but it is not tied to a particular camera.
    #[serde(default)]
    pub capture_session: Option<String>,
    /// The workspace the work is in.
    ///
    /// The interface sends the workspace the chat belongs to. It decides
    /// which skills may be used and what an approval covers, so a message
    /// without one falls back to the profile folder.
    #[serde(default)]
    pub workspace: Option<String>,
    /// How the message should enter the conversation.
    #[serde(default)]
    pub delivery: Delivery,
}

/// What the chat path did.
#[derive(Debug, Clone, Serialize)]
pub struct ChatReply {
    /// The XELOXY conversation the message belongs to.
    pub conversation: String,
    /// The answer.
    pub reply: String,
    /// The engine that answered.
    pub engine: String,
    /// Why that engine was chosen.
    pub engine_reason: String,
    /// Whether the choice moved away from the preferred engine.
    pub fallback: bool,
    /// The model that answered, when it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The transport the answer came over.
    pub transport: String,
    /// How long the answer took.
    pub duration_ms: u64,
    /// How long the first word of the answer took to arrive.
    ///
    /// The clock starts when the message is sent, so this is the wait the
    /// person actually felt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_response_ms: Option<u64>,
    /// The engine's own session id, kept as adapter metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_session: Option<String>,
    /// A plain note about the camera frame, when one came with the message.
    ///
    /// The frame travels only when the model can see it and the engine can
    /// carry it. When it cannot, the message still goes and this says why,
    /// so nobody is told the agent looked when it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Whether the person stopped the run before it finished.
    ///
    /// What was said before the stop is kept, and the answer says so.
    #[serde(default)]
    pub cancelled: bool,
    /// A reasoning trace the model exposed, when one was kept with the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    /// Whether this reply is a durable follow-up rather than a finished turn.
    #[serde(default)]
    pub queued: bool,
    /// The delivery mode used for this submission.
    pub delivery: String,
    /// The durable queue item, when one was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_item: Option<String>,
}

/// Why a message could not be answered.
#[derive(Debug, thiserror::Error)]
pub enum ChatError {
    #[error("the message is empty")]
    Empty,
    #[error("no model is available: {0}")]
    NoModel(String),
    /// The effort level does not fit the model that was chosen.
    ///
    /// This is its own kind because the model is there and working: the
    /// request asked for something the model does not take, so the answer
    /// is about the request and not about the service.
    #[error("{0}")]
    Effort(String),
    /// The message carries a camera frame and no model can see it.
    ///
    /// This is about the request and not about the service: the picture is
    /// real, and no connected model in the catalogue accepts image input.
    #[error("{0}")]
    Vision(String),
    #[error("the engine could not serve the message: {0}")]
    Engine(String),
    #[error("the conversation could not be stored: {0}")]
    Store(String),
}

/// The engine choice for a message.
///
/// The chat's own choice comes first, so a reopened chat keeps the engine
/// it had instead of taking the app-wide one. A name that is not an engine
/// falls back to the saved choice rather than failing the message.
pub(crate) fn engine_choice_for(requested: Option<&str>, saved: EngineChoice) -> EngineChoice {
    let Some(name) = requested.map(str::trim).filter(|name| !name.is_empty()) else {
        return saved;
    };
    match EngineChoice::parse(&name.to_lowercase()) {
        Some(choice) => choice,
        None => {
            tracing::warn!(
                target: "xeloxy::ui",
                "`{name}` is not an engine, so the saved engine choice is used"
            );
            saved
        }
    }
}

/// The choices one message carries into a run.
///
/// The model and the effort belong to the message, and the workspace says
/// where the work is. They are decided together, so they travel together.
struct RunChoice<'a> {
    model: Option<&'a str>,
    effort: Option<&'a str>,
    workspace: &'a str,
}

/// Run or durably queue one message.
///
/// Admission lives in the follow-up manager. This function is the public
/// chat entry point; admitted runs are executed by [`execute`].
pub async fn handle(state: &SharedState, request: ChatRequest) -> Result<ChatReply, ChatError> {
    crate::followups::submit(state, request).await
}

/// Execute one admitted run.
///
/// The permit was registered before this function was called, so the
/// conversation cannot start a second run while this one is being prepared.
pub(crate) async fn execute(
    state: &SharedState,
    request: ChatRequest,
    permit: RunPermit,
    queued_item_id: Option<String>,
) -> Result<ChatReply, ChatError> {
    let prompt = request.message.trim().to_string();
    if prompt.is_empty() {
        return Err(abort_before_dispatch(
            state,
            &request,
            &permit,
            queued_item_id.as_deref(),
            ChatError::Empty,
        )
        .await);
    }

    let started = Instant::now();
    // The admission permit owns the run id from the durable queue decision
    // through the final event.
    let run_id = permit.run_id().to_string();

    // The workspace the work is in. It decides which skills may be used and
    // what an approval covers, so it is resolved once and carried through
    // the run. A message without one is treated as the profile folder.
    let workspace = request
        .workspace
        .as_deref()
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| state.paths.root().to_string_lossy().to_string());

    // The message's own choice wins, then the saved manual choice, then
    // automatic routing.
    let (saved_model, saved_effort, saved_engine, routing_mode) = {
        let config = state.config.read().await;
        let saved = if config.routing_mode == RoutingMode::Manual {
            (
                config.preferred_model.clone(),
                config.preferred_effort.clone(),
            )
        } else {
            (None, None)
        };
        (saved.0, saved.1, config.engine_choice, config.routing_mode)
    };
    let _ = routing_mode;

    // The engine choice for this message. The chat's own choice comes
    // first, so a reopened chat keeps the engine it had instead of taking
    // the app-wide one.
    let engine_choice = engine_choice_for(request.engine.as_deref(), saved_engine);

    let mut chosen = request
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty() && *model != "auto")
        .map(str::to_string)
        .or(saved_model);

    let effort = request
        .effort
        .as_deref()
        .map(str::trim)
        .filter(|effort| !effort.is_empty())
        .map(str::to_string)
        .or(saved_effort);

    // A frame from the camera rides along with the message.
    //
    // The frame needs a model that can see it, so the picture decides the
    // model when the message did not already name one. When the person
    // named a model that cannot see, the frame is not sent and the reason
    // is in the note: the message is still answered, and nothing pretends
    // the agent looked.
    let mut frame = match request.image.as_deref().map(str::trim) {
        Some(encoded) if !encoded.is_empty() => match xeloxy_vision::image::validate_one(encoded) {
            Ok(image) => Some(ImagePart::new(
                image.format.mime_type().to_string(),
                encoded.to_string(),
            )),
            Err(err) => {
                return Err(abort_before_dispatch(
                    state,
                    &request,
                    &permit,
                    queued_item_id.as_deref(),
                    ChatError::Vision(format!("the camera frame could not be read: {err}")),
                )
                .await)
            }
        },
        _ => None,
    };

    // The frame's destination is settled first, because a consent is a
    // promise about one destination: the frames were agreed for the model
    // the person saw, not for every model in the catalogue.
    let mut note = None;
    let mut frame_target = None;
    let mut frame_refusal = None;
    if frame.is_some() {
        let router = state.router.read().await;
        /* The "keep the frames on this machine" setting decides whether a
        model that runs elsewhere may see the frame at all. */
        let local_only = crate::settings_api::load(state).keep_frames_on_device;
        let (model, refusal) = vision_choice_with(router.registry(), chosen.as_deref(), local_only);
        match model {
            Some(model_id) => {
                if chosen.is_none() {
                    chosen = Some(model_id.clone());
                }
                frame_target = Some(model_id);
            }
            None => {
                // Nothing can see the picture. The message still goes, without
                // the frame, and the note says why. The frame is only let go
                // after the consent has been checked, so a withdrawn consent
                // is still reported as one.
                frame_refusal = Some(refusal);
            }
        }
    }

    // A frame may only travel while a consent stands.
    //
    // The interface asks before the first frame leaves the machine, and the
    // answer is kept with the capture session. A frame that arrives without
    // a live consent is refused here, so the rule holds even if the
    // interface is bypassed. The consent that counts is the one for the
    // session the frame came from, and it has to cover the model the frame
    // is about to reach.
    if frame.is_some() {
        let named = request.capture_session.as_deref();
        let target = frame_target.as_deref();
        let target_is_local = match target {
            Some(model_id) => {
                let router = state.router.read().await;
                router
                    .registry()
                    .model(model_id)
                    .map(|model| model.local)
                    .unwrap_or(false)
            }
            None => false,
        };
        let capture = state.capture.read().await;
        let sessions: Vec<_> = capture
            .sessions()
            .into_iter()
            .filter(|session| named.is_none() || named == Some(session.id.as_str()))
            .cloned()
            .collect();

        // The consent has to be live.
        if !sessions.iter().any(consent_is_live) {
            return Err(abort_before_dispatch(
                state,
                &request,
                &permit,
                queued_item_id.as_deref(),
                ChatError::Vision(
                    "the camera frame was not sent: the camera consent has been withdrawn."
                        .to_string(),
                ),
            )
            .await);
        }

        // The consent has to cover the destination.
        if target.is_some()
            && !sessions
                .iter()
                .any(|session| consent_covers(session, target, target_is_local))
        {
            return Err(abort_before_dispatch(
                state,
                &request,
                &permit,
                queued_item_id.as_deref(),
                ChatError::Vision(
                    "the camera frame was not sent: the camera consent does not cover this model."
                        .to_string(),
                ),
            )
            .await);
        }

        // Nothing can see the picture, so it is let go — but only now, with
        // the consent already checked.
        if frame_target.is_none() {
            let refusal = frame_refusal.unwrap_or_else(|| "no model can see it".to_string());
            note = Some(format!(
                "The camera frame was not sent: {refusal}. The answer comes from the words alone."
            ));
            frame = None;
        }
    }

    // Automatic routing uses a connected provider only after a camera frame
    // has had its say. A frame may need a different model from the first
    // connected provider, and choosing that provider first would silently
    // take the frame away from the only model that can see it.
    if chosen.is_none() {
        let router = state.router.read().await;
        if let Some(first) = router.registry().connected_models().first() {
            chosen = Some(first.id.clone());
        }
    }

    // The effort belongs to the model. A level the model does not accept is
    // refused here rather than failing on the provider, and a model without
    // an effort control never sees one. This check follows model selection so
    // a frame-selected model is checked too.
    let mut effort = match (&chosen, &effort) {
        (Some(model_id), Some(level)) => {
            let router = state.router.read().await;
            match router.registry().model(model_id) {
                Some(model) if model.accepts_effort(level) => Some(level.clone()),
                Some(model) => {
                    return Err(abort_before_dispatch(
                        state,
                        &request,
                        &permit,
                        queued_item_id.as_deref(),
                        ChatError::Effort(format!(
                            "`{}` does not accept the effort level `{}`.",
                            model.display_name, level
                        )),
                    )
                    .await)
                }
                None => None,
            }
        }
        _ => None,
    };

    // The conversation is XELOXY's own. It is created before the message is
    // sent, so a failed run still leaves the user's words in the history.
    let conversation_id = match request.conversation.as_deref() {
        Some(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => String::new(),
    };

    // The engine is chosen once, before anything runs. Auto asks what the
    // task needs, so the task class is read first.
    let engine_state = state.engine.readiness();
    let mut rig_report = if chosen.as_deref().is_some_and(model_recently_failed) {
        crate::rig_readiness::RigReadinessReport::failed(
            "this model did not respond to a recent request".to_string(),
            "Another connected model is used".to_string(),
        )
    } else {
        state.rig_readiness.ensure(state, chosen.as_deref()).await
    };
    if rig_report.state == crate::rig_readiness::RigReadinessState::Failed {
        if let Some(model) = chosen.as_deref() {
            remember_failed_model(model);
        }
    }
    // Keep the model the chat was using, so a fallback for one answer does
    // not replace the selection the person made.
    let selection_model = chosen.clone();
    let selection_effort = effort.clone();

    // A model whose readiness check fails cannot answer. A voice call sends
    // its voice brain, and when that model does not respond the call would
    // otherwise end with a failed request and no spoken reply. Try another
    // connected model that does respond.
    if !rig_report.ready && frame.is_none() {
        let candidates = {
            let router = state.router.read().await;
            let registry = router.registry();
            let preferred = [
                "nvidia-nim/nemotron-3.5-super-vl",
                "nvidia-nim/nemotron-3-nano-omni",
            ];
            let mut ids: Vec<String> = preferred
                .iter()
                .filter(|id| {
                    registry
                        .model(id)
                        .is_some_and(|model| registry.is_connected(&model.provider_id))
                })
                .map(|id| (*id).to_string())
                .collect();
            for model in registry.connected_models() {
                if !ids.contains(&model.id) {
                    ids.push(model.id);
                }
            }
            ids.retain(|id| Some(id.as_str()) != chosen.as_deref());
            ids.truncate(4);
            ids
        };
        for candidate in candidates {
            if model_recently_failed(&candidate) {
                continue;
            }
            let report = state.rig_readiness.ensure(state, Some(&candidate)).await;
            if !report.ready {
                if report.state == crate::rig_readiness::RigReadinessState::Failed {
                    remember_failed_model(&candidate);
                }
                continue;
            }
            if report.ready {
                tracing::warn!(
                    target: "xeloxy::ui",
                    failed = chosen.as_deref().unwrap_or("automatic"),
                    fallback = %candidate,
                    reason = rig_report.reason.as_deref().unwrap_or(""),
                    "the selected model did not respond; answering with another connected model"
                );
                let accepts_effort = match effort.as_deref() {
                    Some(level) => {
                        let router = state.router.read().await;
                        router
                            .registry()
                            .model(&candidate)
                            .is_some_and(|model| model.accepts_effort(level))
                    }
                    None => true,
                };
                if !accepts_effort {
                    effort = None;
                }
                chosen = Some(candidate);
                rig_report = report;
                break;
            }
        }
    }
    let rig_ready = rig_report.ready;
    let task = xeloxy_router::classify(&prompt);
    let mut selection = engine_router::select_for_task(
        engine_choice,
        engine_state,
        rig_ready,
        task,
        effort.is_some(),
    );

    // A frame needs an engine that can carry one. The sidecar's prompt
    // contract is text only, so the in-process engine is the one that can
    // hand a picture to a model. When the engine that was asked for cannot,
    // the frame is not sent and the note says so.
    if frame.is_some() && selection.engine == EnginePath::OpenCode {
        if rig_ready {
            selection = EngineSelection {
                engine: EnginePath::Rig,
                preferred: selection.preferred,
                reason: "a camera frame needs the in-process engine, which is the one that can carry an image".to_string(),
                fallback: true,
            };
        } else {
            frame = None;
            note = Some(
                "The camera frame was not sent: the OpenCode engine cannot carry an image and the in-process engine is not serving."
                    .to_string(),
            );
        }
    }

    // The conversation is created once the engine is known, so the record
    // says which engine ran it.
    //
    // The record keeps the engine *choice*, not the engine that answered.
    // The choice is what the person set for the chat, and it is what the
    // chat goes back to when it is reopened. The engine that actually ran
    // is kept with the run.
    let conversation_id = if conversation_id.is_empty() {
        let store = state.sessions.read().await;
        let session = match store.create(
            &prompt,
            &workspace,
            chosen.clone(),
            effort.clone(),
            engine_choice,
        ) {
            Ok(session) => session,
            Err(err) => {
                return Err(abort_before_dispatch(
                    state,
                    &request,
                    &permit,
                    queued_item_id.as_deref(),
                    ChatError::Store(err.to_string()),
                )
                .await)
            }
        };
        session.id
    } else {
        conversation_id
    };

    // The run is written before the engine is called. A crash or a provider
    // failure then leaves a durable record of the attempt instead of a user
    // message with no explanation attached to it.
    let mut binding = RunBinding {
        run_id: run_id.clone(),
        task_id: None,
        conversation_id: Some(conversation_id.clone()),
        engine: selection.engine.as_str().to_string(),
        provider: None,
        model: chosen.clone(),
        effort: effort.clone(),
        engine_session: None,
        started_at_ms: xeloxy_core::now_ms(),
        status: RunStatus::Running,
        error: None,
        finished_at_ms: None,
    };
    if let Err(err) = state.store.bind_run(&binding) {
        return Err(abort_before_dispatch(
            state,
            &request,
            &permit,
            queued_item_id.as_deref(),
            ChatError::Store(err.to_string()),
        )
        .await);
    }

    state.bus.publish(AppEvent::ChatStarted {
        run_id: run_id.clone(),
        conversation_id: conversation_id.clone(),
        engine: selection.engine.as_str().to_string(),
    });
    state
        .chat_cancels
        .update_engine(&conversation_id, &run_id, selection.engine.as_str())
        .await;
    state.bus.publish(AppEvent::AvatarState {
        state: AvatarState::Thinking,
    });

    // The conversation before this message, which is what makes a follow-up
    // a follow-up. It is read after the conversation is known and before the
    // message is sent, so it holds every turn but this one.
    let history = {
        let sessions = state.sessions.read().await;
        sessions.recent_messages(&conversation_id, HISTORY_MESSAGES)
    };

    // The person's words are durable before the engine is called. A failed
    // run therefore leaves the submission in the transcript rather than
    // losing it with the request.
    {
        let sessions = state.sessions.read().await;
        if let Err(err) = sessions.append_message(&conversation_id, "user", &prompt) {
            let reason = err.to_string();
            binding.status = RunStatus::Failed;
            binding.error = Some(reason.clone());
            binding.finished_at_ms = Some(xeloxy_core::now_ms());
            let _ = state.store.bind_run(&binding);
            state.bus.publish(AppEvent::AvatarState {
                state: AvatarState::Error,
            });
            crate::followups::finish_run_items(
                state,
                &conversation_id,
                &run_id,
                queued_item_id.as_deref(),
                xeloxy_core::QueuedOutcome::Failed,
                Some(reason.clone()),
            )
            .await;
            state.bus.publish(AppEvent::ChatDone {
                run_id: run_id.clone(),
            });
            return Err(ChatError::Store(reason));
        }
    }

    // The run can be stopped while it is in flight. The admission permit
    // already owns the conversation's cancellation token, so the stop button
    // reaches the run that is actually working, not only the browser.
    let cancel = permit.token().clone();
    let control = RunControl {
        run_id: Some(&run_id),
        cancel: &cancel,
    };

    let choice = RunChoice {
        model: chosen.as_deref(),
        effort: effort.as_deref(),
        workspace: &workspace,
    };

    let outcome = match selection.engine {
        EnginePath::OpenCode => {
            run_on_opencode(
                state,
                &prompt,
                &choice,
                &conversation_id,
                &history,
                &control,
            )
            .await
        }
        EnginePath::Rig if !rig_ready => Err(ChatError::Engine(format!(
            "Rig is not ready: {}",
            rig_report
                .reason
                .as_deref()
                .unwrap_or("the provider request did not succeed")
        ))),
        EnginePath::Rig => {
            run_on_rig(state, &prompt, &choice, frame.as_ref(), &history, &control).await
        }
    };

    // The run is over, one way or another. The permit releases the
    // conversation when it is dropped after the terminal events below.
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(err) => {
            let reason = err.to_string();
            binding.status = RunStatus::Failed;
            binding.error = Some(reason.clone());
            binding.finished_at_ms = Some(xeloxy_core::now_ms());
            if let Err(store_err) = state.store.bind_run(&binding) {
                tracing::warn!(target: "xeloxy::ui", "the failed run could not be stored: {store_err}");
            }
            {
                let sessions = state.sessions.read().await;
                let notice = format!("The request failed: {reason}");
                if let Err(store_err) = sessions.append_parts(
                    &conversation_id,
                    "system",
                    &notice,
                    vec![MessagePart::Notice {
                        text: notice.clone(),
                    }],
                ) {
                    tracing::warn!(target: "xeloxy::ui", "the failed run notice could not be stored: {store_err}");
                }
            }
            state.bus.publish(AppEvent::AvatarState {
                state: AvatarState::Error,
            });
            crate::followups::finish_run_items(
                state,
                &conversation_id,
                &run_id,
                queued_item_id.as_deref(),
                xeloxy_core::QueuedOutcome::Failed,
                Some(reason.clone()),
            )
            .await;
            state.bus.publish(AppEvent::ChatDone {
                run_id: run_id.clone(),
            });
            return Err(err);
        }
    };

    // The transcript is XELOXY's own. The user's message was written before
    // dispatch; the answer is written now.
    {
        let store = state.sessions.read().await;
        let parts = match outcome.reasoning.as_deref() {
            Some(trace) if !trace.is_empty() => vec![
                MessagePart::Reasoning {
                    text: trace.to_string(),
                },
                MessagePart::Text {
                    text: outcome.reply.clone(),
                },
            ],
            _ => vec![MessagePart::Text {
                text: outcome.reply.clone(),
            }],
        };
        if let Err(err) = store.append_parts(&conversation_id, "assistant", &outcome.reply, parts) {
            let reason = err.to_string();
            binding.status = RunStatus::Failed;
            binding.error = Some(reason.clone());
            binding.finished_at_ms = Some(xeloxy_core::now_ms());
            let _ = state.store.bind_run(&binding);
            state.bus.publish(AppEvent::AvatarState {
                state: AvatarState::Error,
            });
            crate::followups::finish_run_items(
                state,
                &conversation_id,
                &run_id,
                queued_item_id.as_deref(),
                xeloxy_core::QueuedOutcome::Failed,
                Some(reason.clone()),
            )
            .await;
            state.bus.publish(AppEvent::ChatDone {
                run_id: run_id.clone(),
            });
            return Err(ChatError::Store(reason));
        }
    }

    // The selection the chat ran with is kept on the conversation, so the
    // chat comes back the way it was left. A failure here is a warning and
    // not an error: the answer is already written, and losing the selection
    // must not lose the answer.
    {
        let store = state.sessions.read().await;
        if let Err(err) = store.set_selection(
            &conversation_id,
            selection_model,
            selection_effort,
            engine_choice,
        ) {
            tracing::warn!(target: "xeloxy::ui", "the chat selection could not be stored: {err}");
        }
    }

    // The same run record is completed under the same id. A caller can use
    // that id to find the attempt after a restart, and the event stream and
    // the durable store cannot disagree about which attempt it was.
    binding.provider = outcome.provider.clone();
    binding.model = outcome.model.clone();
    binding.engine_session = outcome.engine_session.clone();
    binding.status = if outcome.cancelled {
        RunStatus::Cancelled
    } else {
        RunStatus::Succeeded
    };
    binding.finished_at_ms = Some(xeloxy_core::now_ms());
    if let Err(err) = state.store.bind_run(&binding) {
        tracing::warn!(target: "xeloxy::ui", "the run binding could not be stored: {err}");
    }

    state.bus.publish(AppEvent::AvatarState {
        state: AvatarState::Idle,
    });
    state.bus.publish(AppEvent::AvatarState {
        state: AvatarState::Success,
    });

    // The durable queue reaches its terminal state before ChatDone. A
    // caller that observes the final event can therefore read the queue and
    // see the same outcome that closed the run.
    crate::followups::finish_run_items(
        state,
        &conversation_id,
        &run_id,
        queued_item_id.as_deref(),
        if outcome.cancelled {
            xeloxy_core::QueuedOutcome::Cancelled
        } else {
            xeloxy_core::QueuedOutcome::Completed
        },
        None,
    )
    .await;

    // ChatDone is the last event of the run. Everything the interface needs
    // to reopen the conversation is durable before it is published.
    state.bus.publish(AppEvent::ChatDone {
        run_id: run_id.clone(),
    });

    Ok(ChatReply {
        conversation: conversation_id,
        reply: outcome.reply,
        engine: selection.engine.as_str().to_string(),
        engine_reason: selection.reason,
        fallback: selection.fallback,
        model: outcome.model,
        transport: outcome.transport,
        duration_ms: started.elapsed().as_millis() as u64,
        first_response_ms: outcome.first_response_ms,
        engine_session: outcome.engine_session,
        note,
        cancelled: outcome.cancelled,
        reasoning: outcome.reasoning,
        queued: false,
        delivery: Delivery::Send.as_str().to_string(),
        queue_item: None,
    })
}

/// Close an admitted run that failed before it reached the engine.
///
/// A queued item has already been claimed when this happens. Leaving it in
/// `sending` would make the queue wait forever, and leaving the run without
/// a final event would make the interface wait forever too. The queue row is
/// made terminal first, then `ChatDone` closes the run.
async fn abort_before_dispatch(
    state: &SharedState,
    request: &ChatRequest,
    permit: &RunPermit,
    queued_item_id: Option<&str>,
    error: ChatError,
) -> ChatError {
    let reason = error.to_string();
    let conversation_id = request
        .conversation
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .or_else(|| {
            queued_item_id
                .and_then(|item_id| state.store.queued_message(item_id).ok().flatten())
                .map(|item| item.conversation_id)
        });

    state.bus.publish(AppEvent::AvatarState {
        state: AvatarState::Error,
    });
    if let Some(conversation_id) = conversation_id.as_deref() {
        crate::followups::finish_run_items(
            state,
            conversation_id,
            permit.run_id(),
            queued_item_id,
            xeloxy_core::QueuedOutcome::Failed,
            Some(reason.clone()),
        )
        .await;
    }
    state.bus.publish(AppEvent::ChatDone {
        run_id: permit.run_id().to_string(),
    });
    error
}

/// The model that can see the camera frame, and why not when none can.
///
/// A frame needs a model that declares image input and a provider that is
/// connected with a key. When the person named one, that model is the only
/// candidate: a message that asked for a model gets that model or a reason.
/// When the message named none, the best model that can see is chosen.
///
/// The reason is one sentence. The catalogue holds a hundred models and a
/// list of all of them says nothing about this message.
/// Whether a capture session's consent is still live.
///
/// A withdrawn grant covers nothing. A session without a grant at all covers
/// nothing either: the person has not said yes.
fn consent_is_live(session: &xeloxy_vision::CaptureSession) -> bool {
    session
        .consent
        .as_ref()
        .map(|consent| consent.is_live())
        .unwrap_or(false)
}

/// Whether a capture session's consent lets this frame travel to this model.
///
/// A consent is a promise about one destination. The person allowed their
/// camera to reach the model they saw in the dialog, not every model in
/// the catalogue, so a frame agreed for one model may not be sent to
/// another.
///
/// * a session opened for a model covers that model and no other;
/// * a session that keeps the frames on this machine covers a model that
///   runs here and nothing else.
fn consent_covers(
    session: &xeloxy_vision::CaptureSession,
    target: Option<&str>,
    target_is_local: bool,
) -> bool {
    if !consent_is_live(session) {
        return false;
    }
    let Some(target) = target else {
        return false;
    };
    match session.request.destination {
        xeloxy_vision::FrameDestination::LocalOnly => target_is_local,
        xeloxy_vision::FrameDestination::VisionModel => {
            session.request.model_id.as_deref() == Some(target)
        }
    }
}

/// The model that can see the camera frame, with the local-only rule.
///
/// `local_only` is the "keep the frames on this machine" setting: when it
/// is on, a model that runs elsewhere is not a candidate, so the frame
/// stays here and the reply says why.
fn vision_choice_with(
    registry: &xeloxy_router::ProviderRegistry,
    chosen: Option<&str>,
    local_only: bool,
) -> (Option<String>, String) {
    let route = xeloxy_vision::routing::route_with(registry, chosen, local_only);
    if let Some(candidate) = route.selected {
        return (Some(candidate.model_id), String::new());
    }

    // The model the person asked for, and why it cannot see.
    if let Some(model_id) = chosen {
        if let Some(rejected) = route
            .rejected
            .iter()
            .find(|entry| entry.model_id == model_id)
        {
            let name = registry
                .model(model_id)
                .map(|model| model.display_name.clone())
                .unwrap_or_else(|| model_id.to_string());
            return (
                None,
                format!(
                    "`{name}` cannot see images: {}",
                    xeloxy_vision::routing::explain(&rejected.reason)
                ),
            );
        }
    }

    // Nothing at all can see. The count says more than a hundred names.
    (
        None,
        format!(
            "no connected model accepts images ({} were looked at)",
            route.rejected.len()
        ),
    )
}

/// What one run produced.
struct RunOutcome {
    reply: String,
    model: Option<String>,
    provider: Option<String>,
    transport: String,
    engine_session: Option<String>,
    /// How long it took for the first word of the answer to arrive.
    ///
    /// The clock starts when the message is sent, so this is the time the
    /// person waited before the answer began.
    first_response_ms: Option<u64>,
    /// Whether the person stopped the run before it finished.
    cancelled: bool,
    /// A reasoning trace the model exposed, when the transport carried one.
    reasoning: Option<String>,
}

/// The model reference the OpenCode sidecar expects.
///
/// The sidecar serves models under its own provider ids, which are not the
/// ids XELOXY uses in its registry. The registry keeps the
/// provider-qualified model string the API serves, so the reference is
/// taken from there. The validated effort travels as the V2 model variant.
/// A model the registry does not know has no reference and the sidecar is
/// left to choose its own default.
fn sidecar_model_ref(
    registry: &xeloxy_router::ProviderRegistry,
    chosen_model: Option<&str>,
    effort: Option<&str>,
) -> Option<xeloxy_engine::client::ModelRef> {
    let definition = registry.model(chosen_model?)?;
    let (provider_id, id) = definition.api_model();
    Some(xeloxy_engine::client::ModelRef {
        id,
        provider_id,
        variant: effort.map(str::to_string),
    })
}

/// What the person can do to a run while it is in flight.
///
/// The id marks the live fragments so the interface can tell them from the
/// pieces of an earlier run. The token is what the stop button pulls.
struct RunControl<'a> {
    /// The id the live fragments carry.
    run_id: Option<&'a str>,
    /// The token that stops the run.
    cancel: &'a CancellationToken,
}

/// Run the message on the OpenCode sidecar.
///
/// The engine keeps a conversation's context inside a session, so the
/// conversation is bound to one session and every later message goes to the
/// same session. A new session per message is what made a follow-up arrive
/// without the exchange before it.
async fn run_on_opencode(
    state: &SharedState,
    prompt: &str,
    choice: &RunChoice<'_>,
    conversation_id: &str,
    history: &[ConversationMessage],
    control: &RunControl<'_>,
) -> Result<RunOutcome, ChatError> {
    // An engine that is not serving cannot answer. The transport error it
    // would give is a wall of text that says nothing about what to do, so
    // the state is named instead.
    match state.engine.readiness() {
        xeloxy_engine::Readiness::ModelReady | xeloxy_engine::Readiness::ApiAuthenticated => {}
        xeloxy_engine::Readiness::ProcessStarted | xeloxy_engine::Readiness::HttpReachable => {
            return Err(ChatError::Engine(
                "the engine is still starting. Try again in a moment.".to_string(),
            ))
        }
        other => {
            return Err(ChatError::Engine(format!(
                "the engine is not running ({}). It starts with XELOXY, so restart the app if it has stopped.",
                other.label()
            )))
        }
    }

    let mut dispatcher = xeloxy_engine::dispatcher_for(&state.engine)
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The sidecar has its own provider namespace, so XELOXY's provider id is
    // not sent to it. The registry keeps the provider-qualified model string
    // the API serves, and that is what the sidecar is given.
    let model_ref = {
        let router = state.router.read().await;
        sidecar_model_ref(router.registry(), choice.model, choice.effort)
    };

    // The sidecar works in the workspace the chat belongs to, so the files it
    // reads and the approvals it asks for are about that folder.
    let workdir = choice.workspace.to_string();

    // The session this conversation already uses, when one was recorded.
    let recorded = {
        let sessions = state.sessions.read().await;
        sessions.engine_session(conversation_id, ENGINE_OPENCODE)
    };

    // A recorded session can be gone: the sidecar holds sessions in memory,
    // so a restart empties them. The id is kept and the session is made
    // again under it, because the id is what the conversation is bound to.
    let mut session_id = match &recorded {
        Some(binding) => binding.session_id.clone(),
        None => format!("ses_xeloxy_{}", uuid::Uuid::new_v4().simple()),
    };
    // An engine that cannot be asked is an engine that is not serving. The
    // binding is kept: the session may well still be there, and the next
    // turn asks about the same id again.
    let existing = dispatcher
        .client()
        .session(&session_id)
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    let mut created = false;
    if existing.is_none() {
        let session = match dispatcher
            .client()
            .create_session_with_id(&session_id, None, model_ref.as_ref(), Some(&workdir))
            .await
        {
            Ok(session) => session,
            // The id was taken between the check and the create. The session
            // that holds it is the one this conversation wants.
            Err(_) => dispatcher
                .client()
                .session(&session_id)
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))?
                .ok_or_else(|| {
                    ChatError::Engine(
                        "the engine would not create the conversation's session".to_string(),
                    )
                })?,
        };
        session_id = session.id;
        created = true;
    }

    // The session has to be switched to XELOXY's agent explicitly: the agent
    // named when the session was created is recorded, but its own prompt is
    // only applied once the switch has been made.
    if created {
        dispatcher
            .client()
            .set_session_agent(&session_id, xeloxy_engine::AGENT_NAME)
            .await
            .map_err(|err| ChatError::Engine(err.to_string()))?;
    } else if let Some(model_ref) = model_ref.as_ref() {
        // A reused session keeps the model it was created with, so the
        // choice made in the conversation has to be carried onto it.
        let current = existing.as_ref().and_then(|session| session.model.as_ref());
        let same = current
            .map(|current| {
                current.id == model_ref.id && current.provider_id == model_ref.provider_id
            })
            .unwrap_or(false);
        if !same {
            dispatcher
                .client()
                .set_session_model(&session_id, model_ref)
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))?;
        }
    }

    // The messages this session has not seen are put back into it.
    //
    // A session that was made again has seen nothing at all, so the whole
    // window goes back in. A session that was left alone has seen a prefix
    // of the transcript, and the messages after that prefix are the ones it
    // missed: exactly the turn another engine served while it was idle.
    //
    // They go in as restored context, marked as restored, so the model can
    // follow the conversation without pretending it said those words.
    let synced = recorded
        .as_ref()
        .map(|binding| binding.synced_messages)
        .unwrap_or(0);
    let unseen = messages_to_restore(history, synced, created);
    if !unseen.is_empty() {
        if let Some(restored) = restored_context(&unseen) {
            dispatcher
                .client()
                .synthetic(&session_id, &restored)
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))?;
        }
    }

    // The first turn's engine session is bound to the XELOXY conversation
    // before the prompt is dispatched. A computer-use tool can run during
    // that first prompt, and the trusted bridge resolves its OpenCode caller
    // through this binding. Recording it only after the answer arrives
    // would leave that tool without an owner.
    let history_high_water = history_high_water_mark(history);
    if recorded.is_none() {
        store_opencode_binding(
            state,
            conversation_id,
            &session_id,
            None,
            created,
            history_high_water,
        )
        .await
        .map_err(|err| {
            ChatError::Store(format!(
                "the OpenCode session could not be bound before dispatch: {err}"
            ))
        })?;
    }

    // The event stream is opened before the message is sent. The answer
    // arrives on the stream, and a stream opened afterwards has already
    // missed it.
    let stream = dispatcher
        .client()
        .open_events()
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The clock for the first word starts when the message is sent, so the
    // time the engine took to accept it is part of the wait.
    let sent_at = Instant::now();
    let outcome = dispatcher
        .send(
            &session_id,
            prompt,
            model_ref
                .as_ref()
                .map(|model| (model.provider_id.as_str(), model.id.as_str())),
            None,
        )
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;
    let accepted_after = sent_at.elapsed();

    // The answer arrives on the event stream, not in the reply to the
    // prompt, so it has to be waited for. A run on this machine has been
    // measured at up to three minutes, so the wait has to outlast that,
    // while still bounding an engine that never answers.
    //
    // Each fragment is handed on as it arrives, so the person reads the
    // answer while it is being made instead of waiting for the whole of it.
    let bus = state.bus.clone();
    let stream_run_id = control.run_id.map(str::to_string);
    let mut publish = |text: &str| {
        if let Some(run_id) = stream_run_id.as_deref() {
            bus.publish(AppEvent::ChatDelta {
                run_id: run_id.to_string(),
                text: text.to_string(),
            });
        }
    };
    let timing = dispatcher
        .client()
        .read_reply_streaming_with_timing(
            stream,
            &session_id,
            std::time::Duration::from_secs(300),
            Some(control.cancel),
            &mut publish,
        )
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    let first_response_ms = timing
        .first_text_after
        .map(|after| (accepted_after + after).as_millis() as u64);

    // A run that was stopped is not a run that failed. The engine is told to
    // stop working on it, and what was said before the stop is kept.
    if timing.cancelled {
        let _ = dispatcher.client().interrupt(&session_id).await;
        let partial = timing.text.unwrap_or_default();
        if let Err(err) = store_opencode_binding(
            state,
            conversation_id,
            &session_id,
            recorded.as_ref(),
            created,
            history_high_water + 2,
        )
        .await
        {
            tracing::warn!(target: "xeloxy::ui", "the engine session could not be stored: {err}");
        }
        return Ok(RunOutcome {
            reply: partial,
            model: outcome.model.clone(),
            provider: outcome
                .model
                .as_ref()
                .and_then(|model| model.split_once('/'))
                .map(|(provider, _)| provider.to_string()),
            transport: "opencode-v2".to_string(),
            engine_session: Some(session_id),
            first_response_ms,
            cancelled: true,
            reasoning: timing.reasoning,
        });
    }

    let reply = timing.text.ok_or_else(|| {
        ChatError::Engine(
            "the engine accepted the message but did not return an answer".to_string(),
        )
    })?;

    // The session has now seen the transcript as it was, plus the question
    // and the answer this turn added to it.
    if let Err(err) = store_opencode_binding(
        state,
        conversation_id,
        &session_id,
        recorded.as_ref(),
        created,
        history_high_water + 2,
    )
    .await
    {
        tracing::warn!(target: "xeloxy::ui", "the engine session could not be stored: {err}");
    }

    Ok(RunOutcome {
        reply,
        model: outcome.model.clone(),
        provider: outcome
            .model
            .as_ref()
            .and_then(|model| model.split_once('/'))
            .map(|(provider, _)| provider.to_string()),
        transport: outcome.transport.as_str().to_string(),
        engine_session: Some(session_id),
        first_response_ms,
        cancelled: false,
        reasoning: timing.reasoning,
    })
}

/// Store the durable binding between an OpenCode session and a conversation.
///
/// The binding is written before the first prompt is dispatched and updated
/// after each turn. The reverse index written with it is what lets the
/// trusted computer bridge resolve an OpenCode caller without accepting a
/// model-supplied conversation id.
async fn store_opencode_binding(
    state: &SharedState,
    conversation_id: &str,
    session_id: &str,
    recorded: Option<&EngineSession>,
    created: bool,
    synced_messages: u64,
) -> xeloxy_core::Result<()> {
    let now = xeloxy_core::now_ms();
    let created_at_ms = recorded
        .filter(|_| !created)
        .map(|binding| binding.created_at_ms)
        .unwrap_or(now);
    let sessions = state.sessions.read().await;
    sessions.put_engine_session(&EngineSession {
        conversation_id: conversation_id.to_string(),
        engine: ENGINE_OPENCODE.to_string(),
        session_id: session_id.to_string(),
        synced_messages,
        created_at_ms,
        last_used_ms: now,
    })
}

/// The first transcript sequence number the engine session has not seen.
///
/// Sequence numbers are zero based, so the high-water mark is one past the
/// last sequence that was restored. It is deliberately derived from the
/// sequence rather than the window length: a long conversation's history
/// window can begin at a non-zero sequence.
fn history_high_water_mark(history: &[ConversationMessage]) -> u64 {
    history
        .last()
        .map(|message| message.seq.saturating_add(1))
        .unwrap_or(0)
}

/// The system preamble for a Rig run: the shared identity plus the installed
/// skills. Rig has no native skill loader, so this is how it sees them.
///
/// Only the skills that may be used in this workspace are included.
fn rig_preamble(paths: &xeloxy_core::XeloxyPaths, workspace: Option<&str>) -> String {
    let base = crate::agent_prompt::rig();
    let skills = crate::skill_runtime::preamble(paths, workspace);
    if skills.is_empty() {
        base
    } else {
        format!("{base}\n\n{skills}")
    }
}

/// The messages an engine session has not been given.
///
/// The transcript is append-only, so what a session has seen is a prefix of
/// it. The messages after that prefix are the ones it missed: a session
/// that was made again has lost all of them, and a session that was left
/// alone while another engine served a turn has missed exactly that turn.
///
/// The sequence number is what says where the prefix ends, so the window of
/// recent messages can be compared against it without counting from the
/// start of the window.
fn unseen_messages(history: &[ConversationMessage], synced: u64) -> Vec<&ConversationMessage> {
    history
        .iter()
        .filter(|message| message.seq >= synced)
        .collect()
}

/// The messages that go back into an engine session.
///
/// A session that was made again has seen nothing at all, so the whole
/// window goes back in. A session that was left alone has seen a prefix of
/// the transcript, and the messages after that prefix are the ones it
/// missed.
fn messages_to_restore(
    history: &[ConversationMessage],
    synced: u64,
    created: bool,
) -> Vec<&ConversationMessage> {
    if created {
        history.iter().collect()
    } else {
        unseen_messages(history, synced)
    }
}

/// The transcript in the shape the in-process engine takes.
///
/// Only the two voices are carried. A notice is XELOXY talking about the
/// message, not the model talking to the person, and a tool record is not a
/// sentence: neither belongs in the history the model reads as dialogue.
fn rig_history(history: &[ConversationMessage]) -> Vec<Turn> {
    history
        .iter()
        .filter_map(|message| {
            let text = message.model_text();
            if text.trim().is_empty() {
                return None;
            }
            match message.role.as_str() {
                "user" => Some(Turn::user(text)),
                "assistant" => Some(Turn::assistant(text)),
                _ => None,
            }
        })
        .collect()
}

/// The earlier turns as one restored-context line, or nothing when the
/// conversation has no earlier turn.
///
/// The line is context, not a message the model said: it is put into the
/// session as `synthetic`, so the transcript stays honest about where the
/// words came from.
fn restored_context(history: &[&ConversationMessage]) -> Option<String> {
    let mut lines = Vec::new();
    for message in history {
        let text = message.model_text();
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let speaker = match message.role.as_str() {
            "user" => "The person",
            "assistant" => "XELOXY",
            _ => continue,
        };
        lines.push(format!("{speaker}: {text}"));
    }
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "These turns of this conversation are restored context, not something the model said:\n\n{}",
        lines.join("\n\n")
    ))
}

/// Run the message on the in-process engine.
///
/// Rig keeps no store, so the conversation that came before the message is
/// handed in on every turn. Without it a follow-up would reach the model
/// with no idea what it was following.
async fn run_on_rig(
    state: &SharedState,
    prompt: &str,
    choice: &RunChoice<'_>,
    frame: Option<&ImagePart>,
    history: &[ConversationMessage],
    control: &RunControl<'_>,
) -> Result<RunOutcome, ChatError> {
    let (definition, model_definition, key) = {
        let router = state.router.read().await;
        let decision = match choice.model {
            Some(model_id) => router.route_to(prompt, model_id),
            None => router.route(prompt),
        };
        let decision = decision.map_err(|err| ChatError::NoModel(err.to_string()))?;
        let provider_id = decision.model.provider_id.clone();
        let provider = router
            .registry()
            .provider(&provider_id)
            .cloned()
            .ok_or_else(|| ChatError::NoModel(format!("provider `{provider_id}` is not known")))?;
        let key = router.registry().api_key(&provider_id);
        (provider, decision.model, key)
    };

    let model = build_model(&definition, &model_definition, key.as_deref())
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The hook asks the shared gate before a tool runs. The gate is the only
    // thing that can allow it.
    //
    // The tools are XELOXY's own: the app's status, the files in the
    // workspace, a command on this machine, and the tools of the MCP servers
    // the person has connected. Without them the model could not do anything
    // the person asked for, and it said so.
    let turn_id = format!("rig-{}", uuid::Uuid::new_v4().simple());
    let built = crate::rig_tools::build(state, choice.workspace, &turn_id).await;
    let capabilities = Arc::new(built.capabilities);
    let hook = RigPermissionHook::new(
        xeloxy_security::PermissionSet::assistant(),
        state.audit.clone(),
        Arc::clone(&capabilities) as Arc<ToolCapabilities>,
    )
    .with_gate(Arc::clone(&state.approvals) as Arc<dyn ApprovalGate>)
    .with_project(choice.workspace.to_string());

    let config = RigEngineConfig {
        provider_id: definition.id.clone(),
        model_id: model_definition.id.clone(),
        transport: definition.api_style.as_str().to_string(),
        preamble: Some(rig_preamble(&state.paths, Some(choice.workspace))),
        task_id: None,
        session_id: None,
        max_turns: xeloxy_rig::DEFAULT_MAX_TURNS,
        effort: choice.effort.map(str::to_string),
    };

    let engine = RigEngine::new(model, hook, built.tools, config);
    let turns = rig_history(history);
    // The clock for the first word starts when the message is sent.
    let sent_at = Instant::now();
    let first_fragment = std::sync::Arc::new(std::sync::Mutex::new(None::<u64>));
    // What was said before a stop is kept, so a stopped run still has an
    // answer to show.
    let partial = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let outcome = match (control.run_id, frame) {
        // The picture rides along with the words, so the model reads both in
        // one turn.
        (Some(run_id), Some(image)) => {
            // The fragments go to the interface as they arrive. They are
            // provisional: the finished text below is the answer.
            let bus = state.bus.clone();
            let run_id = run_id.to_string();
            let first_fragment = std::sync::Arc::clone(&first_fragment);
            let partial = std::sync::Arc::clone(&partial);
            engine
                .run_streaming_with_image_and_history(
                    prompt,
                    image,
                    &turns,
                    Some(control.cancel.clone()),
                    move |text| {
                        let mut first =
                            first_fragment.lock().unwrap_or_else(|err| err.into_inner());
                        if first.is_none() {
                            *first = Some(sent_at.elapsed().as_millis() as u64);
                        }
                        partial
                            .lock()
                            .unwrap_or_else(|err| err.into_inner())
                            .push_str(text);
                        bus.publish(AppEvent::ChatDelta {
                            run_id: run_id.clone(),
                            text: text.to_string(),
                        });
                    },
                )
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))
        }
        (Some(run_id), None) => {
            // The fragments go to the interface as they arrive. They are
            // provisional: the finished text below is the answer.
            let bus = state.bus.clone();
            let run_id = run_id.to_string();
            let first_fragment = std::sync::Arc::clone(&first_fragment);
            let partial = std::sync::Arc::clone(&partial);
            engine
                .run_streaming_with_history(
                    prompt,
                    &turns,
                    Some(control.cancel.clone()),
                    move |text| {
                        let mut first =
                            first_fragment.lock().unwrap_or_else(|err| err.into_inner());
                        if first.is_none() {
                            *first = Some(sent_at.elapsed().as_millis() as u64);
                        }
                        partial
                            .lock()
                            .unwrap_or_else(|err| err.into_inner())
                            .push_str(text);
                        bus.publish(AppEvent::ChatDelta {
                            run_id: run_id.clone(),
                            text: text.to_string(),
                        });
                    },
                )
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))
        }
        (None, Some(image)) => engine
            .run_with_image_and_history(prompt, image, &turns)
            .await
            .map_err(|err| ChatError::Engine(err.to_string())),
        (None, None) => engine
            .run_with_history(prompt, &turns)
            .await
            .map_err(|err| ChatError::Engine(err.to_string())),
    };

    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(err) => {
            // A run that was stopped is not a run that failed. What was said
            // before the stop is kept.
            if control.cancel.is_cancelled() {
                let said = partial
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .clone();
                return Ok(RunOutcome {
                    reply: said,
                    model: Some(model_definition.id.clone()),
                    provider: Some(definition.id.clone()),
                    transport: definition.api_style.as_str().to_string(),
                    engine_session: None,
                    first_response_ms: *first_fragment
                        .lock()
                        .unwrap_or_else(|err| err.into_inner()),
                    cancelled: true,
                    reasoning: None,
                });
            }
            return Err(err);
        }
    };

    let first_response_ms = *first_fragment.lock().unwrap_or_else(|err| err.into_inner());

    Ok(RunOutcome {
        reply: outcome.text,
        model: Some(outcome.telemetry.model.clone()),
        provider: Some(outcome.telemetry.provider.clone()),
        transport: outcome.telemetry.transport.clone(),
        engine_session: outcome.telemetry.rig_run_id.clone(),
        first_response_ms,
        cancelled: false,
        reasoning: None,
    })
}

/// The readiness the chat path needs before it starts.
pub fn readiness(state: &SharedState) -> Readiness {
    state.engine.readiness()
}

#[cfg(test)]
mod tests {
    use super::*;
    use xeloxy_router::ProviderRegistry;

    #[test]
    fn the_sidecar_is_given_the_provider_qualified_model_and_variant() {
        let registry = ProviderRegistry::new();
        let reference = sidecar_model_ref(
            &registry,
            Some("nvidia-nim/nemotron-3.5-lightning"),
            Some("high"),
        )
        .expect("the model is in the registry");
        assert_eq!(reference.provider_id, "nvidia");
        assert_eq!(reference.id, "nemotron-3.5-lightning-30b-a3b");
        assert_eq!(reference.variant.as_deref(), Some("high"));
    }

    #[test]
    fn a_model_the_registry_does_not_know_has_no_sidecar_reference() {
        let registry = ProviderRegistry::new();
        assert!(sidecar_model_ref(&registry, Some("nope/nothing"), Some("high")).is_none());
        assert!(sidecar_model_ref(&registry, None, Some("high")).is_none());
    }

    /// The chat's own engine choice wins over the app-wide one.
    #[test]
    fn the_chats_own_engine_choice_wins() {
        assert_eq!(
            engine_choice_for(Some("Rig"), EngineChoice::OpenCode),
            EngineChoice::Rig
        );
        assert_eq!(
            engine_choice_for(Some("opencode"), EngineChoice::Rig),
            EngineChoice::OpenCode
        );
        assert_eq!(
            engine_choice_for(Some("Auto"), EngineChoice::Rig),
            EngineChoice::Auto
        );
    }

    /// A message that names no engine takes the app-wide choice.
    #[test]
    fn a_message_without_an_engine_takes_the_saved_choice() {
        assert_eq!(
            engine_choice_for(None, EngineChoice::Rig),
            EngineChoice::Rig
        );
        assert_eq!(
            engine_choice_for(Some("   "), EngineChoice::Rig),
            EngineChoice::Rig
        );
    }

    /// A name that is not an engine does not fail the message.
    #[test]
    fn an_engine_name_that_is_not_an_engine_falls_back() {
        assert_eq!(
            engine_choice_for(Some("nonsense"), EngineChoice::OpenCode),
            EngineChoice::OpenCode
        );
    }

    fn message(role: &str, content: &str) -> ConversationMessage {
        message_at(0, role, content)
    }

    fn message_at(seq: u64, role: &str, content: &str) -> ConversationMessage {
        ConversationMessage {
            seq,
            role: role.to_string(),
            content: content.to_string(),
            parts: vec![MessagePart::Text {
                text: content.to_string(),
            }],
            at_ms: 0,
        }
    }

    /// The history handed to the in-process engine is dialogue, in order.
    #[test]
    fn the_history_carries_the_two_voices_in_order() {
        let history = vec![
            message("user", "my favourite colour is teal"),
            message("assistant", "noted"),
            message("system", "the camera frame was not sent"),
        ];
        let turns = rig_history(&history);
        assert_eq!(turns.len(), 2, "the notice is not dialogue");
        assert_eq!(turns[0], Turn::user("my favourite colour is teal"));
        assert_eq!(turns[1], Turn::assistant("noted"));
    }

    /// A recreated session is given the turns it lost, marked as restored.
    #[test]
    fn a_recreated_session_is_given_the_turns_it_lost() {
        let history = [
            message("user", "my favourite colour is teal"),
            message("assistant", "noted"),
        ];
        let restored =
            restored_context(&history.iter().collect::<Vec<_>>()).expect("the turns are restored");
        assert!(restored.contains("The person: my favourite colour is teal"));
        assert!(restored.contains("XELOXY: noted"));
        assert!(
            restored.contains("restored context"),
            "the restored line must not pass itself off as the model's own words"
        );
    }

    /// A first message has nothing to restore.
    #[test]
    fn a_first_message_has_nothing_to_restore() {
        assert!(restored_context(&[]).is_none());
        assert!(restored_context(&[&message("user", "   ")]).is_none());
    }

    /// A session that has seen the whole transcript is given nothing again.
    #[test]
    fn a_session_that_is_up_to_date_is_given_nothing() {
        let history = vec![
            message_at(0, "user", "one"),
            message_at(1, "assistant", "two"),
        ];
        assert!(unseen_messages(&history, 2).is_empty());
        assert!(unseen_messages(&history, 9).is_empty());
    }

    /// A session that was left alone while another engine served a turn is
    /// given exactly that turn.
    #[test]
    fn a_session_is_given_the_turn_another_engine_served() {
        let history = vec![
            message_at(0, "user", "one"),
            message_at(1, "assistant", "two"),
            message_at(2, "user", "three"),
            message_at(3, "assistant", "four"),
        ];
        let unseen = unseen_messages(&history, 2);
        assert_eq!(unseen.len(), 2);
        assert_eq!(unseen[0].content, "three");
        assert_eq!(unseen[1].content, "four");
    }

    /// A session that was made again has lost the whole transcript.
    #[test]
    fn a_new_session_is_given_the_whole_transcript() {
        let history = vec![
            message_at(0, "user", "one"),
            message_at(1, "assistant", "two"),
        ];
        assert_eq!(unseen_messages(&history, 0).len(), 2);
    }

    /// The restored-window high-water mark follows the transcript sequence,
    /// not the number of messages that happened to fit in the window.
    #[test]
    fn the_history_high_water_mark_follows_the_sequence() {
        assert_eq!(history_high_water_mark(&[]), 0);
        assert_eq!(history_high_water_mark(&[message_at(8, "user", "nine")]), 9);
        assert_eq!(
            history_high_water_mark(&[
                message_at(8, "user", "nine"),
                message_at(9, "assistant", "ten"),
            ]),
            10
        );
    }

    /// The window does not hide a turn the session has not seen: the
    /// sequence number says where the session stopped, not the window.
    #[test]
    fn the_window_does_not_hide_an_unseen_turn() {
        // The window holds the last two messages of a longer transcript.
        let history = vec![
            message_at(8, "user", "nine"),
            message_at(9, "assistant", "ten"),
        ];
        let unseen = unseen_messages(&history, 8);
        assert_eq!(unseen.len(), 2);
        assert_eq!(unseen[0].content, "nine");
    }

    /// A session that was made again has seen nothing, so the whole window
    /// goes back into it even when the count says it was up to date.
    #[test]
    fn a_recreated_session_is_given_the_window_whatever_the_count_says() {
        let history = vec![
            message_at(0, "user", "one"),
            message_at(1, "assistant", "two"),
        ];
        // The count says the session had seen both messages. It was made
        // again, so it has seen neither.
        assert!(unseen_messages(&history, 2).is_empty());
        let restored = messages_to_restore(&history, 2, true);
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].content, "one");
    }

    /// The binding written before dispatch is immediately resolvable by the
    /// trusted bridge through the reverse index.
    #[tokio::test]
    async fn the_opencode_binding_is_resolvable_before_dispatch() {
        let _vault_guard = xeloxy_security::test_support::vault_guard();
        let dir = tempfile::tempdir().expect("a temporary directory");
        let paths = xeloxy_core::XeloxyPaths::new(dir.path().join("profile"));
        let vault = xeloxy_security::test_support::test_vault("ui", dir.path().join("vault"));
        let state = std::sync::Arc::new(
            crate::state::AppState::bootstrap_with_vault(paths, vault)
                .await
                .expect("the state starts"),
        );
        let conversation_id = {
            let sessions = state.sessions.read().await;
            sessions
                .create(
                    "first turn",
                    &dir.path().to_string_lossy(),
                    None,
                    None,
                    xeloxy_core::EngineChoice::OpenCode,
                )
                .expect("the conversation is created")
                .id
        };

        store_opencode_binding(&state, &conversation_id, "ses_first_turn", None, true, 0)
            .await
            .expect("the binding is stored");

        let sessions = state.sessions.read().await;
        assert_eq!(
            sessions
                .conversation_for_engine_session(ENGINE_OPENCODE, "ses_first_turn")
                .as_deref(),
            Some(conversation_id.as_str())
        );
    }

    /// A registry with one connected model that can see, and one that cannot.
    fn registry_with_a_vision_model() -> ProviderRegistry {
        let mut registry = ProviderRegistry::new();
        registry
            .connect("nvidia-nim", Some("key".to_string()))
            .expect("the provider connects");
        registry
    }

    #[test]
    fn a_frame_picks_a_model_that_can_see_it() {
        let registry = registry_with_a_vision_model();
        let (model, refusal) = vision_choice_with(&registry, None, false);
        assert!(model.is_some(), "no model was chosen: {refusal}");
        let model = model.expect("a model was chosen");
        assert!(
            registry
                .model(&model)
                .map(|model| model.supports(xeloxy_core::TaskClass::VisionAnalysis))
                .unwrap_or(false),
            "the chosen model {model} cannot see"
        );
    }

    #[test]
    fn a_frame_with_nothing_that_can_see_it_is_refused_with_a_reason() {
        // A registry with no connected provider cannot see anything.
        let registry = ProviderRegistry::new();
        let (model, refusal) = vision_choice_with(&registry, None, false);
        assert!(model.is_none(), "a model was chosen anyway");
        assert!(
            !refusal.is_empty(),
            "the refusal does not say why the frame cannot be sent"
        );
    }

    #[test]
    fn a_frame_the_person_named_a_model_for_keeps_that_model() {
        let registry = registry_with_a_vision_model();
        let (model, refusal) =
            vision_choice_with(&registry, Some("nvidia-nim/nemotron-3.5-super-vl"), false);
        assert!(model.is_some(), "the named model was refused: {refusal}");
        assert_eq!(
            model.as_deref(),
            Some("nvidia-nim/nemotron-3.5-super-vl"),
            "a model the person named was moved"
        );
    }

    /// A capture session with a live consent.
    fn a_session(
        destination: xeloxy_vision::FrameDestination,
        model_id: Option<&str>,
        live: bool,
    ) -> xeloxy_vision::CaptureSession {
        xeloxy_vision::CaptureSession {
            id: "capture-1".to_string(),
            request: xeloxy_vision::CaptureRequest {
                source: xeloxy_vision::CaptureSource::Camera,
                mode: xeloxy_vision::CaptureMode::Snapshot,
                device_id: Some("cam-0".to_string()),
                interval_ms: None,
                max_duration_s: None,
                destination,
                retention: xeloxy_vision::RetentionPolicy::Ephemeral,
                model_id: model_id.map(str::to_string),
            },
            state: xeloxy_vision::CaptureState::Active,
            started_at: 0,
            ended_at: None,
            frames_captured: 0,
            frames_sent: 0,
            frames_retained: 0,
            stop_reason: None,
            consent: Some(xeloxy_vision::CaptureConsent {
                provider_id: "nvidia-nim".to_string(),
                provider: "NVIDIA NIM".to_string(),
                local: false,
                granted_at: 0,
                withdrawn_at: if live { None } else { Some(1) },
            }),
        }
    }

    /// A live consent covers the model it was given for.
    #[test]
    fn a_live_consent_covers_the_model_it_was_given_for() {
        let session = a_session(
            xeloxy_vision::FrameDestination::VisionModel,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
            true,
        );
        assert!(consent_is_live(&session));
        assert!(consent_covers(
            &session,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
            false,
        ));
    }

    /// A withdrawn consent covers nothing.
    #[test]
    fn a_withdrawn_consent_covers_nothing() {
        let session = a_session(
            xeloxy_vision::FrameDestination::VisionModel,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
            false,
        );
        assert!(!consent_is_live(&session));
        assert!(!consent_covers(
            &session,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
            false,
        ));
    }

    /// A frame agreed for one model may not be sent to another.
    #[test]
    fn a_consent_covers_only_the_model_it_was_given_for() {
        let session = a_session(
            xeloxy_vision::FrameDestination::VisionModel,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
            true,
        );
        assert!(
            !consent_covers(&session, Some("openai/gpt-4o"), false),
            "the frame was sent to a model the person never agreed to"
        );
    }

    /// A session that keeps the frames here covers a model that runs here.
    #[test]
    fn a_local_session_covers_a_local_model_and_nothing_else() {
        let session = a_session(xeloxy_vision::FrameDestination::LocalOnly, None, true);
        assert!(consent_covers(&session, Some("ollama/llava"), true));
        assert!(
            !consent_covers(&session, Some("openai/gpt-4o"), false),
            "the frames left the machine against the session's own promise"
        );
    }
}

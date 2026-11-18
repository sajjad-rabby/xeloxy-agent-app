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
use xeloxy_core::{AppEvent, AvatarState, EngineChoice, ImagePart, RoutingMode};
use xeloxy_engine::Readiness;
use xeloxy_rig::{build_model, RigEngine, RigEngineConfig, RigPermissionHook, ToolCapabilities};
use xeloxy_security::{ApprovalGate, PermissionSet};
use xeloxy_tasks::RunBinding;

use crate::engine_router::{self, EngineSelection};
use crate::readiness::EnginePath;
use crate::state::SharedState;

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

/// Run one message.
pub async fn handle(state: &SharedState, request: ChatRequest) -> Result<ChatReply, ChatError> {
    let prompt = request.message.trim().to_string();
    if prompt.is_empty() {
        return Err(ChatError::Empty);
    }

    let started = Instant::now();

    // The message's own choice wins, then the saved manual choice, then
    // automatic routing.
    let (saved_model, saved_effort, engine_choice, routing_mode) = {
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

    let chosen = request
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

    // The effort belongs to the model. A level the model does not accept is
    // refused here rather than failing on the provider, and a model without
    // an effort control never sees one.
    let effort = match (&chosen, &effort) {
        (Some(model_id), Some(level)) => {
            let router = state.router.read().await;
            match router.registry().model(model_id) {
                Some(model) if model.accepts_effort(level) => Some(level.clone()),
                Some(model) => {
                    return Err(ChatError::Effort(format!(
                        "`{}` does not accept the effort level `{}`.",
                        model.display_name, level
                    )))
                }
                None => None,
            }
        }
        _ => None,
    };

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
                return Err(ChatError::Vision(format!(
                    "the camera frame could not be read: {err}"
                )))
            }
        },
        _ => None,
    };

    // A frame may only travel while a consent stands.
    //
    // The interface asks before the first frame leaves the machine, and the
    // answer is kept with the capture session. A frame that arrives without
    // a live consent is refused here, so the rule holds even if the
    // interface is bypassed.
    if frame.is_some() {
        let capture = state.capture.read().await;
        let allowed = capture.sessions().iter().any(|session| {
            session
                .consent
                .as_ref()
                .map(|c| c.is_live())
                .unwrap_or(false)
        });
        if !allowed {
            return Err(ChatError::Vision(
                "the camera frame was not sent: the camera consent has been withdrawn.".to_string(),
            ));
        }
    }

    let mut note = None;
    let mut chosen = chosen;
    if frame.is_some() {
        let router = state.router.read().await;
        /* The "keep the frames on this machine" setting decides whether a
        model that runs elsewhere may see the frame at all. */
        let local_only = crate::settings_api::load(state).keep_frames_on_device;
        let (model, refusal) = vision_choice_with(router.registry(), chosen.as_deref(), local_only);
        match model {
            Some(model_id) => {
                if chosen.is_none() {
                    chosen = Some(model_id);
                }
            }
            None => {
                // The picture cannot be seen by anything. The message still
                // goes, without the frame, and the note says so.
                note = Some(format!(
                    "The camera frame was not sent: {refusal}. The answer comes from the words alone."
                ));
                frame = None;
            }
        }
    }

    // The conversation is XELOXY's own. It is created before the message is
    // sent, so a failed run still leaves the user's words in the history.
    let conversation_id = match request.conversation.as_deref() {
        Some(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => String::new(),
    };

    // The engine is chosen once, before anything runs. Auto asks what the
    // task needs, so the task class is read first.
    let engine_state = state.engine.readiness();
    let rig_ready = rig_is_ready(state, chosen.as_deref()).await;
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
    let conversation_id = if conversation_id.is_empty() {
        let workspace = state.paths.root().to_string_lossy().to_string();
        let engine = match selection.engine {
            EnginePath::OpenCode => EngineChoice::OpenCode,
            EnginePath::Rig => EngineChoice::Rig,
        };
        let store = state.sessions.read().await;
        let session = store
            .create(&prompt, &workspace, chosen.clone(), effort.clone(), engine)
            .map_err(|err| ChatError::Store(err.to_string()))?;
        session.id
    } else {
        conversation_id
    };

    state.bus.publish(AppEvent::AvatarState {
        state: AvatarState::Thinking,
    });

    let outcome = match selection.engine {
        EnginePath::OpenCode => run_on_opencode(state, &prompt, chosen.as_deref()).await,
        EnginePath::Rig => {
            run_on_rig(
                state,
                &prompt,
                chosen.as_deref(),
                effort.as_deref(),
                request.run_id.as_deref(),
                frame.as_ref(),
            )
            .await
        }
    };

    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(err) => {
            state.bus.publish(AppEvent::AvatarState {
                state: AvatarState::Error,
            });
            return Err(err);
        }
    };

    // The transcript is XELOXY's own.
    {
        let store = state.sessions.read().await;
        store
            .append_message(&conversation_id, "user", &prompt)
            .map_err(|err| ChatError::Store(err.to_string()))?;
        store
            .append_message(&conversation_id, "assistant", &outcome.reply)
            .map_err(|err| ChatError::Store(err.to_string()))?;
    }

    // The run is bound to the conversation, so a run can be found again after
    // a restart.
    let run_id = format!("run_{}", uuid::Uuid::new_v4().simple());
    let binding = RunBinding {
        run_id: run_id.clone(),
        task_id: None,
        conversation_id: Some(conversation_id.clone()),
        engine: selection.engine.as_str().to_string(),
        provider: outcome.provider.clone(),
        model: outcome.model.clone(),
        effort: effort.clone(),
        engine_session: outcome.engine_session.clone(),
        started_at_ms: xeloxy_core::now_ms(),
    };
    if let Err(err) = state.store.bind_run(&binding) {
        tracing::warn!(target: "xeloxy::ui", "the run binding could not be stored: {err}");
    }

    state.bus.publish(AppEvent::AvatarState {
        state: AvatarState::Idle,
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
        engine_session: outcome.engine_session,
        note,
    })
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
}

/// Whether the in-process engine can serve.
async fn rig_is_ready(state: &SharedState, chosen_model: Option<&str>) -> bool {
    let router = state.router.read().await;
    let connected = router
        .registry()
        .providers()
        .iter()
        .filter(|provider| provider.connected)
        .count();
    if connected == 0 {
        return false;
    }
    match chosen_model {
        Some(model_id) => router.registry().model(model_id).is_some(),
        None => !router.registry().connected_models().is_empty(),
    }
}

/// The model reference the OpenCode sidecar expects.
///
/// The sidecar serves models under its own provider ids, which are not the
/// ids XELOXY uses in its registry. The registry keeps the
/// provider-qualified model string the API serves, so the reference is
/// taken from there. A model the registry does not know has no reference
/// and the sidecar is left to choose its own default.
fn sidecar_model_ref(
    registry: &xeloxy_router::ProviderRegistry,
    chosen_model: Option<&str>,
) -> Option<xeloxy_engine::client::ModelRef> {
    let definition = registry.model(chosen_model?)?;
    let (provider_id, id) = definition.api_model();
    Some(xeloxy_engine::client::ModelRef {
        id,
        provider_id,
        variant: None,
    })
}

/// Run the message on the OpenCode sidecar.
async fn run_on_opencode(
    state: &SharedState,
    prompt: &str,
    chosen_model: Option<&str>,
) -> Result<RunOutcome, ChatError> {
    let mut dispatcher = xeloxy_engine::dispatcher_for(&state.engine)
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The sidecar has its own provider namespace, so XELOXY's provider id is
    // not sent to it. The registry keeps the provider-qualified model string
    // the API serves, and that is what the sidecar is given.
    let model_ref = {
        let router = state.router.read().await;
        sidecar_model_ref(router.registry(), chosen_model)
    };

    let workdir = state.paths.root().to_string_lossy().to_string();
    let session = dispatcher
        .client()
        .create_session(None, model_ref.as_ref(), Some(&workdir))
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The session has to be switched to XELOXY's agent explicitly: the agent
    // named when the session was created is recorded, but its own prompt is
    // only applied once the switch has been made.
    dispatcher
        .client()
        .set_session_agent(&session.id, xeloxy_engine::AGENT_NAME)
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The event stream is opened before the message is sent. The answer
    // arrives on the stream, and a stream opened afterwards has already
    // missed it.
    let stream = dispatcher
        .client()
        .open_events()
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    let outcome = dispatcher
        .send(
            &session.id,
            prompt,
            model_ref
                .as_ref()
                .map(|model| (model.provider_id.as_str(), model.id.as_str())),
        )
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?;

    // The answer arrives on the event stream, not in the reply to the
    // prompt, so it has to be waited for. A run on this machine has been
    // measured at up to three minutes, so the wait has to outlast that,
    // while still bounding an engine that never answers.
    let reply = dispatcher
        .client()
        .read_reply(stream, &session.id, std::time::Duration::from_secs(300))
        .await
        .map_err(|err| ChatError::Engine(err.to_string()))?
        .ok_or_else(|| {
            ChatError::Engine(
                "the engine accepted the message but did not return an answer".to_string(),
            )
        })?;

    Ok(RunOutcome {
        reply,
        model: outcome.model.clone(),
        provider: outcome
            .model
            .as_ref()
            .and_then(|model| model.split_once('/'))
            .map(|(provider, _)| provider.to_string()),
        transport: outcome.transport.as_str().to_string(),
        engine_session: Some(session.id),
    })
}

/// Run the message on the in-process engine.
async fn run_on_rig(
    state: &SharedState,
    prompt: &str,
    chosen_model: Option<&str>,
    effort: Option<&str>,
    run_id: Option<&str>,
    frame: Option<&ImagePart>,
) -> Result<RunOutcome, ChatError> {
    let (definition, model_definition, key) = {
        let router = state.router.read().await;
        let decision = match chosen_model {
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
    let capabilities = ToolCapabilities::new();
    let hook = RigPermissionHook::new(
        PermissionSet::default_agent(),
        state.audit.clone(),
        Arc::new(capabilities),
    )
    .with_gate(Arc::clone(&state.approvals) as Arc<dyn ApprovalGate>)
    .with_project(state.paths.root().to_string_lossy().to_string());

    let config = RigEngineConfig {
        provider_id: definition.id.clone(),
        model_id: model_definition.id.clone(),
        transport: definition.api_style.as_str().to_string(),
        preamble: Some("You are XELOXY, a precise and friendly personal assistant.".to_string()),
        task_id: None,
        session_id: None,
        max_turns: xeloxy_rig::DEFAULT_MAX_TURNS,
        effort: effort.map(str::to_string),
    };

    let engine = RigEngine::new(model, hook, Vec::new(), config);
    let outcome = match (run_id, frame) {
        // The picture rides along with the words, so the model reads both in
        // one turn.
        (Some(run_id), Some(image)) => {
            // The fragments go to the interface as they arrive. They are
            // provisional: the finished text below is the answer.
            let bus = state.bus.clone();
            let run_id = run_id.to_string();
            engine
                .run_streaming_with_image(prompt, image, None, move |text| {
                    bus.publish(AppEvent::ChatDelta {
                        run_id: run_id.clone(),
                        text: text.to_string(),
                    });
                })
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))?
        }
        (Some(run_id), None) => {
            // The fragments go to the interface as they arrive. They are
            // provisional: the finished text below is the answer.
            let bus = state.bus.clone();
            let run_id = run_id.to_string();
            engine
                .run_streaming(prompt, None, move |text| {
                    bus.publish(AppEvent::ChatDelta {
                        run_id: run_id.clone(),
                        text: text.to_string(),
                    });
                })
                .await
                .map_err(|err| ChatError::Engine(err.to_string()))?
        }
        (None, Some(image)) => engine
            .run_with_image(prompt, image)
            .await
            .map_err(|err| ChatError::Engine(err.to_string()))?,
        (None, None) => engine
            .run(prompt)
            .await
            .map_err(|err| ChatError::Engine(err.to_string()))?,
    };

    if let Some(run_id) = run_id {
        state.bus.publish(AppEvent::ChatDone {
            run_id: run_id.to_string(),
        });
    }

    Ok(RunOutcome {
        reply: outcome.text,
        model: Some(outcome.telemetry.model.clone()),
        provider: Some(outcome.telemetry.provider.clone()),
        transport: outcome.telemetry.transport.clone(),
        engine_session: outcome.telemetry.rig_run_id.clone(),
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
    fn the_sidecar_is_given_the_provider_qualified_model() {
        let registry = ProviderRegistry::new();
        let reference = sidecar_model_ref(&registry, Some("nvidia-nim/nemotron-3.5-lightning"))
            .expect("the model is in the registry");
        assert_eq!(reference.provider_id, "nvidia");
        assert_eq!(reference.id, "nemotron-3.5-lightning-30b-a3b");
    }

    #[test]
    fn a_model_the_registry_does_not_know_has_no_sidecar_reference() {
        let registry = ProviderRegistry::new();
        assert!(sidecar_model_ref(&registry, Some("nope/nothing")).is_none());
        assert!(sidecar_model_ref(&registry, None).is_none());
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
}

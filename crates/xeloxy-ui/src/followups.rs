//! Durable follow-up admission for chat submissions.
//!
//! Rust owns the queue. A submission is written to the task store before it
//! is admitted, one conversation has at most one active run and at most one
//! drainer, and a stop advances the conversation's durable generation so a
//! stale claim cannot run under a newer turn.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use xeloxy_core::{AppEvent, Delivery, QueuedOutcome, RoutingMode};
use xeloxy_tasks::QueuedMessage;

use crate::chat::{ChatError, ChatReply, ChatRequest};
use crate::state::SharedState;

/// How often the background drainer looks for durable work.
const DRAIN_TICK: Duration = Duration::from_millis(500);

/// Per-conversation admission controls.
#[derive(Default)]
struct ConversationControl {
    /// Serializes admission, stop and queue-item mutations.
    gate: tokio::sync::Mutex<()>,
    /// Whether this conversation already has a drainer.
    draining: AtomicBool,
}

/// Owns the per-conversation admission controls.
#[derive(Clone, Default)]
pub struct FollowupManager {
    controls: Arc<Mutex<HashMap<String, Arc<ConversationControl>>>>,
}

impl FollowupManager {
    fn control(&self, conversation_id: &str) -> Arc<ConversationControl> {
        let mut controls = self
            .controls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Arc::clone(
            controls
                .entry(conversation_id.to_string())
                .or_insert_with(|| Arc::new(ConversationControl::default())),
        )
    }

    /// Ask a background task to look at one conversation.
    pub fn schedule(&self, state: SharedState, conversation_id: &str) {
        let control = self.control(conversation_id);
        if control.draining.load(Ordering::Acquire) {
            return;
        }
        let manager = self.clone();
        let conversation_id = conversation_id.to_string();
        tokio::spawn(async move {
            manager.drain(state, &conversation_id).await;
        });
    }

    async fn drain(&self, state: SharedState, conversation_id: &str) {
        let control = self.control(conversation_id);
        if control
            .draining
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        let action = self.drain_once(state.clone(), conversation_id).await;
        control.draining.store(false, Ordering::Release);

        // One item is handled per drain pass. Another pass is scheduled so a
        // long queue cannot turn one background task into an endless loop.
        if matches!(action, DrainAction::Ran | DrainAction::Admitted) {
            self.schedule(state, conversation_id);
        }
    }

    async fn drain_once(&self, state: SharedState, conversation_id: &str) -> DrainAction {
        let control = self.control(conversation_id);
        let gate = control.gate.lock().await;
        let items = match state.store.queued_messages(conversation_id) {
            Ok(items) => items,
            Err(err) => {
                tracing::warn!(target: "xeloxy::ui", "the follow-up queue could not be read: {err}");
                return DrainAction::Idle;
            }
        };
        let active = state.chat_cancels.active_run(conversation_id).await;

        if let Some(active) = active {
            match active.engine.as_str() {
                "opencode" => {
                    let candidate = items.iter().find(|item| {
                        item.status == "queued"
                            && item.delivery == "steer"
                            && item.owner_run_id.as_deref() == Some(active.run_id.as_str())
                    });
                    let Some(candidate) = candidate.cloned() else {
                        return DrainAction::Idle;
                    };

                    let generation = match state.store.queue_generation(conversation_id) {
                        Ok(generation) => generation,
                        Err(err) => {
                            tracing::warn!(target: "xeloxy::ui", "the queue generation could not be read: {err}");
                            return DrainAction::Idle;
                        }
                    };
                    if !claim_item(&state, &candidate.id, generation) {
                        return DrainAction::Idle;
                    }
                    if state
                        .store
                        .queue_generation(conversation_id)
                        .ok()
                        .is_some_and(|current| current != generation)
                    {
                        release_item(&state, &candidate.id, "the delivery was fenced by a stop");
                        return DrainAction::Idle;
                    }

                    let session = {
                        let sessions = state.sessions.read().await;
                        sessions.engine_session(conversation_id, "opencode")
                    };
                    let Some(session) = session else {
                        release_item(
                            &state,
                            &candidate.id,
                            "the OpenCode session binding is not ready yet",
                        );
                        return DrainAction::Idle;
                    };

                    let dispatcher = match xeloxy_engine::dispatcher_for(&state.engine) {
                        Ok(dispatcher) => dispatcher,
                        Err(err) => {
                            fail_item(
                                &state,
                                &candidate.id,
                                &format!("the OpenCode engine could not be reached: {err}"),
                            );
                            return DrainAction::Idle;
                        }
                    };
                    // PromptDispatcher currently does not expose the receipt
                    // id. The public V2 client does, so the steer uses the
                    // same transport and keeps the proof that it was
                    // admitted.
                    let receipt = dispatcher
                        .client()
                        .prompt_v2(&session.session_id, &candidate.text, Some("steer"))
                        .await;
                    match receipt {
                        Ok(receipt) => {
                            let mut admitted = match state.store.queued_message(&candidate.id) {
                                Ok(Some(item)) => item,
                                Ok(None) => return DrainAction::Idle,
                                Err(err) => {
                                    tracing::warn!(target: "xeloxy::ui", "the admitted follow-up could not be read: {err}");
                                    return DrainAction::Idle;
                                }
                            };
                            admitted.status = "admitted".to_string();
                            admitted.reason = None;
                            admitted.admission_message_id = Some(receipt.id.clone());
                            if let Err(err) = state.store.update_queued_message(&admitted) {
                                tracing::warn!(target: "xeloxy::ui", "the admitted follow-up could not be stored: {err}");
                                return DrainAction::Idle;
                            }

                            // The words are now part of the canonical
                            // transcript as well as the engine session.
                            {
                                let sessions = state.sessions.read().await;
                                if let Err(err) = sessions.append_message(
                                    conversation_id,
                                    "user",
                                    &candidate.text,
                                ) {
                                    tracing::warn!(target: "xeloxy::ui", "the steered message could not be added to the transcript: {err}");
                                } else if let Some(mut binding) =
                                    sessions.engine_session(conversation_id, "opencode")
                                {
                                    binding.synced_messages =
                                        sessions.message_count(conversation_id) as u64;
                                    binding.last_used_ms = xeloxy_core::now_ms();
                                    if let Err(err) = sessions.put_engine_session(&binding) {
                                        tracing::warn!(target: "xeloxy::ui", "the steered session count could not be stored: {err}");
                                    }
                                }
                            }

                            state.bus.publish(AppEvent::Admitted {
                                conversation_id: conversation_id.to_string(),
                                item_id: candidate.id.clone(),
                                run_id: admitted.run_id.clone(),
                                delivery: admitted.delivery.clone(),
                            });
                            state.bus.publish(AppEvent::QueueChanged {
                                conversation_id: conversation_id.to_string(),
                            });
                            DrainAction::Admitted
                        }
                        Err(err) => {
                            fail_item(
                                &state,
                                &candidate.id,
                                &format!("the OpenCode steer could not be admitted: {err}"),
                            );
                            DrainAction::Idle
                        }
                    }
                }
                "rig" => {
                    // The candidate is copied out of the read-only list so
                    // the row can be updated after the claim without
                    // borrowing the store snapshot across an await.
                    let candidate = items.iter().find(|item| {
                        item.status == "queued"
                            && item.delivery == "steer"
                            && item.owner_run_id.as_deref() == Some(active.run_id.as_str())
                    });
                    let Some(candidate) = candidate.cloned() else {
                        return DrainAction::Idle;
                    };

                    let generation = match state.store.queue_generation(conversation_id) {
                        Ok(generation) => generation,
                        Err(err) => {
                            tracing::warn!(target: "xeloxy::ui", "the queue generation could not be read: {err}");
                            return DrainAction::Idle;
                        }
                    };
                    if !claim_item(&state, &candidate.id, generation) {
                        return DrainAction::Idle;
                    }

                    // Rig has no native steering. The current turn is stopped
                    // and the message becomes the next ordinary turn. The
                    // parent run remains the owner of the steer, so its
                    // terminal event closes the item before its ChatDone.
                    state.chat_cancels.cancel(conversation_id).await;
                    let mut continued = match state.store.queued_message(&candidate.id) {
                        Ok(Some(item)) => item,
                        Ok(None) => return DrainAction::Idle,
                        Err(err) => {
                            tracing::warn!(target: "xeloxy::ui", "the Rig follow-up could not be read: {err}");
                            return DrainAction::Idle;
                        }
                    };
                    continued.delivery = "queue".to_string();
                    continued.owner_run_id = None;
                    continued.status = "queued".to_string();
                    continued.reason = Some(
                        "Rig does not steer a live turn. The current turn was stopped and this message continues as the next turn."
                            .to_string(),
                    );
                    if let Err(err) = state.store.update_queued_message(&continued) {
                        tracing::warn!(target: "xeloxy::ui", "the Rig follow-up could not be queued for continuation: {err}");
                        return DrainAction::Idle;
                    }
                    state.bus.publish(AppEvent::QueueChanged {
                        conversation_id: conversation_id.to_string(),
                    });
                    DrainAction::Ran
                }
                _ => DrainAction::Idle,
            }
        } else {
            let candidate = items.iter().find(|item| item.status == "queued");
            let Some(candidate) = candidate.cloned() else {
                return DrainAction::Idle;
            };
            if !engine_ready(&state, &candidate).await {
                return DrainAction::Idle;
            }

            let generation = match state.store.queue_generation(conversation_id) {
                Ok(generation) => generation,
                Err(err) => {
                    tracing::warn!(target: "xeloxy::ui", "the queue generation could not be read: {err}");
                    return DrainAction::Idle;
                }
            };
            if !claim_item(&state, &candidate.id, generation) {
                return DrainAction::Idle;
            }
            if state
                .store
                .queue_generation(conversation_id)
                .ok()
                .is_some_and(|current| current != generation)
            {
                release_item(&state, &candidate.id, "the delivery was fenced by a stop");
                return DrainAction::Idle;
            }

            let engine = candidate
                .engine
                .clone()
                .unwrap_or_else(|| "auto".to_string());
            let permit = state
                .chat_cancels
                .try_register(conversation_id, &candidate.run_id, &engine, generation)
                .await;
            let Some(permit) = permit else {
                release_item(
                    &state,
                    &candidate.id,
                    "another run claimed the conversation",
                );
                return DrainAction::Idle;
            };
            drop(gate);

            let request = request_from_item(&candidate);
            if let Err(err) =
                crate::chat::execute(&state, request, permit, Some(candidate.id.clone())).await
            {
                tracing::warn!(target: "xeloxy::ui", "the queued follow-up failed: {err}");
            }
            DrainAction::Ran
        }
    }
}

/// What one drain pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DrainAction {
    Idle,
    Ran,
    Admitted,
}

/// Accept a typed submission and either run it or persist it for later.
pub async fn submit(state: &SharedState, mut request: ChatRequest) -> Result<ChatReply, ChatError> {
    let prompt = request.message.trim().to_string();
    if prompt.is_empty() {
        return Err(ChatError::Empty);
    }
    request.message = prompt.clone();

    let run_id = request
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("run_{}", uuid::Uuid::new_v4().simple()));
    request.run_id = Some(run_id.clone());

    let workspace = request
        .workspace
        .as_deref()
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| state.paths.root().to_string_lossy().to_string());
    request.workspace = Some(workspace.clone());

    let (saved_model, saved_effort, saved_engine) = {
        let config = state.config.read().await;
        let (model, effort) = if config.routing_mode == RoutingMode::Manual {
            (
                config.preferred_model.clone(),
                config.preferred_effort.clone(),
            )
        } else {
            (None, None)
        };
        (model, effort, config.engine_choice)
    };
    let model = request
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
    let engine_choice = crate::chat::engine_choice_for(request.engine.as_deref(), saved_engine);
    let engine = engine_choice.as_str().to_string();

    let conversation_id = match request.conversation.as_deref().map(str::trim) {
        Some(id) if !id.is_empty() => {
            let id = id.to_string();
            let exists = state.sessions.read().await.get(&id).is_some();
            if !exists {
                return Err(ChatError::Store(format!(
                    "the conversation `{id}` does not exist"
                )));
            }
            id
        }
        _ => {
            let session = {
                let sessions = state.sessions.read().await;
                sessions
                    .create(
                        &prompt,
                        &workspace,
                        model.clone(),
                        effort.clone(),
                        engine_choice,
                    )
                    .map_err(|err| ChatError::Store(err.to_string()))?
            };
            session.id
        }
    };
    request.conversation = Some(conversation_id.clone());

    let control = state.followups.control(&conversation_id);
    let gate = control.gate.lock().await;

    // A replayed submission returns the item that already owns the run id.
    if let Ok(items) = state.store.queued_messages(&conversation_id) {
        if let Some(existing) = items.into_iter().find(|item| item.run_id == run_id) {
            drop(gate);
            return Ok(queued_reply(existing));
        }
    }

    let active = state.chat_cancels.active_run(&conversation_id).await;
    match request.delivery {
        Delivery::Send if active.is_none() => {
            let generation = state
                .store
                .queue_generation(&conversation_id)
                .map_err(|err| ChatError::Store(err.to_string()))?;
            let permit = state
                .chat_cancels
                .try_register(&conversation_id, &run_id, &engine, generation)
                .await;
            let Some(permit) = permit else {
                let item = persist_item(
                    state,
                    &conversation_id,
                    &prompt,
                    &run_id,
                    "queue",
                    model,
                    effort,
                    Some(engine),
                    Some(workspace),
                    None,
                )?;
                drop(gate);
                state.followups.schedule(state.clone(), &conversation_id);
                return Ok(queued_reply(item));
            };
            drop(gate);
            crate::chat::execute(state, request, permit, None).await
        }
        Delivery::Send => {
            let item = persist_item(
                state,
                &conversation_id,
                &prompt,
                &run_id,
                "queue",
                model,
                effort,
                Some(engine),
                Some(workspace),
                None,
            )?;
            drop(gate);
            state.followups.schedule(state.clone(), &conversation_id);
            Ok(queued_reply(item))
        }
        Delivery::Queue => {
            let item = persist_item(
                state,
                &conversation_id,
                &prompt,
                &run_id,
                "queue",
                model,
                effort,
                Some(engine),
                Some(workspace),
                None,
            )?;
            drop(gate);
            state.followups.schedule(state.clone(), &conversation_id);
            Ok(queued_reply(item))
        }
        Delivery::Steer => {
            let owner_run_id = active.map(|run| run.run_id);
            let item = persist_item(
                state,
                &conversation_id,
                &prompt,
                &run_id,
                "steer",
                model,
                effort,
                Some(engine),
                Some(workspace),
                owner_run_id,
            )?;
            drop(gate);
            state.followups.schedule(state.clone(), &conversation_id);
            Ok(queued_reply(item))
        }
    }
}

/// Persist one queue item and publish its durable transition.
#[allow(clippy::too_many_arguments)]
fn persist_item(
    state: &SharedState,
    conversation_id: &str,
    text: &str,
    run_id: &str,
    delivery: &str,
    model: Option<String>,
    effort: Option<String>,
    engine: Option<String>,
    workspace: Option<String>,
    owner_run_id: Option<String>,
) -> Result<QueuedMessage, ChatError> {
    let mut item = QueuedMessage::new(conversation_id, text, delivery, run_id);
    item.model = model;
    item.effort = effort;
    item.engine = engine;
    item.workspace = workspace;
    item.owner_run_id = owner_run_id;
    if delivery == "steer" {
        item.steer_order = Some(next_steer_order(state, conversation_id));
    }
    state
        .store
        .put_queued_message(&item)
        .map_err(|err| ChatError::Store(err.to_string()))?;
    state.bus.publish(AppEvent::Queued {
        conversation_id: conversation_id.to_string(),
        item_id: item.id.clone(),
        run_id: item.run_id.clone(),
        delivery: item.delivery.clone(),
    });
    state.bus.publish(AppEvent::QueueChanged {
        conversation_id: conversation_id.to_string(),
    });
    Ok(item)
}

/// The next monotonic steer order in a conversation.
fn next_steer_order(state: &SharedState, conversation_id: &str) -> u64 {
    state
        .store
        .queued_messages(conversation_id)
        .ok()
        .into_iter()
        .flatten()
        .filter(|item| item.delivery == "steer")
        .filter_map(|item| item.steer_order)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// The reply for a durable queue submission.
fn queued_reply(item: QueuedMessage) -> ChatReply {
    ChatReply {
        conversation: item.conversation_id.clone(),
        reply: String::new(),
        engine: item.engine.clone().unwrap_or_else(|| "queued".to_string()),
        engine_reason: "the message was accepted into the durable queue".to_string(),
        fallback: false,
        model: item.model.clone(),
        transport: "durable-queue".to_string(),
        duration_ms: 0,
        first_response_ms: None,
        engine_session: None,
        note: None,
        cancelled: false,
        reasoning: None,
        queued: true,
        delivery: item.delivery.clone(),
        queue_item: Some(item.id),
    }
}

/// The chat request for a queued item.
///
/// A steer that has no live OpenCode parent is run as the next ordinary
/// turn. Rig never receives a native steer request.
fn request_from_item(item: &QueuedMessage) -> ChatRequest {
    ChatRequest {
        message: item.text.clone(),
        conversation: Some(item.conversation_id.clone()),
        model: item.model.clone(),
        effort: item.effort.clone(),
        engine: item.engine.clone(),
        run_id: Some(item.run_id.clone()),
        image: None,
        capture_session: None,
        workspace: item.workspace.clone(),
        delivery: Delivery::Send,
    }
}

/// Whether the engine named by an item is ready to take it.
async fn engine_ready(state: &SharedState, item: &QueuedMessage) -> bool {
    if item.engine.as_deref() != Some("opencode") {
        return true;
    }
    matches!(
        state.engine.readiness(),
        xeloxy_engine::Readiness::ModelReady | xeloxy_engine::Readiness::ApiAuthenticated
    )
}

/// Claim one item at the current durable generation.
fn claim_item(state: &SharedState, item_id: &str, generation: u64) -> bool {
    match state.store.claim_queued_message(item_id, generation) {
        Ok(claimed) => claimed,
        Err(err) => {
            tracing::warn!(target: "xeloxy::ui", "the follow-up could not be claimed: {err}");
            false
        }
    }
}

/// Put a fenced or not-yet-ready claim back into the waiting state.
fn release_item(state: &SharedState, item_id: &str, reason: &str) {
    let Ok(Some(mut item)) = state.store.queued_message(item_id) else {
        return;
    };
    if item.status != "sending" {
        return;
    }
    item.status = "queued".to_string();
    item.reason = Some(reason.to_string());
    if let Err(err) = state.store.update_queued_message(&item) {
        tracing::warn!(target: "xeloxy::ui", "the follow-up could not be released: {err}");
        return;
    }
    state.bus.publish(AppEvent::QueueChanged {
        conversation_id: item.conversation_id,
    });
}

/// Mark one item failed and publish its terminal transition.
fn fail_item(state: &SharedState, item_id: &str, reason: &str) {
    let Ok(Some(mut item)) = state.store.queued_message(item_id) else {
        return;
    };
    if is_terminal(&item.status) {
        return;
    }
    item.status = "failed".to_string();
    item.reason = Some(reason.to_string());
    if let Err(err) = state.store.update_queued_message(&item) {
        tracing::warn!(target: "xeloxy::ui", "the failed follow-up could not be stored: {err}");
        return;
    }
    state.bus.publish(AppEvent::QueuedDone {
        conversation_id: item.conversation_id.clone(),
        item_id: item.id.clone(),
        run_id: item.run_id.clone(),
        outcome: QueuedOutcome::Failed,
        reason: Some(reason.to_string()),
    });
    state.bus.publish(AppEvent::QueueChanged {
        conversation_id: item.conversation_id,
    });
}

/// Whether a queue status is terminal.
fn is_terminal(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "cancelled")
}

/// The status used for a terminal outcome.
fn terminal_status(outcome: QueuedOutcome) -> &'static str {
    match outcome {
        QueuedOutcome::Completed => "completed",
        QueuedOutcome::Failed => "failed",
        QueuedOutcome::Cancelled => "cancelled",
    }
}

/// Finish the queue items owned by a run.
///
/// The item that is the run itself and any steer admitted into that run are
/// made terminal before the caller publishes `ChatDone`.
pub async fn finish_run_items(
    state: &SharedState,
    conversation_id: &str,
    run_id: &str,
    own_item_id: Option<&str>,
    outcome: QueuedOutcome,
    reason: Option<String>,
) {
    let control = state.followups.control(conversation_id);
    let _gate = control.gate.lock().await;
    let mut changed = false;

    if let Some(item_id) = own_item_id {
        if let Ok(Some(mut item)) = state.store.queued_message(item_id) {
            if !is_terminal(&item.status) {
                item.status = terminal_status(outcome).to_string();
                item.reason = reason.clone();
                if let Err(err) = state.store.update_queued_message(&item) {
                    tracing::warn!(target: "xeloxy::ui", "the queue result could not be stored: {err}");
                } else {
                    changed = true;
                    state.bus.publish(AppEvent::QueuedDone {
                        conversation_id: item.conversation_id.clone(),
                        item_id: item.id.clone(),
                        run_id: item.run_id.clone(),
                        outcome,
                        reason: reason.clone(),
                    });
                }
            }
        }
    }

    if let Ok(items) = state.store.queued_messages(conversation_id) {
        for mut item in items {
            if item.delivery != "steer"
                || item.owner_run_id.as_deref() != Some(run_id)
                || !matches!(item.status.as_str(), "admitted" | "running")
            {
                continue;
            }
            item.status = terminal_status(outcome).to_string();
            item.reason = reason.clone();
            if let Err(err) = state.store.update_queued_message(&item) {
                tracing::warn!(target: "xeloxy::ui", "the steered queue result could not be stored: {err}");
                continue;
            }
            changed = true;
            state.bus.publish(AppEvent::QueuedDone {
                conversation_id: item.conversation_id.clone(),
                item_id: item.id.clone(),
                run_id: item.run_id.clone(),
                outcome,
                reason: reason.clone(),
            });
        }
    }

    if changed {
        state.bus.publish(AppEvent::QueueChanged {
            conversation_id: conversation_id.to_string(),
        });
    }
}

/// Stop the active run and fence every queued claim in the conversation.
pub async fn stop_conversation(
    state: &SharedState,
    conversation_id: &str,
    expected_run_id: Option<&str>,
) -> bool {
    let control = state.followups.control(conversation_id);
    let _gate = control.gate.lock().await;
    let active = state.chat_cancels.active_run(conversation_id).await;
    if let Some(expected) = expected_run_id {
        if active
            .as_ref()
            .is_none_or(|run| run.run_id.as_str() != expected)
        {
            return false;
        }
    }

    if let Err(err) = state.store.bump_queue_generation(conversation_id) {
        tracing::warn!(target: "xeloxy::ui", "the queue generation could not be advanced: {err}");
    }
    let stopped = state.chat_cancels.cancel(conversation_id).await;
    stopped
}

/// Reconcile queue rows left behind by an interrupted process.
///
/// A row that was already being delivered is ambiguous after a crash. It is
/// failed with a clear reason instead of being sent again, because the engine
/// may already have received the prompt.
pub async fn reconcile(state: &SharedState) {
    let items = match state.store.all_queued_messages() {
        Ok(items) => items,
        Err(err) => {
            tracing::warn!(target: "xeloxy::ui", "the follow-up queue could not be reconciled: {err}");
            return;
        }
    };
    let mut conversations = HashSet::new();
    for mut item in items {
        if !matches!(
            item.status.as_str(),
            "sending" | "admitted" | "running" | "unknown"
        ) {
            continue;
        }
        let reason = "XELOXY restarted while this follow-up was in flight. Its engine admission is ambiguous, so it was not sent again; retry it manually if it is still needed.";
        item.status = "failed".to_string();
        item.reason = Some(reason.to_string());
        if let Err(err) = state.store.update_queued_message(&item) {
            tracing::warn!(target: "xeloxy::ui", "the ambiguous follow-up could not be reconciled: {err}");
            continue;
        }
        conversations.insert(item.conversation_id.clone());
        state.bus.publish(AppEvent::AdmissionUnknown {
            conversation_id: item.conversation_id.clone(),
            item_id: item.id.clone(),
            run_id: item.run_id.clone(),
            message_id: item.admission_message_id.clone().unwrap_or_default(),
        });
        state.bus.publish(AppEvent::QueuedDone {
            conversation_id: item.conversation_id.clone(),
            item_id: item.id.clone(),
            run_id: item.run_id.clone(),
            outcome: QueuedOutcome::Failed,
            reason: Some(reason.to_string()),
        });
    }
    for conversation_id in conversations {
        state
            .bus
            .publish(AppEvent::QueueChanged { conversation_id });
    }
}

/// Start the periodic background drainer.
pub fn spawn(state: SharedState) {
    tokio::spawn(async move {
        loop {
            let conversations: HashSet<String> = state
                .store
                .all_queued_messages()
                .unwrap_or_default()
                .into_iter()
                .filter(|item| !is_terminal(&item.status))
                .map(|item| item.conversation_id)
                .collect();
            for conversation_id in conversations {
                state.followups.schedule(state.clone(), &conversation_id);
            }
            tokio::time::sleep(DRAIN_TICK).await;
        }
    });
}

/// List the durable queue for one conversation.
pub async fn list(
    State(state): State<SharedState>,
    Path(conversation_id): Path<String>,
) -> Response {
    match state.store.queued_messages(&conversation_id) {
        Ok(items) => (StatusCode::OK, Json(json!({ "ok": true, "items": items }))).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

/// Remove one queue item when it is not in flight.
pub async fn remove(
    State(state): State<SharedState>,
    Path((conversation_id, item_id)): Path<(String, String)>,
) -> Response {
    let control = state.followups.control(&conversation_id);
    let _gate = control.gate.lock().await;
    let item = match state.store.queued_message(&item_id) {
        Ok(Some(item)) if item.conversation_id == conversation_id => item,
        Ok(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "the queue item was not found" })),
            )
                .into_response()
        }
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    };
    if matches!(
        item.status.as_str(),
        "sending" | "admitted" | "running" | "unknown"
    ) {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error": "the queue item is already in flight",
            })),
        )
            .into_response();
    }
    match state.store.remove_queued_message(&item_id) {
        Ok(true) => {
            state.bus.publish(AppEvent::QueueChanged {
                conversation_id: conversation_id.clone(),
            });
            (StatusCode::OK, Json(json!({ "ok": true, "removed": true }))).into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "the queue item was not found" })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

/// Retry one failed or cancelled queue item.
pub async fn retry(
    State(state): State<SharedState>,
    Path((conversation_id, item_id)): Path<(String, String)>,
) -> Response {
    let control = state.followups.control(&conversation_id);
    let gate = control.gate.lock().await;
    let mut item = match state.store.queued_message(&item_id) {
        Ok(Some(item)) if item.conversation_id == conversation_id => item,
        Ok(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "the queue item was not found" })),
            )
                .into_response()
        }
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    };
    if !matches!(item.status.as_str(), "failed" | "cancelled") {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error": "only a failed or cancelled queue item can be retried",
            })),
        )
            .into_response();
    }
    item.status = "queued".to_string();
    item.reason = None;
    item.admission_message_id = None;
    item.owner_run_id = None;
    if let Err(err) = state.store.update_queued_message(&item) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    state.bus.publish(AppEvent::QueueChanged {
        conversation_id: conversation_id.clone(),
    });
    drop(gate);
    state.followups.schedule(state.clone(), &conversation_id);
    (StatusCode::OK, Json(json!({ "ok": true, "item": item }))).into_response()
}

/// The action used for an explicit steer in a given active engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerStrategy {
    /// OpenCode V2 accepts the message into its active session.
    OpenCodeNative,
    /// Rig is stopped and the message is run as the next turn.
    RigStopThenContinue,
    /// There is no compatible active engine yet.
    WaitForIdle,
}

/// Choose how a steer is represented for the active engine.
pub fn steer_strategy(active_engine: Option<&str>) -> SteerStrategy {
    match active_engine {
        Some("opencode") => SteerStrategy::OpenCodeNative,
        Some("rig") => SteerStrategy::RigStopThenContinue,
        _ => SteerStrategy::WaitForIdle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rig_steer_is_stop_then_continue_not_a_native_steer() {
        assert_eq!(
            steer_strategy(Some("rig")),
            SteerStrategy::RigStopThenContinue
        );
        assert_ne!(steer_strategy(Some("rig")), SteerStrategy::OpenCodeNative);
    }

    #[test]
    fn opencode_steer_uses_the_native_v2_path() {
        assert_eq!(
            steer_strategy(Some("opencode")),
            SteerStrategy::OpenCodeNative
        );
    }
}

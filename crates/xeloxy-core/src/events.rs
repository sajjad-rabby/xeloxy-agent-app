//! Broadcast event bus used to stream telemetry to the UI.

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

/// The animation state of the holographic avatar.
///
/// The state is never chosen at random. It is published by the backend when a
/// real operation starts, finishes or needs a decision, so the face always
/// reflects what the agent is actually doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarState {
    /// Nothing is happening.
    Idle,
    /// Speech is being captured or transcribed.
    Listening,
    /// A request is being routed and reasoned about.
    Thinking,
    /// The agent is producing audio.
    Speaking,
    /// A tool, task or connector call is running.
    Executing,
    /// A write operation is waiting for the user's approval.
    AwaitingApproval,
    /// The last operation finished successfully.
    Success,
    /// The last operation failed, or the backend went away.
    Error,
}

impl AvatarState {
    /// Stable wire name.
    pub fn as_str(&self) -> &'static str {
        match self {
            AvatarState::Idle => "idle",
            AvatarState::Listening => "listening",
            AvatarState::Thinking => "thinking",
            AvatarState::Speaking => "speaking",
            AvatarState::Executing => "executing",
            AvatarState::AwaitingApproval => "awaiting_approval",
            AvatarState::Success => "success",
            AvatarState::Error => "error",
        }
    }
}

/// The terminal result of a queued or steered follow-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuedOutcome {
    Completed,
    Failed,
    Cancelled,
}

/// Everything the UI can observe in real time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AppEvent {
    /// Generic status line update.
    Status { message: String },
    /// Provider health changed.
    ProviderHealth {
        provider_id: String,
        state: String,
        latency_ms: Option<u32>,
    },
    /// The voice stack was re-selected.
    VoiceSelected {
        brain: Option<String>,
        tts: Option<String>,
        rationale: String,
    },
    /// A step executed by the OpenCode engine.
    EngineStep { session_id: String, step: String },
    /// The engine supervisor changed state.
    EngineState {
        state: String,
        detail: Option<String>,
    },
    /// The native computer helpers were stopped when the application ended.
    ///
    /// `cleanup_pending` counts the helpers whose native cleanup could not
    /// be confirmed.  A helper in that count may still be alive, so the
    /// number is reported rather than rounded away.
    ComputerCleanup {
        stopped: usize,
        cleanup_pending: usize,
    },
    /// A memory was written or consolidated.
    MemoryWrite { title: String, confidence: f32 },
    /// A skill was synthesised.
    SkillCreated { name: String, path: String },
    /// A migration step finished.
    Migration {
        source: String,
        imported: usize,
        skipped: usize,
    },
    /// Log line forwarded to the UI.
    Log { level: String, message: String },
    /// The avatar changed animation state.
    AvatarState { state: AvatarState },
    /// A fragment of an answer as the engine produces it.
    ///
    /// The fragments are provisional and are replaced by the finished answer;
    /// a reader shows them live and never treats them as the answer.
    ChatDelta { run_id: String, text: String },
    /// A run started and the engine that will serve it is known.
    ChatStarted {
        run_id: String,
        conversation_id: String,
        engine: String,
    },
    /// An answer finished streaming.
    ChatDone { run_id: String },
    /// A follow-up was accepted into the durable queue.
    Queued {
        conversation_id: String,
        item_id: String,
        run_id: String,
        delivery: String,
    },
    /// A queued follow-up was admitted by its engine.
    Admitted {
        conversation_id: String,
        item_id: String,
        run_id: String,
        delivery: String,
    },
    /// The engine accepted the request but did not confirm admission.
    ///
    /// The item is probed rather than sent again, so a prompt is never
    /// duplicated merely because its receipt was ambiguous.
    AdmissionUnknown {
        conversation_id: String,
        item_id: String,
        run_id: String,
        message_id: String,
    },
    /// A queued or steered follow-up reached a terminal state.
    QueuedDone {
        conversation_id: String,
        item_id: String,
        run_id: String,
        outcome: QueuedOutcome,
        reason: Option<String>,
    },
    /// The visible queue for a conversation changed.
    QueueChanged { conversation_id: String },
    /// A reminder came due.
    ///
    /// The interface shows the alarm box, and the desktop shell shows a
    /// Windows notification. The event carries the reminder's own id, so
    /// the person can dismiss or snooze the one that fired.
    Reminder {
        id: String,
        title: String,
        /// `note` or `alarm`.
        kind: String,
        /// When it was due, in milliseconds since the epoch.
        due_at: i64,
    },
    /// A cache job moved on.
    ///
    /// The repair surface shows the step and how far the job has got, so
    /// the person can see the work instead of waiting on a button.
    CacheJob {
        /// `repair` or `reset`.
        kind: String,
        /// `working`, `done`, `cancelled` or `failed`.
        phase: String,
        /// The step being done, in the person's words.
        step: String,
        /// How many steps are done, and how many there are.
        done: usize,
        total: usize,
        /// What happened, in the person's words.
        message: String,
        /// How many bytes were freed.
        freed_bytes: u64,
    },
}

/// Fan-out bus. Cloning is cheap and every subscriber gets its own buffer.
#[derive(Debug, Clone)]
pub struct EventBus {
    tx: broadcast::Sender<AppEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _rx) = broadcast::channel(capacity.max(8));
        Self { tx }
    }

    /// Publish an event. Returns the number of live subscribers.
    pub fn publish(&self, event: AppEvent) -> usize {
        self.tx.send(event).unwrap_or(0)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.tx.subscribe()
    }

    pub fn subscriber_count(&self) -> usize {
        self.tx.receiver_count()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_fragment_carries_its_run_id_and_text() {
        let event = AppEvent::ChatDelta {
            run_id: "run-1".to_string(),
            text: "hello".to_string(),
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["type"], "chat_delta");
        assert_eq!(json["run_id"], "run-1");
        assert_eq!(json["text"], "hello");

        let done = AppEvent::ChatDone {
            run_id: "run-1".to_string(),
        };
        let json = serde_json::to_value(&done).unwrap();
        assert_eq!(json["type"], "chat_done");
        assert_eq!(json["run_id"], "run-1");
    }

    #[test]
    fn every_subscriber_receives_each_fragment() {
        let bus = EventBus::new(8);
        let mut a = bus.subscribe();
        let mut b = bus.subscribe();
        bus.publish(AppEvent::ChatDelta {
            run_id: "run-2".to_string(),
            text: "x".to_string(),
        });
        assert!(matches!(a.try_recv(), Ok(AppEvent::ChatDelta { .. })));
        assert!(matches!(b.try_recv(), Ok(AppEvent::ChatDelta { .. })));
    }
}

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

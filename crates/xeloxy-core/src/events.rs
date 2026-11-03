//! Broadcast event bus used to stream telemetry to the UI.

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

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

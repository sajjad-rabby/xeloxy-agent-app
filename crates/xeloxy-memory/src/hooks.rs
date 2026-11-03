//! The twelve lifecycle hooks.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use xeloxy_core::Result;

use crate::store::MemoryStore;

/// Every lifecycle hook XELOXY reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    Stop,
    PreCompact,
    SessionHandoff,
    Notification,
    SubagentStop,
    PreCompactClear,
    SessionEnd,
    Custom,
}

/// All twelve hooks in canonical order.
pub const ALL_HOOKS: [HookEvent; 12] = [
    HookEvent::SessionStart,
    HookEvent::UserPromptSubmit,
    HookEvent::PreToolUse,
    HookEvent::PostToolUse,
    HookEvent::Stop,
    HookEvent::PreCompact,
    HookEvent::SessionHandoff,
    HookEvent::Notification,
    HookEvent::SubagentStop,
    HookEvent::PreCompactClear,
    HookEvent::SessionEnd,
    HookEvent::Custom,
];

impl HookEvent {
    pub fn as_str(&self) -> &'static str {
        match self {
            HookEvent::SessionStart => "session-start",
            HookEvent::UserPromptSubmit => "user-prompt-submit",
            HookEvent::PreToolUse => "pre-tool-use",
            HookEvent::PostToolUse => "post-tool-use",
            HookEvent::Stop => "stop",
            HookEvent::PreCompact => "pre-compact",
            HookEvent::SessionHandoff => "session-handoff",
            HookEvent::Notification => "notification",
            HookEvent::SubagentStop => "subagent-stop",
            HookEvent::PreCompactClear => "pre-compact-clear",
            HookEvent::SessionEnd => "session-end",
            HookEvent::Custom => "custom",
        }
    }
}

/// What a hook did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookOutcome {
    pub hook: String,
    /// `true` when the hook changed persistent state.
    pub mutated: bool,
    /// Human readable summary.
    pub detail: String,
}

/// Dispatches lifecycle hooks against the memory store.
pub struct HookRunner {
    store: MemoryStore,
}

impl HookRunner {
    pub fn new(store: MemoryStore) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &MemoryStore {
        &self.store
    }

    /// Run one hook with its payload.
    pub async fn dispatch(&self, event: HookEvent, payload: Value) -> Result<HookOutcome> {
        let detail = match event {
            HookEvent::SessionStart => {
                let session = payload
                    .get("session_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("session");
                self.store
                    .write_wiki(
                        &format!("session-{session}"),
                        &format!("Session started at {}.", xeloxy_core::now_ms()),
                        0.5,
                    )
                    .await?;
                format!("session `{session}` opened")
            }
            HookEvent::UserPromptSubmit => {
                let prompt = payload
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if prompt.is_empty() {
                    "empty prompt ignored".to_string()
                } else {
                    self.store
                        .write_wiki(
                            &format!("prompt-{}", xeloxy_core::slugify(prompt)),
                            prompt,
                            0.6,
                        )
                        .await?;
                    format!("prompt stored ({} chars)", prompt.len())
                }
            }
            HookEvent::PreToolUse | HookEvent::PostToolUse => {
                let tool = payload
                    .get("tool")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tool");
                format!("tool `{tool}` observed")
            }
            HookEvent::Stop => {
                let summary = payload
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("session stopped");
                self.store
                    .write_wiki(&format!("stop-{}", xeloxy_core::now_ms()), summary, 0.55)
                    .await?;
                "stop summary stored".to_string()
            }
            HookEvent::PreCompact => {
                let summary = payload
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("compaction checkpoint");
                self.store
                    .write_wiki(&format!("compact-{}", xeloxy_core::now_ms()), summary, 0.65)
                    .await?;
                "compaction checkpoint stored".to_string()
            }
            HookEvent::SessionHandoff => {
                let summary = payload
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("handoff");
                self.store
                    .write_wiki(&format!("handoff-{}", xeloxy_core::now_ms()), summary, 0.7)
                    .await?;
                "handoff summary stored".to_string()
            }
            HookEvent::Notification => {
                let message = payload
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("notification");
                format!("notification: {message}")
            }
            HookEvent::SubagentStop => {
                let agent = payload
                    .get("agent")
                    .and_then(|v| v.as_str())
                    .unwrap_or("subagent");
                format!("subagent `{agent}` stopped")
            }
            HookEvent::PreCompactClear => "compaction buffer cleared".to_string(),
            HookEvent::SessionEnd => {
                let session = payload
                    .get("session_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("session");
                self.store
                    .write_wiki(
                        &format!("session-end-{session}"),
                        &format!("Session ended at {}.", xeloxy_core::now_ms()),
                        0.5,
                    )
                    .await?;
                format!("session `{session}` closed")
            }
            HookEvent::Custom => {
                let name = payload
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("custom");
                format!("custom hook `{name}`")
            }
        };

        let mutated = matches!(
            event,
            HookEvent::SessionStart
                | HookEvent::UserPromptSubmit
                | HookEvent::Stop
                | HookEvent::PreCompact
                | HookEvent::SessionHandoff
                | HookEvent::SessionEnd
        );

        Ok(HookOutcome {
            hook: event.as_str().to_string(),
            mutated,
            detail,
        })
    }
}

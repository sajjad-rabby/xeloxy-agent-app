//! Legacy prompt compatibility adapter.
//!
//! # Why this module exists
//!
//! OpenCode 1.18.30 exposes a v2 API contract under `/api/*`. On the pinned
//! build the v2 **prompt** path is not usable: `POST /api/session/{id}/prompt`
//! fails with HTTP 500 because the server queries a `session_input` table
//! that its own migration `20260812181746_session_inbox` renamed to
//! `session_inbox`. The v2 session-create, health, filesystem, permission and
//! question endpoints all work.
//!
//! The legacy root-level `POST /session/{id}/message` path *does* work and was
//! verified end-to-end against a live NVIDIA model.
//!
//! # Rules
//!
//! * This adapter is the **only** place in XELOXY that speaks the legacy
//!   surface. Nothing else in the codebase calls it.
//! * It is never used silently. The transport in use is reported through
//!   [`crate::readiness::ReadinessReport::prompt_transport`] and shown in the
//!   UI.
//! * It is a compatibility shim for one pinned build, not a supported
//!   long-term interface. When the pinned OpenCode is upgraded, this module
//!   is the first thing to re-verify.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_core::{Result, XeloxyError};

use crate::client::{extract_reply, EngineClient};

/// Which transport actually carries a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptTransport {
    /// The v2 contract (`POST /api/session/{id}/prompt`).
    V2,
    /// The legacy compatibility path (`POST /session/{id}/message`).
    LegacyCompat,
}

impl PromptTransport {
    /// Stable identifier for the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            PromptTransport::V2 => "v2",
            PromptTransport::LegacyCompat => "legacy_compat",
        }
    }

    /// Human readable explanation shown in the UI.
    pub fn explain(&self) -> &'static str {
        match self {
            PromptTransport::V2 => {
                "OpenCode v2 API (/api/session/{id}/prompt) — the supported contract."
            }
            PromptTransport::LegacyCompat => {
                "Legacy compatibility path (/session/{id}/message). The v2 prompt endpoint is \
                 broken in OpenCode 1.18.30 (server queries a renamed `session_input` table), \
                 so prompts are routed through the isolated legacy adapter. Session, filesystem, \
                 permission and question calls still use the v2 contract."
            }
        }
    }
}

/// The outcome of a prompt submission.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptOutcome {
    /// The assistant's reply text, when the transport returns one inline.
    pub reply: Option<String>,
    /// The transport that carried the prompt.
    pub transport: PromptTransport,
    /// The session the prompt was sent to.
    pub session_id: String,
    /// The model that answered, as `providerID/modelID`, when the reply
    /// reports one.
    #[serde(default)]
    pub model: Option<String>,
}

/// Sends prompts, preferring the v2 contract and falling back to the isolated
/// legacy adapter when the v2 prompt endpoint is unavailable.
#[derive(Debug, Clone)]
pub struct PromptDispatcher {
    client: EngineClient,
    transport: PromptTransport,
    /// Why the current transport was chosen.
    reason: String,
}

impl PromptDispatcher {
    /// Build a dispatcher that starts on the v2 contract.
    pub fn new(client: EngineClient) -> Self {
        Self {
            client,
            transport: PromptTransport::V2,
            reason: "v2 contract selected by default".to_string(),
        }
    }

    /// The transport currently in use.
    pub fn transport(&self) -> PromptTransport {
        self.transport
    }

    /// Why the current transport was chosen.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// The client the dispatcher talks to.
    ///
    /// The caller needs it to create the session the prompt goes into.
    pub fn client(&self) -> &EngineClient {
        &self.client
    }

    /// Force a specific transport (used by tests and the diagnostics panel).
    pub fn set_transport(&mut self, transport: PromptTransport, reason: impl Into<String>) {
        self.transport = transport;
        self.reason = reason.into();
    }

    /// Send a prompt using the current transport.
    pub async fn send(
        &mut self,
        session_id: &str,
        text: &str,
        model: Option<(&str, &str)>,
    ) -> Result<PromptOutcome> {
        match self.transport {
            PromptTransport::V2 => match self.send_v2(session_id, text).await {
                Ok(_receipt) => Ok(PromptOutcome {
                    reply: None,
                    transport: PromptTransport::V2,
                    session_id: session_id.to_string(),
                    model: None,
                }),
                Err(err) => {
                    // The v2 prompt endpoint is broken on the pinned build.
                    // Fall back once, record why, and never hide it.
                    tracing::warn!(
                        target: "xeloxy::engine",
                        "v2 prompt failed, falling back to the isolated legacy adapter: {err}"
                    );
                    self.transport = PromptTransport::LegacyCompat;
                    self.reason = format!(
                        "v2 prompt endpoint failed on the pinned OpenCode build ({err}); \
                         using the isolated legacy compatibility adapter"
                    );
                    self.send_legacy(session_id, text, model).await
                }
            },
            PromptTransport::LegacyCompat => self.send_legacy(session_id, text, model).await,
        }
    }

    async fn send_v2(&self, session_id: &str, text: &str) -> Result<crate::client::PromptReceipt> {
        self.client.prompt_v2(session_id, text, Some("queue")).await
    }

    async fn send_legacy(
        &self,
        session_id: &str,
        text: &str,
        model: Option<(&str, &str)>,
    ) -> Result<PromptOutcome> {
        let mut body = json!({
            "parts": [{ "type": "text", "text": text }]
        });
        if let Some((provider_id, model_id)) = model {
            body["model"] = json!({ "providerID": provider_id, "modelID": model_id });
        }

        let value = self
            .client
            .post_legacy_json(&format!("/session/{session_id}/message"), &body)
            .await?;

        // The legacy reply reports the model that answered under `info`.
        // That is the only reliable evidence of which model served the
        // request, because the v2 session create omits its model field
        // even when a provider answers.
        let model = value.get("info").and_then(|info| {
            let provider = info.get("providerID").and_then(Value::as_str)?;
            let id = info.get("modelID").and_then(Value::as_str)?;
            Some(format!("{provider}/{id}"))
        });

        Ok(PromptOutcome {
            reply: extract_reply(&value),
            transport: PromptTransport::LegacyCompat,
            session_id: session_id.to_string(),
            model,
        })
    }
}

/// A legacy-surface error, kept separate so the core never depends on it.
#[derive(Debug, thiserror::Error)]
pub enum CompatError {
    #[error("legacy prompt endpoint returned HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("legacy prompt request failed: {0}")]
    Transport(String),
}

impl EngineClient {
    /// POST to the legacy root-level surface.
    ///
    /// This method exists only so [`PromptDispatcher`] can reach it. It is
    /// intentionally not part of the v2 client surface.
    pub async fn post_legacy_json(&self, path: &str, body: &Value) -> Result<Value> {
        let response = self
            .legacy_request(reqwest::Method::POST, path)
            .json(body)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("legacy POST {path} failed: {e}")))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let text = response.text().await.unwrap_or_default();
            return Err(XeloxyError::Engine(format!(
                "legacy POST {path} returned HTTP {status}: {}",
                text.chars().take(300).collect::<String>()
            )));
        }
        response.json().await.map_err(|e| {
            XeloxyError::Engine(format!("legacy POST {path} returned invalid JSON: {e}"))
        })
    }

    fn legacy_request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.request(method, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_explanations_are_distinct_and_truthful() {
        let v2 = PromptTransport::V2.explain();
        let legacy = PromptTransport::LegacyCompat.explain();
        assert_ne!(v2, legacy);
        assert!(legacy.contains("session_input"));
        assert!(legacy.contains("legacy"));
    }

    #[test]
    fn transport_serialises_with_stable_names() {
        let json = serde_json::to_string(&PromptTransport::LegacyCompat).unwrap();
        assert_eq!(json, "\"legacy_compat\"");
    }
}

//! The prompt transport.
//!
//! # Why this module exists
//!
//! XELOXY runs the OpenCode **V2** engine, and V2 has one prompt contract:
//! `POST /api/session/{id}/prompt` with a `{"text": ...}` body. The reply
//! arrives on the global event stream, not in the response.
//!
//! The V1 engine needed a second, legacy path (`POST /session/{id}/message`)
//! because its own v2 prompt endpoint was broken. That engine is gone, and
//! with it the shim: there is one transport, and this module is where its
//! name and its explanation live so the UI can report it truthfully.
//!
//! # Rules
//!
//! * This module is the **only** place in XELOXY that decides how a prompt
//!   is sent.
//! * The transport in use is reported through
//!   [`crate::readiness::ReadinessReport::prompt_transport`] and shown in the
//!   UI.

use serde::{Deserialize, Serialize};
use xeloxy_core::{Delivery, Result};

use crate::client::EngineClient;

/// Which transport actually carries a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptTransport {
    /// The V2 contract (`POST /api/session/{id}/prompt`).
    V2,
}

impl PromptTransport {
    /// Stable identifier for the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            PromptTransport::V2 => "v2",
        }
    }

    /// Human readable explanation shown in the UI.
    pub fn explain(&self) -> &'static str {
        match self {
            PromptTransport::V2 => {
                "OpenCode V2 API (/api/session/{id}/prompt) — the supported contract."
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
    /// The delivery mode the transport used.
    pub delivery: Delivery,
}

/// Sends prompts over the V2 contract.
#[derive(Debug, Clone)]
pub struct PromptDispatcher {
    client: EngineClient,
    transport: PromptTransport,
    /// Why the current transport was chosen.
    reason: String,
}

impl PromptDispatcher {
    /// Build a dispatcher that speaks the V2 contract.
    pub fn new(client: EngineClient) -> Self {
        Self {
            client,
            transport: PromptTransport::V2,
            reason: "the V2 contract is the only transport".to_string(),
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

    /// Send a prompt.
    ///
    /// The reply does not come back in the response: V2 admits the message
    /// into the session's inbox and answers on the event stream. The
    /// receipt is returned so the caller can see that the message was
    /// accepted.
    pub async fn send(
        &mut self,
        session_id: &str,
        text: &str,
        model: Option<(&str, &str)>,
        delivery: Option<Delivery>,
    ) -> Result<PromptOutcome> {
        let delivery = delivery.unwrap_or_default();
        // The receipt proves the message was admitted into the inbox. The
        // answer itself arrives on the event stream.
        let engine_delivery = engine_delivery(delivery)?;
        let receipt = self
            .client
            .prompt_v2(session_id, text, engine_delivery)
            .await?;
        Ok(PromptOutcome {
            reply: None,
            transport: self.transport,
            session_id: session_id.to_string(),
            model: model.map(|(provider, model)| format!("{provider}/{model}")),
            delivery: if receipt.delivery.eq_ignore_ascii_case("steer") {
                Delivery::Steer
            } else {
                delivery
            },
        })
    }
}

/// The V2 delivery value for one XELOXY delivery mode.
///
/// A queue item is admitted by XELOXY itself, so it never reaches this
/// transport. Only an active-session steer is carried by the engine.
fn engine_delivery(delivery: Delivery) -> Result<Option<&'static str>> {
    match delivery {
        Delivery::Send => Ok(None),
        Delivery::Steer => Ok(Some("steer")),
        Delivery::Queue => Err(xeloxy_core::XeloxyError::Engine(
            "a queued prompt is admitted by XELOXY, not by the engine transport".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transport_is_named_for_the_ui() {
        assert_eq!(PromptTransport::V2.as_str(), "v2");
        assert!(PromptTransport::V2.explain().contains("V2"));
    }

    #[test]
    fn the_transport_serialises_with_a_stable_name() {
        let json = serde_json::to_string(&PromptTransport::V2).unwrap();
        assert_eq!(json, "\"v2\"");
    }

    #[test]
    fn only_steer_reaches_the_engine_as_a_delivery_value() {
        assert_eq!(engine_delivery(Delivery::Send).unwrap(), None);
        assert_eq!(engine_delivery(Delivery::Steer).unwrap(), Some("steer"));
        assert!(engine_delivery(Delivery::Queue).is_err());
    }
}

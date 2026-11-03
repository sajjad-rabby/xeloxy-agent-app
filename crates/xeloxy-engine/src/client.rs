//! REST + SSE client for the OpenCode server.

use serde_json::{json, Value};
use xeloxy_core::{Result, XeloxyError};

/// Thin async client over the OpenCode server HTTP surface.
#[derive(Debug, Clone)]
pub struct EngineClient {
    http: reqwest::Client,
    base_url: String,
}

impl EngineClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .unwrap_or_default();
        Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// `GET /global/health` — `Ok(true)` when the server answers 2xx.
    pub async fn health(&self) -> Result<bool> {
        let response = self
            .http
            .get(format!("{}/global/health", self.base_url))
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("health request failed: {e}")))?;
        Ok(response.status().is_success())
    }

    /// `true` when the server answers with ANY http status.
    ///
    /// Some OpenCode builds answer `401` on health until the client presents
    /// credentials; for process supervision that still proves the daemon is
    /// up and serving HTTP.
    pub async fn reachable(&self) -> Result<bool> {
        let response = self
            .http
            .get(format!("{}/global/health", self.base_url))
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("reachability request failed: {e}")))?;
        let _ = response.status();
        Ok(true)
    }

    /// `GET /app` — server metadata.
    pub async fn app_info(&self) -> Result<Value> {
        self.get_json("/app").await
    }

    /// `GET /config` — server configuration.
    pub async fn config(&self) -> Result<Value> {
        self.get_json("/config").await
    }

    /// `POST /session` — create a session and return its id.
    pub async fn create_session(&self, title: Option<&str>) -> Result<String> {
        let mut body = json!({});
        if let Some(title) = title {
            body["title"] = json!(title);
        }
        let value = self.post_json("/session", &body).await?;
        value
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| XeloxyError::Engine("session response had no id".into()))
    }

    /// `GET /session` — list known sessions.
    pub async fn list_sessions(&self) -> Result<Vec<Value>> {
        let value = self.get_json("/session").await?;
        Ok(value.as_array().cloned().unwrap_or_default())
    }

    /// `POST /session/{id}/message` — send a prompt and return the reply text.
    pub async fn prompt(
        &self,
        session_id: &str,
        text: &str,
        model: Option<&str>,
    ) -> Result<String> {
        let mut body = json!({
            "parts": [{ "type": "text", "text": text }]
        });
        if let Some(model) = model {
            body["model"] = json!({ "providerID": "", "modelID": model });
        }
        let value = self
            .post_json(&format!("/session/{session_id}/message"), &body)
            .await?;
        extract_reply(&value)
            .ok_or_else(|| XeloxyError::Engine("message response had no text".into()))
    }

    /// `GET /event` — open the SSE event stream.
    pub async fn events(&self) -> Result<reqwest::Response> {
        let response = self
            .http
            .get(format!("{}/event", self.base_url))
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("event stream failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "event stream returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(response)
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let response = self
            .http
            .get(format!("{}{}", self.base_url, path))
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("GET {path} failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "GET {path} returned HTTP {}",
                response.status().as_u16()
            )));
        }
        response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("GET {path} returned invalid JSON: {e}")))
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<Value> {
        let response = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .json(body)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} failed: {e}")))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let text = response.text().await.unwrap_or_default();
            return Err(XeloxyError::Engine(format!(
                "POST {path} returned HTTP {status}: {}",
                text.chars().take(200).collect::<String>()
            )));
        }
        response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} returned invalid JSON: {e}")))
    }
}

/// Pull assistant text out of the several shapes the server may return.
pub fn extract_reply(value: &Value) -> Option<String> {
    let candidates = [
        value.pointer("/parts/0/text"),
        value.pointer("/content/0/text"),
        value.pointer("/message/parts/0/text"),
        value.pointer("/info/parts/0/text"),
        value.get("text"),
    ];
    for candidate in candidates.into_iter().flatten() {
        if let Some(text) = candidate.as_str() {
            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
    }
    // Fall back to the first text part anywhere in the payload.
    if let Some(parts) = value.get("parts").and_then(|p| p.as_array()) {
        for part in parts {
            if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                if !text.is_empty() {
                    return Some(text.to_string());
                }
            }
        }
    }
    None
}

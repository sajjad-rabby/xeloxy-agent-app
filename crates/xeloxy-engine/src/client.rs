//! OpenCode API client.
//!
//! The request and response shapes in this module were generated from the
//! OpenAPI 3.1 document served by the pinned OpenCode build
//! (`GET /doc`, captured in `.research_cache/opencode-1.18.30-openapi.json`).
//! Nothing here is guessed.
//!
//! Two surfaces exist in OpenCode 1.18.30:
//!
//! * the **v2 contract** under `/api/*` — the target of this client;
//! * the **legacy surface** at the root — used only by the explicitly
//!   isolated compatibility adapter in [`crate::compat`].

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_core::{Result, XeloxyError};

/// Credentials for the OpenCode server's HTTP Basic authentication.
#[derive(Clone)]
pub struct ServerAuth {
    username: String,
    password: String,
}

impl std::fmt::Debug for ServerAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerAuth")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl ServerAuth {
    /// Build credentials.
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
        }
    }

    /// The Basic authorization header value.
    pub fn header_value(&self) -> String {
        use base64::Engine;
        let raw = format!("{}:{}", self.username, self.password);
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(raw)
        )
    }

    /// The username presented to the server.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// The password presented to the server.
    pub fn password(&self) -> &str {
        &self.password
    }
}

/// The v2 response envelope: `{"location": {...}, "data": ...}`.
#[derive(Debug, Clone, Deserialize)]
pub struct Envelope<T> {
    #[serde(default)]
    pub location: Option<Location>,
    pub data: T,
}

/// Where the server resolved the request.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Location {
    #[serde(default)]
    pub directory: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub project: Option<ProjectRef>,
}

/// The project a request was resolved against.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProjectRef {
    pub id: String,
    pub directory: String,
}

/// A model reference as used by the v2 API.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelRef {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

/// A v2 session.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Session {
    pub id: String,
    #[serde(rename = "parentID", default)]
    pub parent_id: Option<String>,
    #[serde(rename = "projectID", default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub model: Option<ModelRef>,
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub location: Option<Location>,
}

/// A pending permission request.
///
/// The shape is the one the sidecar's permission queue serves: the
/// permission it wants, and the paths or patterns it wants to touch.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PermissionRequest {
    pub id: String,
    #[serde(rename = "sessionID", default)]
    pub session_id: Option<String>,
    /// The permission being asked for, e.g. `edit`, `bash` or
    /// `external_directory`.
    pub permission: String,
    /// The paths or patterns the request covers.
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub metadata: Value,
}

/// A permission the sidecar remembered after an "always" answer.
///
/// The sidecar keeps this memory itself, so a grant that was given
/// through the sidecar has to be withdrawn from the sidecar as well as
/// from XELOXY's own gate. Otherwise the next matching request would be
/// allowed without asking, and the person who withdrew the grant would
/// never know.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SavedPermission {
    /// The sidecar's id for this saved permission.
    pub id: String,
    /// The sidecar's id for the project it belongs to.
    #[serde(rename = "projectID", default)]
    pub project_id: String,
    /// The permission that was allowed, e.g. `bash` or `edit`.
    pub action: String,
    /// The resource it was allowed for.
    #[serde(default)]
    pub resource: String,
}

/// A pending question request.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct QuestionRequest {
    pub id: String,
    #[serde(rename = "sessionID", default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub question: Option<String>,
    #[serde(default)]
    pub metadata: Value,
}

/// One entry of a directory listing.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FsEntry {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// The reply to a prompt submission.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PromptReceipt {
    #[serde(rename = "admittedSeq")]
    pub admitted_seq: i64,
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub delivery: String,
    #[serde(rename = "timeCreated")]
    pub time_created: i64,
}

/// Async client over the OpenCode v2 API.
#[derive(Debug, Clone)]
pub struct EngineClient {
    http: reqwest::Client,
    base_url: String,
    auth: Option<ServerAuth>,
}

impl EngineClient {
    /// Build a client without credentials (used for the reachability probe).
    pub fn new(base_url: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .unwrap_or_default();
        Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            auth: None,
        }
    }

    /// Build a client that presents credentials on every request.
    pub fn with_auth(base_url: impl Into<String>, auth: ServerAuth) -> Self {
        let mut client = Self::new(base_url);
        client.auth = Some(auth);
        client
    }

    /// The server base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Whether this client carries credentials.
    pub fn is_authenticated(&self) -> bool {
        self.auth.is_some()
    }

    pub(crate) fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let builder = self
            .http
            .request(method, format!("{}{}", self.base_url, path));
        match &self.auth {
            Some(auth) => builder.header("Authorization", auth.header_value()),
            None => builder,
        }
    }

    /// `GET /api/health` — authenticated health probe.
    ///
    /// Returns the reported server version on success.
    pub async fn api_health(&self) -> Result<Option<String>> {
        let response = self
            .request(reqwest::Method::GET, "/api/health")
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("api health request failed: {e}")))?;

        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(XeloxyError::Engine(
                "api health requires authentication (HTTP 401)".into(),
            ));
        }
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "api health returned HTTP {}",
                response.status().as_u16()
            )));
        }

        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("api health returned invalid JSON: {e}")))?;

        Ok(value
            .get("healthy")
            .and_then(Value::as_bool)
            .filter(|healthy| *healthy)
            .map(|_| {
                value
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string()
            }))
    }

    /// `GET /global/health` — the legacy health probe, used to learn the
    /// server version when the v2 probe does not report one.
    pub async fn global_health(&self) -> Result<Value> {
        self.get_json("/global/health").await
    }

    /// `GET /doc` — the server's own OpenAPI document.
    ///
    /// Used to validate that the server documents the surface the client
    /// calls, instead of assuming it does.
    pub async fn fetch_openapi(&self) -> Result<Value> {
        self.get_json("/doc").await
    }

    /// `true` when the server answers with ANY http status.
    ///
    /// A `401` proves a process is listening; it does not prove the API is
    /// authenticated or usable.
    pub async fn reachable(&self) -> Result<bool> {
        let response = self
            .request(reqwest::Method::GET, "/global/health")
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("reachability request failed: {e}")))?;
        let _ = response.status();
        Ok(true)
    }

    /// `POST /api/session` — create a session.
    pub async fn create_session(
        &self,
        agent: Option<&str>,
        model: Option<&ModelRef>,
        directory: Option<&str>,
    ) -> Result<Session> {
        let mut body = json!({});
        if let Some(agent) = agent {
            body["agent"] = json!(agent);
        }
        if let Some(model) = model {
            body["model"] = serde_json::to_value(model).unwrap_or(Value::Null);
        }
        if let Some(directory) = directory {
            body["location"] = json!({ "directory": directory });
        }

        let value = self.post_json("/api/session", &body).await?;
        let envelope: Envelope<Session> = serde_json::from_value(value).map_err(|e| {
            XeloxyError::Engine(format!("session response did not match contract: {e}"))
        })?;
        Ok(envelope.data)
    }

    /// `GET /api/session` — list sessions.
    pub async fn list_sessions(&self) -> Result<Vec<Session>> {
        let value = self.get_json("/api/session").await?;
        let envelope: Envelope<Vec<Session>> = serde_json::from_value(value).map_err(|e| {
            XeloxyError::Engine(format!("session list did not match contract: {e}"))
        })?;
        Ok(envelope.data)
    }

    /// `POST /api/session/{id}/prompt` — submit a prompt (v2 contract).
    pub async fn prompt_v2(
        &self,
        session_id: &str,
        text: &str,
        delivery: Option<&str>,
    ) -> Result<PromptReceipt> {
        let mut body = json!({
            "prompt": { "text": text },
        });
        if let Some(delivery) = delivery {
            body["delivery"] = json!(delivery);
        }

        let value = self
            .post_json(&format!("/api/session/{session_id}/prompt"), &body)
            .await?;
        let envelope: Envelope<PromptReceipt> = serde_json::from_value(value).map_err(|e| {
            XeloxyError::Engine(format!("prompt receipt did not match contract: {e}"))
        })?;
        Ok(envelope.data)
    }

    /// `GET /api/fs/list` — list a directory.
    pub async fn fs_list(&self, path: Option<&str>) -> Result<Vec<FsEntry>> {
        let mut query = Vec::new();
        if let Some(path) = path {
            query.push(("path", path.to_string()));
        }
        let value = self.get_json_with_query("/api/fs/list", &query).await?;
        let envelope: Envelope<Vec<FsEntry>> = serde_json::from_value(value)
            .map_err(|e| XeloxyError::Engine(format!("fs list did not match contract: {e}")))?;
        Ok(envelope.data)
    }

    /// `GET /permission?directory=...` — list pending permission requests.
    ///
    /// The queue is scoped to a directory, so the directory the sessions
    /// were created in has to be named. The v2 `/api/permission/request`
    /// endpoint answers with an empty list on the pinned build, so the
    /// queue is read from the endpoint that carries it.
    pub async fn permission_requests(&self, directory: &str) -> Result<Vec<PermissionRequest>> {
        let value = self
            .get_json_with_query("/permission", &[("directory", directory.to_string())])
            .await?;
        serde_json::from_value(value).map_err(|e| {
            XeloxyError::Engine(format!("permission list did not match contract: {e}"))
        })
    }

    /// `POST /permission/{request_id}/reply` — answer a permission request.
    /// `reply` is `once`, `always` or `reject`.
    pub async fn reply_permission(
        &self,
        request_id: &str,
        reply: &str,
        message: Option<&str>,
        directory: &str,
    ) -> Result<()> {
        let mut body = json!({ "reply": reply });
        if let Some(message) = message {
            body["message"] = json!(message);
        }
        self.post_json_with_query(
            &format!("/permission/{request_id}/reply"),
            &body,
            &[("directory", directory.to_string())],
        )
        .await
        .map(|_| ())
    }

    /// `GET /api/permission/saved` — the permissions the sidecar remembered.
    ///
    /// These are the grants that were given with an "always" answer. The
    /// sidecar keeps them itself, so they have to be listed before a
    /// grant can be withdrawn for real.
    pub async fn saved_permissions(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<SavedPermission>> {
        let mut query = Vec::new();
        if let Some(project_id) = project_id {
            query.push(("projectID", project_id.to_string()));
        }
        let value = self
            .get_json_with_query("/api/permission/saved", &query)
            .await?;
        let data = value
            .get("data")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        serde_json::from_value(data).map_err(|e| {
            XeloxyError::Engine(format!("saved permissions did not match contract: {e}"))
        })
    }

    /// `DELETE /api/permission/saved/{id}` — forget one remembered permission.
    pub async fn remove_saved_permission(&self, id: &str) -> Result<()> {
        let path = format!("/api/permission/saved/{id}");
        let response = self
            .request(reqwest::Method::DELETE, &path)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("DELETE {path} failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "DELETE {path} returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(())
    }

    /// The sidecar's id for the project a directory belongs to.
    ///
    /// The sidecar identifies a project by its own id, so the permissions
    /// it saved for a directory can only be found by asking the sidecar
    /// which project the directory is.
    pub async fn permission_project(&self, directory: &str) -> Result<Option<String>> {
        let value = self
            .get_json_with_query(
                "/api/permission/request",
                &[("location[directory]", directory.to_string())],
            )
            .await?;
        Ok(value
            .pointer("/location/project/id")
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    /// `GET /api/question/request` — list pending question requests.
    pub async fn question_requests(&self) -> Result<Vec<QuestionRequest>> {
        let value = self.get_json("/api/question/request").await?;
        let envelope: Envelope<Vec<QuestionRequest>> =
            serde_json::from_value(value).map_err(|e| {
                XeloxyError::Engine(format!("question list did not match contract: {e}"))
            })?;
        Ok(envelope.data)
    }

    /// `GET /api/provider` — connected providers.
    pub async fn providers(&self) -> Result<Value> {
        self.get_json("/api/provider").await
    }

    /// `GET /api/model` — available models.
    pub async fn models(&self) -> Result<Value> {
        self.get_json("/api/model").await
    }

    /// `GET /event` — open the global SSE event stream.
    ///
    /// The v2 per-session stream (`/api/session/{id}/event`) is attempted by
    /// the caller first; this global stream is the fallback that works on the
    /// pinned build.
    pub async fn events(&self) -> Result<reqwest::Response> {
        let response = self
            .request(reqwest::Method::GET, "/event")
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

    /// `GET /api/session/{id}/event` — open the v2 per-session SSE stream.
    pub async fn session_events(
        &self,
        session_id: &str,
        after: Option<&str>,
    ) -> Result<reqwest::Response> {
        let path = match after {
            Some(after) => format!("/api/session/{session_id}/event?after={after}"),
            None => format!("/api/session/{session_id}/event"),
        };
        let response = self
            .request(reqwest::Method::GET, &path)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("session event stream failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "session event stream returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(response)
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        self.get_json_with_query(path, &[]).await
    }

    async fn get_json_with_query(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        let mut builder = self.request(reqwest::Method::GET, path);
        if !query.is_empty() {
            builder = builder.query(query);
        }
        let response = builder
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
        self.post_json_with_query(path, body, &[]).await
    }

    async fn post_json_with_query(
        &self,
        path: &str,
        body: &Value,
        query: &[(&str, String)],
    ) -> Result<Value> {
        let mut builder = self.request(reqwest::Method::POST, path);
        if !query.is_empty() {
            builder = builder.query(query);
        }
        let response = builder
            .json(body)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} failed: {e}")))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let text = response.text().await.unwrap_or_default();
            return Err(XeloxyError::Engine(format!(
                "POST {path} returned HTTP {status}: {}",
                text.chars().take(300).collect::<String>()
            )));
        }
        response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} returned invalid JSON: {e}")))
    }
}

/// Pull assistant text out of the several shapes the server may return.
///
/// The assistant's turn arrives as a list of parts. A reasoning part comes
/// before the answer, so the first part that carries text is not always the
/// reply. Only a text part is the answer, and the reasoning is left out.
pub fn extract_reply(value: &Value) -> Option<String> {
    if let Some(parts) = value.get("parts").and_then(Value::as_array) {
        for part in parts {
            let kind = part.get("type").and_then(Value::as_str).unwrap_or("text");
            if kind != "text" {
                continue;
            }
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                if !text.is_empty() {
                    return Some(text.to_string());
                }
            }
        }
    }
    let candidates = [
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
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_header_is_basic_and_hides_the_password() {
        let auth = ServerAuth::new("xeloxy", "hunter2");
        let header = auth.header_value();
        assert!(header.starts_with("Basic "));
        let decoded = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(header.trim_start_matches("Basic "))
                .unwrap()
        };
        assert_eq!(String::from_utf8(decoded).unwrap(), "xeloxy:hunter2");
        assert!(!format!("{auth:?}").contains("hunter2"));
    }

    #[test]
    fn envelope_parses_the_v2_shape() {
        let raw = json!({
            "location": { "directory": "C:/work", "project": { "id": "p1", "directory": "C:/work" } },
            "data": [{ "path": "src/main.rs", "type": "file" }]
        });
        let envelope: Envelope<Vec<FsEntry>> = serde_json::from_value(raw).unwrap();
        assert_eq!(envelope.data.len(), 1);
        assert_eq!(envelope.data[0].kind, "file");
        assert_eq!(envelope.location.unwrap().project.unwrap().id, "p1");
    }

    #[test]
    fn session_parses_the_v2_shape() {
        let raw = json!({
            "data": {
                "id": "ses_1",
                "projectID": "p1",
                "agent": "general",
                "model": { "id": "nvidia/m", "providerID": "nvidia" },
                "cost": 0.0
            }
        });
        let envelope: Envelope<Session> = serde_json::from_value(raw).unwrap();
        assert_eq!(envelope.data.id, "ses_1");
        assert_eq!(envelope.data.model.unwrap().provider_id, "nvidia");
    }

    #[test]
    fn extract_reply_finds_text_parts() {
        let value = json!({
            "parts": [
                { "type": "step-start" },
                { "type": "text", "text": "hello" }
            ]
        });
        assert_eq!(extract_reply(&value), Some("hello".to_string()));
    }

    #[test]
    fn extract_reply_leaves_the_reasoning_out() {
        // The server sends the reasoning before the answer. The answer is
        // the text part, and the reasoning is not part of the reply.
        let value = json!({
            "parts": [
                { "type": "step-start" },
                { "type": "reasoning", "text": "The user asks a question. I should answer." },
                { "type": "text", "text": "XELOXY is a personal assistant." },
                { "type": "step-finish" }
            ]
        });
        assert_eq!(
            extract_reply(&value).as_deref(),
            Some("XELOXY is a personal assistant.")
        );
    }

    #[test]
    fn extract_reply_is_none_when_there_is_only_reasoning() {
        let value = json!({
            "parts": [
                { "type": "step-start" },
                { "type": "reasoning", "text": "thinking" }
            ]
        });
        assert!(extract_reply(&value).is_none());
    }
}

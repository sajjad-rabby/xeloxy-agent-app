//! OpenCode API client.
//!
//! The request and response shapes in this module come from the OpenAPI 3.1
//! document served by the OpenCode **V2** build XELOXY runs
//! (`GET /docs/openapi.json`). Nothing here is guessed.
//!
//! Two things about the V2 surface are worth knowing before reading further:
//!
//! * Most reads are **location scoped**. `/api/agent`, `/api/model`,
//!   `/api/provider`, `/api/config`, `/api/form`, `/api/permission/request`
//!   and `/api/fs/list` answer for one directory, named as
//!   `?location[directory]=<absolute path>`. Without it the server answers
//!   for a default location, which is not the one the work happens in.
//! * The **event stream is global**. V2 has no per-session event endpoint;
//!   `GET /api/event` carries every event, and the caller filters by the
//!   session it cares about.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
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
    /// The terminal result of the session, when the server has one.
    #[serde(default)]
    pub outcome: Option<String>,
    /// The session's creation and update times, in server milliseconds.
    #[serde(default)]
    pub time: Option<SessionTime>,
}

/// The times a v2 session reports.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SessionTime {
    pub created: f64,
    pub updated: f64,
    #[serde(default)]
    pub idle: Option<f64>,
    #[serde(default)]
    pub viewed: Option<f64>,
    #[serde(default)]
    pub archived: Option<f64>,
}

/// The opaque cursor that points at the next page of a v2 list.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SessionCursor {
    #[serde(default)]
    pub previous: Option<String>,
    #[serde(default)]
    pub next: Option<String>,
}

/// One page of sessions.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SessionPage {
    #[serde(default)]
    pub data: Vec<Session>,
    #[serde(default)]
    pub cursor: SessionCursor,
}

/// One page of session messages.
///
/// The message union has several deliberately different shapes. The client
/// keeps the raw values so the UI can render only the kinds it understands
/// without making the engine contract depend on a presentation choice.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SessionMessagesPage {
    #[serde(default)]
    pub data: Vec<Value>,
    #[serde(default)]
    pub cursor: SessionCursor,
}

/// One item of the context the server would send the model.
///
/// The list is the authority on what a follow-up turn can see: if an
/// earlier exchange is not in it, the model will not remember it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ContextItem {
    pub id: String,
    /// `user`, `assistant`, `synthetic`, `compaction`, `idle`, and so on.
    #[serde(rename = "type")]
    pub kind: String,
    /// Present on the item kinds that carry plain text.
    #[serde(default)]
    pub text: Option<String>,
}

/// An answer, and when the first of it arrived.
#[derive(Debug, Clone)]
pub struct ReplyTiming {
    /// The answer, when the engine gave one.
    pub text: Option<String>,
    /// How long the first text took to arrive, measured from the start of
    /// the wait for it.
    pub first_text_after: Option<std::time::Duration>,
    /// Whether the person stopped the run before it finished.
    ///
    /// What was said before the stop is kept, so the answer is the part that
    /// was made rather than a failure.
    pub cancelled: bool,
    /// A reasoning trace the model exposed alongside the answer, when the
    /// transport carried one. It is kept apart from the answer so it is never
    /// mistaken for what the model said to the person.
    pub reasoning: Option<String>,
}

/// A pending permission request.
///
/// The shape is the one the sidecar's permission queue serves: the action
/// it wants, and the resources it wants to touch.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PermissionRequest {
    pub id: String,
    #[serde(rename = "sessionID", default)]
    pub session_id: Option<String>,
    /// The permission being asked for, e.g. `edit`, `shell` or
    /// `external_directory`.
    #[serde(default)]
    pub action: String,
    /// The paths or patterns the request covers.
    #[serde(default)]
    pub resources: Vec<String>,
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
///
/// V2 asks a question as a **form**: a titled set of fields the person
/// fills in. The form is answered through the session it belongs to.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct QuestionRequest {
    pub id: String,
    #[serde(rename = "sessionID", default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub fields: Value,
}

/// One entry of a directory listing.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FsEntry {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// The reply to a prompt submission.
///
/// V2 answers a prompt with the message it admitted into the session's
/// inbox. The answer itself arrives on the event stream.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PromptReceipt {
    pub id: String,
    #[serde(rename = "sessionID", default)]
    pub session_id: String,
    #[serde(default)]
    pub delivery: String,
    #[serde(rename = "time", default)]
    pub time: Value,
}

/// Async client over the OpenCode v2 API.
#[derive(Debug, Clone)]
pub struct EngineClient {
    http: reqwest::Client,
    /// A client for the event stream.
    ///
    /// The stream is open for as long as the answer takes to come, and the
    /// ordinary request timeout would end it mid-answer. This client has
    /// no total timeout; the caller bounds the wait itself.
    stream_http: reqwest::Client,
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
        let stream_http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .unwrap_or_default();
        Self {
            http,
            stream_http,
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

    /// `GET /api/info` â€” the server's own description of itself.
    ///
    /// Returns the reported server version on success.
    pub async fn api_health(&self) -> Result<Option<String>> {
        let response = self
            .request(reqwest::Method::GET, "/api/info")
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("api info request failed: {e}")))?;

        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(XeloxyError::Engine(
                "api info requires authentication (HTTP 401)".into(),
            ));
        }
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "api info returned HTTP {}",
                response.status().as_u16()
            )));
        }

        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("api info returned invalid JSON: {e}")))?;

        Ok(value
            .get("version")
            .and_then(Value::as_str)
            .map(|version| version.to_string()))
    }

    /// `GET /openapi.json` â€” the server's own OpenAPI document.
    ///
    /// Used to validate that the server documents the surface the client
    /// calls, instead of assuming it does.
    pub async fn fetch_openapi(&self) -> Result<Value> {
        self.get_json("/openapi.json").await
    }

    /// `true` when the server answers with ANY http status.
    ///
    /// A `401` proves a process is listening; it does not prove the API is
    /// authenticated or usable.
    pub async fn reachable(&self) -> Result<bool> {
        let response = self
            .request(reqwest::Method::GET, "/api/info")
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("reachability request failed: {e}")))?;
        let _ = response.status();
        Ok(true)
    }

    /// The query that scopes a read to one directory.
    ///
    /// V2 resolves every read against a location. Without this the server
    /// answers for a default location, which is not where the work happens.
    fn location_query(directory: Option<&str>) -> Vec<(&'static str, String)> {
        directory
            .map(|directory| vec![("location[directory]", directory.to_string())])
            .unwrap_or_default()
    }

    /// `POST /api/session` â€” create a session.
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

    /// `POST /api/session` â€” create a session under an id we chose.
    ///
    /// XELOXY mints the id so the mapping from its conversation to the
    /// engine session survives a sidecar restart: the record names the
    /// session it wants back, instead of hoping a fresh id is adopted.
    pub async fn create_session_with_id(
        &self,
        session_id: &str,
        agent: Option<&str>,
        model: Option<&ModelRef>,
        directory: Option<&str>,
    ) -> Result<Session> {
        let mut body = json!({ "id": session_id });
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

    /// `GET /api/session/{id}` â€” one session, or `None` when it is gone.
    ///
    /// A recorded session id can outlive the session: the sidecar keeps
    /// sessions in memory, so a restart empties them. A missing session is
    /// not a failure here; it is the signal to create it again and put the
    /// conversation back into it.
    pub async fn session(&self, session_id: &str) -> Result<Option<Session>> {
        let path = format!("/api/session/{session_id}");
        let response = self
            .request(reqwest::Method::GET, &path)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("GET {path} failed: {e}")))?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "GET {path} returned HTTP {}",
                response.status().as_u16()
            )));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("GET {path} returned invalid JSON: {e}")))?;
        let envelope: Envelope<Session> = serde_json::from_value(value).map_err(|e| {
            XeloxyError::Engine(format!("session response did not match contract: {e}"))
        })?;
        Ok(Some(envelope.data))
    }

    /// `GET /api/session/{id}/context` â€” what the server would send the model.
    pub async fn context(&self, session_id: &str) -> Result<Vec<ContextItem>> {
        let path = format!("/api/session/{session_id}/context");
        let value = self.get_json(&path).await?;
        let envelope: Envelope<Vec<ContextItem>> = serde_json::from_value(value)
            .map_err(|e| XeloxyError::Engine(format!("context did not match contract: {e}")))?;
        Ok(envelope.data)
    }

    /// `POST /api/session/{id}/synthetic` â€” put a line into the session's
    /// context that no model call produced.
    ///
    /// This is how a recreated session is given the conversation it lost:
    /// the transcript is restored as context, marked as restored rather
    /// than passed off as something the model said.
    pub async fn synthetic(&self, session_id: &str, text: &str) -> Result<()> {
        let path = format!("/api/session/{session_id}/synthetic");
        self.post_json(&path, &json!({ "text": text })).await?;
        Ok(())
    }

    /// `POST /api/session/{id}/model` â€” change the model a session runs on.
    ///
    /// A reused session keeps the model it was created with, so the choice
    /// made in the conversation has to be carried onto it. Without this a
    /// person could pick another model and keep getting answers from the
    /// first one.
    pub async fn set_session_model(&self, session_id: &str, model: &ModelRef) -> Result<()> {
        let path = format!("/api/session/{session_id}/model");
        let body = json!({ "model": serde_json::to_value(model).unwrap_or(Value::Null) });
        self.post_json(&path, &body).await?;
        Ok(())
    }

    /// `POST /api/session/{id}/interrupt` — stop the work in a session.
    ///
    /// This is how a person stops a run that is taking too long. The engine
    /// stops working on it instead of finishing into the void. The server
    /// says whether it actually interrupted the session.
    pub async fn interrupt(&self, session_id: &str) -> Result<bool> {
        let path = format!("/api/session/{session_id}/interrupt");
        let response = self
            .request(reqwest::Method::POST, &path)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "POST {path} returned HTTP {}",
                response.status().as_u16()
            )));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} returned invalid JSON: {e}")))?;
        Ok(value
            .get("interrupted")
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    /// `GET /api/session` — list every session the server knows about.
    pub async fn list_sessions(&self) -> Result<Vec<Session>> {
        Ok(self.list_sessions_page(None, None, None).await?.data)
    }

    /// `GET /api/session` — list one page of sessions.
    ///
    /// `parent_id` is the exact child filter documented by V2. The limit
    /// bounds one page, and the opaque cursor continues from the page the
    /// server returned before it.
    pub async fn list_sessions_page(
        &self,
        parent_id: Option<&str>,
        limit: Option<u32>,
        cursor: Option<&str>,
    ) -> Result<SessionPage> {
        let mut query = Vec::new();
        if let Some(parent_id) = parent_id {
            query.push(("parentID", parent_id.to_string()));
        }
        if let Some(limit) = limit {
            query.push(("limit", limit.to_string()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor.to_string()));
        }
        let value = self.get_json_with_query("/api/session", &query).await?;
        serde_json::from_value(value)
            .map_err(|e| XeloxyError::Engine(format!("session list did not match contract: {e}")))
    }

    /// `GET /api/session/active` — the foreground sessions that are running.
    pub async fn active_sessions(&self) -> Result<Vec<String>> {
        let value = self.get_json("/api/session/active").await?;
        let mut sessions = value
            .get("data")
            .and_then(Value::as_object)
            .map(|sessions| sessions.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        sessions.sort();
        Ok(sessions)
    }

    /// `GET /api/session/{id}/permission` — pending permissions for one
    /// session.
    pub async fn session_permissions(&self, session_id: &str) -> Result<Vec<PermissionRequest>> {
        let path = format!("/api/session/{session_id}/permission");
        let value = self.get_json(&path).await?;
        let envelope: Envelope<Vec<PermissionRequest>> =
            serde_json::from_value(value).map_err(|e| {
                XeloxyError::Engine(format!(
                    "session permission list did not match contract: {e}"
                ))
            })?;
        Ok(envelope.data)
    }

    /// `GET /api/session/{id}/form` — pending forms for one session.
    pub async fn session_forms(&self, session_id: &str) -> Result<Vec<QuestionRequest>> {
        let path = format!("/api/session/{session_id}/form");
        let value = self.get_json(&path).await?;
        let envelope: Envelope<Vec<QuestionRequest>> =
            serde_json::from_value(value).map_err(|e| {
                XeloxyError::Engine(format!("session form list did not match contract: {e}"))
            })?;
        Ok(envelope.data)
    }

    /// `GET /api/session/{id}/message` — one page of a session transcript.
    pub async fn session_messages(
        &self,
        session_id: &str,
        limit: Option<u32>,
        cursor: Option<&str>,
    ) -> Result<SessionMessagesPage> {
        let mut query = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit", limit.to_string()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor.to_string()));
        }
        let path = format!("/api/session/{session_id}/message");
        let value = self.get_json_with_query(&path, &query).await?;
        serde_json::from_value(value).map_err(|e| {
            XeloxyError::Engine(format!("session message list did not match contract: {e}"))
        })
    }

    /// `POST /api/session/{id}/prompt` â€” submit a prompt.
    pub async fn prompt_v2(
        &self,
        session_id: &str,
        text: &str,
        delivery: Option<&str>,
    ) -> Result<PromptReceipt> {
        let mut body = json!({ "text": text });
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

    /// `POST /api/session/{id}/agent` â€” choose the agent a session runs as.
    ///
    /// The agent named when the session was created is recorded, but the
    /// agent's own prompt is only applied once the switch has been made.
    /// Without this call the session runs the default agent instead.
    pub async fn set_session_agent(&self, session_id: &str, agent: &str) -> Result<()> {
        let path = format!("/api/session/{session_id}/agent");
        let response = self
            .request(reqwest::Method::POST, &path)
            .json(&json!({ "agent": agent }))
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "POST {path} returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(())
    }

    /// `GET /api/fs/list` â€” list a directory.
    pub async fn fs_list(
        &self,
        directory: Option<&str>,
        path: Option<&str>,
    ) -> Result<Vec<FsEntry>> {
        let mut query = Self::location_query(directory);
        if let Some(path) = path {
            query.push(("path", path.to_string()));
        }
        let value = self.get_json_with_query("/api/fs/list", &query).await?;
        let envelope: Envelope<Vec<FsEntry>> = serde_json::from_value(value)
            .map_err(|e| XeloxyError::Engine(format!("fs list did not match contract: {e}")))?;
        Ok(envelope.data)
    }

    /// `GET /api/permission/request` â€” list pending permission requests.
    ///
    /// The queue is scoped to a location, so the directory the sessions
    /// were created in has to be named.
    pub async fn permission_requests(&self, directory: &str) -> Result<Vec<PermissionRequest>> {
        let value = self
            .get_json_with_query(
                "/api/permission/request",
                &Self::location_query(Some(directory)),
            )
            .await?;
        let envelope: Envelope<Vec<PermissionRequest>> =
            serde_json::from_value(value).map_err(|e| {
                XeloxyError::Engine(format!("permission list did not match contract: {e}"))
            })?;
        Ok(envelope.data)
    }

    /// `POST /api/session/{session}/permission/{request}/reply` â€” answer a
    /// permission request. `decision` is `once`, `always` or `reject`.
    pub async fn reply_permission(
        &self,
        session_id: &str,
        request_id: &str,
        decision: &str,
        message: Option<&str>,
    ) -> Result<()> {
        let path = format!("/api/session/{session_id}/permission/{request_id}/reply");
        let mut body = json!({ "decision": decision });
        if let Some(message) = message {
            body["message"] = json!(message);
        }
        let response = self
            .request(reqwest::Method::POST, &path)
            .json(&body)
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("POST {path} failed: {e}")))?;
        if !response.status().is_success() {
            return Err(XeloxyError::Engine(format!(
                "POST {path} returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(())
    }

    /// `GET /api/permission/saved` â€” the permissions the sidecar remembered.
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

    /// `DELETE /api/permission/saved/{id}` â€” forget one remembered permission.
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
            .get_json_with_query("/api/location", &Self::location_query(Some(directory)))
            .await?;
        Ok(value
            .pointer("/project/id")
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    /// `GET /api/form` â€” list the questions the person still has to answer.
    pub async fn question_requests(&self, directory: Option<&str>) -> Result<Vec<QuestionRequest>> {
        let value = self
            .get_json_with_query("/api/form", &Self::location_query(directory))
            .await?;
        let envelope: Envelope<Vec<QuestionRequest>> =
            serde_json::from_value(value).map_err(|e| {
                XeloxyError::Engine(format!("question list did not match contract: {e}"))
            })?;
        Ok(envelope.data)
    }

    /// `GET /api/provider` â€” connected providers.
    pub async fn providers(&self, directory: Option<&str>) -> Result<Value> {
        self.get_json_with_query("/api/provider", &Self::location_query(directory))
            .await
    }

    /// `GET /api/model` â€” available models.
    ///
    /// This is the reliable picture of what the engine can serve. The
    /// provider list is not: it can answer with an empty list while the
    /// models are there and working.
    pub async fn models(&self, directory: Option<&str>) -> Result<Value> {
        self.get_json_with_query("/api/model", &Self::location_query(directory))
            .await
    }

    /// `GET /api/event` â€” open the global SSE event stream.
    ///
    /// V2 has no per-session event endpoint. Every event arrives here, and
    /// the caller keeps the ones that belong to the session it is showing.
    ///
    /// The stream is opened **before** the message is sent, so that no
    /// event is missed: the answer arrives on the stream, and a stream
    /// opened afterwards has already missed it.
    pub async fn open_events(&self) -> Result<reqwest::Response> {
        let mut builder = self
            .stream_http
            .get(format!("{}{}", self.base_url, "/api/event"));
        if let Some(auth) = &self.auth {
            builder = builder.header("Authorization", auth.header_value());
        }
        let response = builder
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

    /// Read the assistant's answer for one session from an open event
    /// stream.
    ///
    /// Only the events of the named session are read; the stream carries
    /// every session's events.
    ///
    /// The V2 server ends a run with `session.execution.succeeded` (or
    /// `session.execution.failed`). The answer itself arrives earlier, on
    /// `session.text.delta` and `session.text.ended`. Waiting for an event
    /// the server does not send is what made a run take the whole timeout,
    /// so the execution event is what ends the wait.
    ///
    /// Returns `None` when the session went idle without an answer, which
    /// is not the same as an empty answer: it means the model behind the
    /// session did not produce one.
    pub async fn read_reply(
        &self,
        stream: reqwest::Response,
        session_id: &str,
        timeout: std::time::Duration,
    ) -> Result<Option<String>> {
        Ok(self
            .read_reply_with_timing(stream, session_id, timeout)
            .await?
            .text)
    }

    /// The answer, and how long the first of it took to arrive.
    ///
    /// The wait is measured from the moment the reading starts, so the
    /// caller adds the time the prompt itself took to get the time from the
    /// question to the first word of the answer.
    pub async fn read_reply_with_timing(
        &self,
        stream: reqwest::Response,
        session_id: &str,
        timeout: std::time::Duration,
    ) -> Result<ReplyTiming> {
        let mut ignore = |_: &str| {};
        self.read_reply_streaming_with_timing(stream, session_id, timeout, None, &mut ignore)
            .await
    }

    /// The answer, and how long the first of it took to arrive, with every
    /// fragment handed over as it arrives.
    ///
    /// The callback is called with each piece of the answer while the answer
    /// is still being made, so the person can read it as it comes. The
    /// finished answer is still returned whole: the fragments are a view of
    /// it, not a replacement for it.
    ///
    /// A token can be given to stop the wait. The wait for the next piece is
    /// cut short when the token is cancelled, and what was said before the
    /// stop is returned with `cancelled` set, so a stopped run is not
    /// mistaken for a failed one.
    pub async fn read_reply_streaming_with_timing(
        &self,
        mut stream: reqwest::Response,
        session_id: &str,
        timeout: std::time::Duration,
        cancel: Option<&CancellationToken>,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<ReplyTiming> {
        let mut answer = String::new();
        let mut buffer = String::new();
        let started = tokio::time::Instant::now();
        let deadline = started + timeout;
        let mut first_text_after = None;
        let mut reasoning: Option<String> = None;

        while tokio::time::Instant::now() < deadline {
            // The wait for the next piece can be cut short, so a stop reaches
            // the run instead of waiting for the whole answer.
            let chunk = match cancel {
                Some(token) => {
                    tokio::select! {
                        biased;
                        _ = token.cancelled() => {
                            return Ok(ReplyTiming {
                                text: if answer.trim().is_empty() { None } else { Some(answer) },
                                first_text_after,
                                cancelled: true,
                                reasoning,
                            });
                        }
                        result = tokio::time::timeout(std::time::Duration::from_secs(5), stream.chunk()) => result,
                    }
                }
                None => {
                    tokio::time::timeout(std::time::Duration::from_secs(5), stream.chunk()).await
                }
            };
            let chunk = match chunk {
                Ok(Ok(Some(bytes))) => bytes,
                Ok(Ok(None)) => break,
                Ok(Err(err)) => {
                    return Err(XeloxyError::Engine(format!(
                        "event stream failed while waiting for the answer: {err}"
                    )))
                }
                Err(_) => continue,
            };
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(index) = buffer.find('\n') {
                let line = buffer[..index].trim_end().to_string();
                buffer = buffer[index + 1..].to_string();
                let Some(payload) = line.strip_prefix("data:") else {
                    continue;
                };
                let Ok(event) = serde_json::from_str::<Value>(payload.trim()) else {
                    continue;
                };
                if event.pointer("/data/sessionID").and_then(Value::as_str) != Some(session_id) {
                    continue;
                }
                match event.get("type").and_then(Value::as_str).unwrap_or("") {
                    "session.text.delta" => {
                        if let Some(delta) = event.pointer("/data/delta").and_then(Value::as_str) {
                            if first_text_after.is_none() {
                                first_text_after = Some(started.elapsed());
                            }
                            answer.push_str(delta);
                            on_delta(delta);
                        }
                    }
                    "session.text.ended" => {
                        if let Some(text) = event.pointer("/data/text").and_then(Value::as_str) {
                            if first_text_after.is_none() {
                                first_text_after = Some(started.elapsed());
                            }
                            answer = text.to_string();
                        }
                        // A transport that carries the finished turn's parts
                        // can give us the reasoning alongside the answer.
                        if reasoning.is_none() {
                            reasoning = event.pointer("/data/parts").and_then(extract_reasoning);
                        }
                    }
                    // The V2 server ends a run with an execution event. The
                    // answer is already complete when it arrives, so the
                    // wait ends here instead of running to the deadline.
                    // `session.idle` is kept for builds that still send it.
                    "session.execution.succeeded" | "session.idle" => {
                        return Ok(ReplyTiming {
                            text: if answer.trim().is_empty() {
                                None
                            } else {
                                Some(answer)
                            },
                            first_text_after,
                            cancelled: false,
                            reasoning,
                        });
                    }
                    "session.execution.failed" | "session.error" => {
                        return Err(XeloxyError::Engine(failure_reason(&event)));
                    }
                    _ => {}
                }
            }
        }
        Ok(ReplyTiming {
            text: if answer.trim().is_empty() {
                None
            } else {
                Some(answer)
            },
            first_text_after,
            cancelled: false,
            reasoning,
        })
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
        let response = self
            .request(reqwest::Method::POST, path)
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

/// The reason a failed run gives, read from the event that reported it.
///
/// The server puts the reason in a few places depending on the failure, so
/// each one is tried and a plain sentence is used when none of them fits.
fn failure_reason(event: &Value) -> String {
    for pointer in [
        "/data/error/message",
        "/data/error",
        "/data/reason",
        "/data/outcome",
    ] {
        if let Some(text) = event.pointer(pointer).and_then(Value::as_str) {
            let text = text.trim();
            if !text.is_empty() {
                return format!("the engine reported an error while answering: {text}");
            }
        }
    }
    "the engine reported an error while answering".to_string()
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

/// Pull a reasoning trace out of the parts of a turn.
///
/// A model that exposes its thinking sends it as a `reasoning` part before
/// the text answer. The answer is kept separate; this finds only the trace,
/// so the interface can show it when the person asked for it without ever
/// speaking it as the answer.
pub fn extract_reasoning(value: &Value) -> Option<String> {
    let parts = value.as_array().or_else(|| {
        value
            .get("parts")
            .and_then(Value::as_array)
            .or_else(|| value.pointer("/message/parts").and_then(Value::as_array))
            .or_else(|| value.pointer("/info/parts").and_then(Value::as_array))
    })?;
    let mut trace = String::new();
    for part in parts {
        let kind = part.get("type").and_then(Value::as_str).unwrap_or("text");
        if kind != "reasoning" {
            continue;
        }
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            if !text.is_empty() {
                if !trace.is_empty() {
                    trace.push('\n');
                }
                trace.push_str(text);
            }
        }
    }
    (!trace.is_empty()).then_some(trace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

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

    #[test]
    fn extract_reasoning_finds_the_trace_and_leaves_the_answer() {
        let value = json!({
            "parts": [
                { "type": "step-start" },
                { "type": "reasoning", "text": "First I check the question." },
                { "type": "reasoning", "text": "Then I answer." },
                { "type": "text", "text": "The answer." }
            ]
        });
        assert_eq!(
            extract_reasoning(&value).as_deref(),
            Some("First I check the question.\nThen I answer.")
        );
    }

    #[test]
    fn extract_reasoning_is_none_when_there_is_no_trace() {
        let value = json!({
            "parts": [
                { "type": "text", "text": "Just the answer." }
            ]
        });
        assert!(extract_reasoning(&value).is_none());
        assert!(extract_reasoning(&json!([])).is_none());
    }

    /// A tiny server that answers with an event stream.
    ///
    /// The stream carries the pieces of an answer and then the event that
    /// ends the run, which is what the client reads. The connection is held
    /// open for a moment afterwards, so a test can see what happens when the
    /// engine is still working.
    async fn serve_events(body: String) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let address = listener.local_addr().expect("the address");
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("a connection");
            let mut request = [0u8; 1024];
            let _ = socket.read(&mut request).await;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}"
            );
            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.flush().await;
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        });
        format!("http://{address}")
    }

    /// The pieces of an answer are handed over as they arrive.
    ///
    /// The person reads the answer while the engine is still making it, so
    /// the finished answer is still returned whole and the pieces are a
    /// view of it.
    #[tokio::test]
    async fn the_pieces_of_an_answer_arrive_while_it_is_being_made() {
        let body = concat!(
            "data: {\"type\":\"session.text.delta\",\"data\":{\"sessionID\":\"ses_1\",\"delta\":\"Hel\"}}\n\n",
            "data: {\"type\":\"session.text.delta\",\"data\":{\"sessionID\":\"ses_1\",\"delta\":\"lo\"}}\n\n",
            "data: {\"type\":\"session.execution.succeeded\",\"data\":{\"sessionID\":\"ses_1\"}}\n\n",
        );
        let base = serve_events(body.to_string()).await;
        let client = EngineClient::new(base);
        let stream = client.open_events().await.expect("the stream opens");

        let mut pieces = Vec::new();
        let timing = client
            .read_reply_streaming_with_timing(
                stream,
                "ses_1",
                std::time::Duration::from_secs(5),
                None,
                &mut |text| pieces.push(text.to_string()),
            )
            .await
            .expect("the answer is read");

        assert_eq!(pieces, vec!["Hel".to_string(), "lo".to_string()]);
        assert_eq!(timing.text.as_deref(), Some("Hello"));
        assert!(timing.first_text_after.is_some());
        assert!(!timing.cancelled);
    }

    /// The pieces of another session are not this session's answer.
    #[tokio::test]
    async fn the_pieces_of_another_session_are_left_alone() {
        let body = concat!(
            "data: {\"type\":\"session.text.delta\",\"data\":{\"sessionID\":\"ses_other\",\"delta\":\"no\"}}\n\n",
            "data: {\"type\":\"session.execution.succeeded\",\"data\":{\"sessionID\":\"ses_1\"}}\n\n",
        );
        let base = serve_events(body.to_string()).await;
        let client = EngineClient::new(base);
        let stream = client.open_events().await.expect("the stream opens");

        let mut pieces = Vec::new();
        let timing = client
            .read_reply_streaming_with_timing(
                stream,
                "ses_1",
                std::time::Duration::from_secs(5),
                None,
                &mut |text| pieces.push(text.to_string()),
            )
            .await
            .expect("the answer is read");

        assert!(pieces.is_empty(), "the other session's piece was not taken");
        assert_eq!(timing.text, None);
    }

    /// A stop cuts the wait short and keeps what was said.
    ///
    /// The engine is still working when the person stops the run, so the
    /// answer is the part that was made. The run is not a failure, and the
    /// wait does not run to the timeout.
    #[tokio::test]
    async fn a_stop_keeps_the_part_that_was_made() {
        let body = "data: {\"type\":\"session.text.delta\",\"data\":{\"sessionID\":\"ses_1\",\"delta\":\"Half\"}}\n\n";
        let base = serve_events(body.to_string()).await;
        let client = EngineClient::new(base);
        let stream = client.open_events().await.expect("the stream opens");

        let cancel = CancellationToken::new();
        let stopper = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            stopper.cancel();
        });

        let mut pieces = Vec::new();
        let timing = client
            .read_reply_streaming_with_timing(
                stream,
                "ses_1",
                std::time::Duration::from_secs(30),
                Some(&cancel),
                &mut |text| pieces.push(text.to_string()),
            )
            .await
            .expect("the answer is read");

        assert!(timing.cancelled, "the run was stopped");
        assert_eq!(timing.text.as_deref(), Some("Half"));
        assert_eq!(pieces, vec!["Half".to_string()]);
    }
}

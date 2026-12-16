//! Slack Web API client.
//!
//! Only the operations XELOXY actually needs are implemented. Every call
//! carries the bot token in the `Authorization` header; the token is never
//! logged, never placed in a URL and never returned to the frontend.

use serde::{Deserialize, Serialize};

use crate::slack::oauth::{slack_origin, SlackOAuthError};

/// A Slack channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackChannel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub num_members: Option<u32>,
    #[serde(default)]
    pub topic: Option<SlackTopic>,
}

/// A channel topic.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackTopic {
    #[serde(default)]
    pub value: String,
}

/// A Slack message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackMessage {
    /// The message timestamp, used as the thread anchor.
    pub ts: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub bot_id: Option<String>,
    #[serde(default)]
    pub thread_ts: Option<String>,
    #[serde(default)]
    pub reply_count: Option<u32>,
    #[serde(default)]
    pub subtype: Option<String>,
}

/// A Slack user profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackUser {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub real_name: Option<String>,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub profile: Option<SlackUserProfile>,
}

/// The display part of a Slack profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackUserProfile {
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub real_name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

/// A file uploaded to Slack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackFile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

/// Errors raised by the Slack Web API.
#[derive(Debug, thiserror::Error)]
pub enum SlackApiError {
    #[error("slack transport error: {0}")]
    Transport(String),

    #[error("slack returned http {0}")]
    Http(u16),

    #[error("slack response could not be parsed: {0}")]
    Protocol(String),

    #[error("slack refused the request: {0}")]
    Api(String),

    #[error("slack response did not contain the expected field: {0}")]
    MissingField(String),
}

impl From<SlackApiError> for SlackOAuthError {
    fn from(value: SlackApiError) -> Self {
        match value {
            SlackApiError::Transport(msg) => SlackOAuthError::Transport(msg),
            SlackApiError::Http(code) => SlackOAuthError::Http(code),
            SlackApiError::Protocol(msg) => SlackOAuthError::Protocol(msg),
            SlackApiError::Api(msg) => SlackOAuthError::Api(msg),
            SlackApiError::MissingField(field) => {
                SlackOAuthError::Protocol(format!("missing field `{field}`"))
            }
        }
    }
}

/// A thin client over the Slack Web API.
#[derive(Clone)]
pub struct SlackClient {
    http: reqwest::Client,
    base_url: String,
    token: String,
}

impl std::fmt::Debug for SlackClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlackClient")
            .field("base_url", &self.base_url)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl SlackClient {
    /// Build a client for the given API base and token.
    pub fn new(base_url: impl Into<String>, token: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self {
            http,
            // Normalised to the origin: production passes
            // `https://slack.com/api`, the mock passes its origin, and
            // method paths are appended as `/api/{method}` either way.
            base_url: slack_origin(&base_url.into()),
            token: token.into(),
        }
    }

    /// The API base this client talks to.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The full URL of one Web API method.
    pub(crate) fn method_url(&self, method: &str) -> String {
        format!("{}/api/{method}", slack_origin(&self.base_url))
    }

    /// List the channels the bot can see.
    pub async fn list_channels(&self, limit: u32) -> Result<Vec<SlackChannel>, SlackApiError> {
        let value = self
            .get(
                "conversations.list",
                &[
                    ("types", "public_channel,private_channel".to_string()),
                    ("limit", limit.to_string()),
                    ("exclude_archived", "true".to_string()),
                ],
            )
            .await?;
        let channels = value
            .get("channels")
            .and_then(|c| c.as_array())
            .ok_or_else(|| SlackApiError::MissingField("channels".into()))?;
        serde_json::from_value(serde_json::Value::Array(channels.clone()))
            .map_err(|e| SlackApiError::Protocol(e.to_string()))
    }

    /// Read recent messages from a channel.
    pub async fn channel_history(
        &self,
        channel: &str,
        limit: u32,
    ) -> Result<Vec<SlackMessage>, SlackApiError> {
        let value = self
            .get(
                "conversations.history",
                &[
                    ("channel", channel.to_string()),
                    ("limit", limit.to_string()),
                ],
            )
            .await?;
        let messages = value
            .get("messages")
            .and_then(|m| m.as_array())
            .ok_or_else(|| SlackApiError::MissingField("messages".into()))?;
        serde_json::from_value(serde_json::Value::Array(messages.clone()))
            .map_err(|e| SlackApiError::Protocol(e.to_string()))
    }

    /// Read the replies in a thread.
    pub async fn thread_replies(
        &self,
        channel: &str,
        thread_ts: &str,
    ) -> Result<Vec<SlackMessage>, SlackApiError> {
        let value = self
            .get(
                "conversations.replies",
                &[
                    ("channel", channel.to_string()),
                    ("ts", thread_ts.to_string()),
                ],
            )
            .await?;
        let messages = value
            .get("messages")
            .and_then(|m| m.as_array())
            .ok_or_else(|| SlackApiError::MissingField("messages".into()))?;
        serde_json::from_value(serde_json::Value::Array(messages.clone()))
            .map_err(|e| SlackApiError::Protocol(e.to_string()))
    }

    /// Look up one member.
    pub async fn lookup_user(&self, user: &str) -> Result<SlackUser, SlackApiError> {
        let value = self
            .get("users.info", &[("user", user.to_string())])
            .await?;
        let user = value
            .get("user")
            .ok_or_else(|| SlackApiError::MissingField("user".into()))?;
        serde_json::from_value(user.clone()).map_err(|e| SlackApiError::Protocol(e.to_string()))
    }

    /// Post a message to a channel.
    pub async fn post_message(
        &self,
        channel: &str,
        text: &str,
        thread_ts: Option<&str>,
    ) -> Result<SlackMessage, SlackApiError> {
        let mut form = vec![("channel", channel.to_string()), ("text", text.to_string())];
        if let Some(ts) = thread_ts {
            form.push(("thread_ts", ts.to_string()));
        }

        let value = self.post_form("chat.postMessage", &form).await?;
        let message = value
            .get("message")
            .ok_or_else(|| SlackApiError::MissingField("message".into()))?;
        serde_json::from_value(message.clone()).map_err(|e| SlackApiError::Protocol(e.to_string()))
    }

    /// Upload a file into a channel.
    pub async fn upload_file(
        &self,
        channel: &str,
        filename: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<SlackFile, SlackApiError> {
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(filename.to_string())
            .mime_str(content_type)
            .map_err(|e| SlackApiError::Protocol(e.to_string()))?;

        let form = reqwest::multipart::Form::new()
            .text("channels", channel.to_string())
            .part("file", part);

        let response = self
            .http
            .post(self.method_url("files.upload"))
            .header("Authorization", format!("Bearer {}", self.token))
            .multipart(form)
            .send()
            .await
            .map_err(|e| SlackApiError::Transport(e.to_string()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| SlackApiError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(SlackApiError::Http(status.as_u16()));
        }

        let value: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| SlackApiError::Protocol(e.to_string()))?;
        if value.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(SlackApiError::Api(
                value
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown_error")
                    .to_string(),
            ));
        }

        let file = value
            .get("file")
            .ok_or_else(|| SlackApiError::MissingField("file".into()))?;
        serde_json::from_value(file.clone()).map_err(|e| SlackApiError::Protocol(e.to_string()))
    }

    async fn get(
        &self,
        method: &str,
        query: &[(&str, String)],
    ) -> Result<serde_json::Value, SlackApiError> {
        let response = self
            .http
            .get(self.method_url(method))
            .header("Authorization", format!("Bearer {}", self.token))
            .query(query)
            .send()
            .await
            .map_err(|e| SlackApiError::Transport(e.to_string()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| SlackApiError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(SlackApiError::Http(status.as_u16()));
        }

        parse_ok(&body)
    }

    async fn post_form(
        &self,
        method: &str,
        form: &[(&str, String)],
    ) -> Result<serde_json::Value, SlackApiError> {
        let response = self
            .http
            .post(self.method_url(method))
            .header("Authorization", format!("Bearer {}", self.token))
            .form(form)
            .send()
            .await
            .map_err(|e| SlackApiError::Transport(e.to_string()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| SlackApiError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(SlackApiError::Http(status.as_u16()));
        }

        parse_ok(&body)
    }
}

/// Parse a Slack response body and turn `ok: false` into an error.
fn parse_ok(body: &str) -> Result<serde_json::Value, SlackApiError> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| SlackApiError::Protocol(e.to_string()))?;
    if value.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return Err(SlackApiError::Api(
            value
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown_error")
                .to_string(),
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_debug_never_leaks_the_token() {
        let token = crate::test_support::fixture_slack_token();
        let client = SlackClient::new("https://slack.com/api", token.clone());
        let rendered = format!("{client:?}");
        assert!(!rendered.contains(&token));
        assert!(rendered.contains("redacted"));
    }

    #[test]
    fn every_base_convention_produces_the_production_method_url() {
        for base in [
            "https://slack.com",
            "https://slack.com/",
            "https://slack.com/api",
            "https://slack.com/api/",
            "https://slack.com/oauth",
        ] {
            let client = SlackClient::new(base, "token");
            assert_eq!(
                client.method_url("conversations.list"),
                "https://slack.com/api/conversations.list",
                "base {base}"
            );
        }
    }

    #[test]
    fn a_mock_origin_base_is_left_alone() {
        let client = SlackClient::new("http://127.0.0.1:49152", "token");
        assert_eq!(
            client.method_url("conversations.list"),
            "http://127.0.0.1:49152/api/conversations.list"
        );
    }

    #[test]
    fn parse_ok_reports_the_slack_error_code() {
        let err = parse_ok(r#"{"ok":false,"error":"invalid_auth"}"#).unwrap_err();
        match err {
            SlackApiError::Api(code) => assert_eq!(code, "invalid_auth"),
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn parse_ok_accepts_a_successful_body() {
        let value = parse_ok(r#"{"ok":true,"channels":[]}"#).unwrap();
        assert_eq!(value.get("ok").and_then(|v| v.as_bool()), Some(true));
    }
}

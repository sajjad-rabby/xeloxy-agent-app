//! Slack OAuth 2.0 installation flow.
//!
//! Slack's "installation flow" is the OAuth 2.0 flow with the
//! `oauth.v2.access` token endpoint. XELOXY:
//!
//! 1. builds the authorisation URL with an explicit scope set and a CSRF
//!    `state` value,
//! 2. receives the `code` on the redirect,
//! 3. exchanges it for a bot token,
//! 4. stores the token in the OS credential vault — never on disk, never in
//!    the frontend, never in a log line.
//!
//! The client secret is held in a struct whose `Debug` implementation is
//! manual, so a stray `{:?}` cannot leak it.

use serde::{Deserialize, Serialize};

use crate::slack::scopes;

/// Default Slack OAuth endpoints.
pub const DEFAULT_OAUTH_BASE: &str = "https://slack.com/oauth";
pub const DEFAULT_API_BASE: &str = "https://slack.com/api";

/// Reduce a Slack base URL to its origin.
///
/// Callers name the base three ways: the origin (`https://slack.com`), the
/// Web API base (`https://slack.com/api`) and the OAuth base
/// (`https://slack.com/oauth`). Every endpoint path is appended to the
/// origin, so a trailing `/api` or `/oauth` segment is stripped here;
/// without this, a production base produced `…/api/api/conversations.list`
/// and every call 404ed. A mock or proxy base (an origin, possibly with a
/// path prefix) passes through unchanged.
pub(crate) fn slack_origin(base: &str) -> String {
    let mut origin = base.trim().trim_end_matches('/');
    loop {
        if let Some(stripped) = origin.strip_suffix("/api") {
            origin = stripped.trim_end_matches('/');
        } else if let Some(stripped) = origin.strip_suffix("/oauth") {
            origin = stripped.trim_end_matches('/');
        } else {
            break;
        }
    }
    origin.to_string()
}

/// Configuration for the Slack OAuth application.
#[derive(Clone)]
pub struct SlackOAuthConfig {
    pub client_id: String,
    /// Never logged, never serialised.
    pub client_secret: String,
    pub redirect_uri: String,
    /// Base URL for the OAuth endpoints. Overridable so tests can point at a
    /// local mock server.
    pub oauth_base: String,
    /// Base URL for the Web API. Overridable for tests.
    pub api_base: String,
}

impl std::fmt::Debug for SlackOAuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlackOAuthConfig")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("redirect_uri", &self.redirect_uri)
            .field("oauth_base", &self.oauth_base)
            .field("api_base", &self.api_base)
            .finish()
    }
}

impl SlackOAuthConfig {
    /// A configuration pointing at the real Slack service.
    pub fn new(
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        redirect_uri: impl Into<String>,
    ) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            redirect_uri: redirect_uri.into(),
            oauth_base: slack_origin(DEFAULT_OAUTH_BASE),
            api_base: slack_origin(DEFAULT_API_BASE),
        }
    }

    /// Point the OAuth endpoints at a different host (tests, proxies).
    pub fn with_oauth_base(mut self, base: impl Into<String>) -> Self {
        self.oauth_base = slack_origin(&base.into());
        self
    }

    /// Point the Web API at a different host (tests, proxies).
    pub fn with_api_base(mut self, base: impl Into<String>) -> Self {
        self.api_base = slack_origin(&base.into());
        self
    }

    /// Build the URL the user opens to authorise the installation.
    ///
    /// `state` must be a random value the caller generated and later checks
    /// against the value Slack echoes back on the redirect.
    pub fn authorize_url(&self, requested_scopes: &[String], state: &str) -> String {
        let scope = requested_scopes.join(",");
        format!(
            "{}/oauth/v2/authorize?client_id={}&scope={}&redirect_uri={}&state={}",
            slack_origin(&self.oauth_base),
            percent_encode(&self.client_id),
            percent_encode(&scope),
            percent_encode(&self.redirect_uri),
            percent_encode(state),
        )
    }

    /// The token-exchange endpoint. It lives under `/api`, not `/oauth`,
    /// whatever convention the configured base used.
    pub(crate) fn exchange_url(&self) -> String {
        format!("{}/api/oauth.v2.access", slack_origin(&self.oauth_base))
    }

    /// The token-revocation endpoint.
    pub(crate) fn revoke_url(&self) -> String {
        format!("{}/api/auth.revoke", slack_origin(&self.api_base))
    }

    /// Exchange an authorisation code for a token.
    pub async fn exchange_code(&self, code: &str) -> Result<SlackTokenResponse, SlackOAuthError> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| SlackOAuthError::Transport(e.to_string()))?;

        let form = [
            ("code", code),
            ("client_id", self.client_id.as_str()),
            ("client_secret", self.client_secret.as_str()),
            ("redirect_uri", self.redirect_uri.as_str()),
        ];

        let response = http
            .post(self.exchange_url())
            .form(&form)
            .send()
            .await
            .map_err(|e| SlackOAuthError::Transport(e.to_string()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| SlackOAuthError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(SlackOAuthError::Http(status.as_u16()));
        }

        let parsed: SlackTokenResponse =
            serde_json::from_str(&body).map_err(|e| SlackOAuthError::Protocol(e.to_string()))?;

        if !parsed.ok {
            return Err(SlackOAuthError::Api(
                parsed.error.unwrap_or_else(|| "unknown_error".to_string()),
            ));
        }

        Ok(parsed)
    }

    /// Revoke a token. Slack treats this as the disconnect operation.
    pub async fn revoke(&self, token: &str) -> Result<(), SlackOAuthError> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| SlackOAuthError::Transport(e.to_string()))?;

        let response = http
            .post(self.revoke_url())
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .map_err(|e| SlackOAuthError::Transport(e.to_string()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| SlackOAuthError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(SlackOAuthError::Http(status.as_u16()));
        }

        let parsed: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| SlackOAuthError::Protocol(e.to_string()))?;
        if parsed.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            let error = parsed
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown_error")
                .to_string();
            return Err(SlackOAuthError::Api(error));
        }

        Ok(())
    }
}

/// The raw response from `oauth.v2.access`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackTokenResponse {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub bot_user_id: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub team: Option<SlackTeam>,
    #[serde(default)]
    pub enterprise: Option<SlackTeam>,
    #[serde(default)]
    pub authed_user: Option<SlackAuthedUser>,
    #[serde(default)]
    pub is_enterprise_install: bool,
}

/// The workspace a token belongs to.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackTeam {
    pub id: String,
    pub name: String,
}

/// The user who completed the installation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackAuthedUser {
    pub id: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
}

/// Errors raised by the OAuth flow.
#[derive(Debug, thiserror::Error)]
pub enum SlackOAuthError {
    #[error("slack oauth transport error: {0}")]
    Transport(String),

    #[error("slack oauth returned http {0}")]
    Http(u16),

    #[error("slack oauth response could not be parsed: {0}")]
    Protocol(String),

    #[error("slack oauth was refused: {0}")]
    Api(String),

    #[error("slack oauth response did not contain an access token")]
    MissingToken,
}

/// Percent-encode a query parameter value.
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Build the scope list for the default read-only installation.
pub fn default_requested_scopes() -> Vec<String> {
    scopes::minimum_scopes()
        .into_iter()
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorize_url_carries_scopes_and_state() {
        let config = SlackOAuthConfig::new("123.456", "secret", "http://127.0.0.1:8080/callback");
        let url = config.authorize_url(
            &["channels:read".to_string(), "chat:write".to_string()],
            "state-123",
        );
        assert!(url.starts_with("https://slack.com/oauth/v2/authorize?"));
        assert!(url.contains("client_id=123.456"));
        assert!(url.contains("scope=channels%3Aread%2Cchat%3Awrite"));
        assert!(url.contains("state=state-123"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8080%2Fcallback"));
    }

    #[test]
    fn client_secret_never_appears_in_debug_output() {
        let config = SlackOAuthConfig::new("123.456", "super-secret-value", "http://localhost/cb");
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("super-secret-value"));
        assert!(rendered.contains("redacted"));
    }

    #[test]
    fn default_scopes_are_read_only() {
        let requested = default_requested_scopes();
        assert!(requested.contains(&"channels:read".to_string()));
        assert!(!requested.contains(&"chat:write".to_string()));
    }

    #[test]
    fn production_endpoints_are_exactly_slacks() {
        let config = SlackOAuthConfig::new("123.456", "secret", "http://127.0.0.1/callback");
        assert_eq!(
            config.exchange_url(),
            "https://slack.com/api/oauth.v2.access"
        );
        assert_eq!(config.revoke_url(), "https://slack.com/api/auth.revoke");
        assert!(config
            .authorize_url(&["channels:read".to_string()], "state")
            .starts_with("https://slack.com/oauth/v2/authorize?"));
    }

    #[test]
    fn every_base_convention_produces_the_same_endpoints() {
        for base in [
            "https://slack.com",
            "https://slack.com/",
            "https://slack.com/api",
            "https://slack.com/api/",
            "https://slack.com/oauth",
            "https://slack.com/oauth/",
        ] {
            let config = SlackOAuthConfig::new("123.456", "secret", "http://127.0.0.1/callback")
                .with_oauth_base(base)
                .with_api_base(base);
            assert_eq!(
                config.exchange_url(),
                "https://slack.com/api/oauth.v2.access",
                "base {base}"
            );
            assert_eq!(
                config.revoke_url(),
                "https://slack.com/api/auth.revoke",
                "base {base}"
            );
            assert!(
                config
                    .authorize_url(&["channels:read".to_string()], "state")
                    .starts_with("https://slack.com/oauth/v2/authorize?"),
                "base {base}"
            );
        }
    }

    #[test]
    fn a_mock_origin_base_is_left_alone() {
        let config = SlackOAuthConfig::new("123.456", "secret", "http://127.0.0.1/callback")
            .with_oauth_base("http://127.0.0.1:49152")
            .with_api_base("http://127.0.0.1:49152");
        assert_eq!(
            config.exchange_url(),
            "http://127.0.0.1:49152/api/oauth.v2.access"
        );
        assert_eq!(
            config.revoke_url(),
            "http://127.0.0.1:49152/api/auth.revoke"
        );
    }

    #[test]
    fn percent_encoding_escapes_reserved_characters() {
        assert_eq!(percent_encode("a b/c"), "a%20b%2Fc");
        assert_eq!(percent_encode("a-b_c.d~e"), "a-b_c.d~e");
    }
}

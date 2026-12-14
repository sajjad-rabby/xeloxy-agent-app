//! Vault-backed storage for Slack tokens.
//!
//! The token never touches the filesystem. It is serialised into a JSON
//! document and handed to the Windows Credential Manager, which is the only
//! place XELOXY keeps secrets.
//!
//! The credential name encodes the workspace id, so several workspaces can be
//! connected at once and the user can switch between them.

use serde::{Deserialize, Serialize};
use xeloxy_security::{CredentialKind, CredentialVault, VaultError};

/// Prefix used for every Slack credential name.
pub const SLACK_CREDENTIAL_PREFIX: &str = "connector/slack/";

/// The credential name that holds the Slack application credentials.
pub const SLACK_APP_CREDENTIAL: &str = "connector/slack/app";

/// The Slack application credentials XELOXY uses for the OAuth flow.
///
/// The client secret is a secret, so it lives in the vault and its `Debug`
/// output is redacted.
#[derive(Clone, Serialize, Deserialize)]
pub struct SlackAppConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

impl std::fmt::Debug for SlackAppConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlackAppConfig")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("redirect_uri", &self.redirect_uri)
            .finish()
    }
}

/// A stored Slack installation.
#[derive(Clone, Serialize, Deserialize)]
pub struct SlackToken {
    /// The bot token. Never logged, never sent to the frontend.
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: String,
    /// The scopes Slack actually granted.
    pub scopes: Vec<String>,
    /// The workspace (team) id.
    pub workspace_id: String,
    /// The workspace (team) display name.
    pub workspace_name: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub bot_user_id: Option<String>,
    #[serde(default)]
    pub authed_user_id: Option<String>,
    /// When the installation was completed.
    pub connected_at: chrono::DateTime<chrono::Utc>,
    /// When the connector last reached Slack successfully.
    #[serde(default)]
    pub last_sync: Option<chrono::DateTime<chrono::Utc>>,
}

impl std::fmt::Debug for SlackToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlackToken")
            .field("workspace_id", &self.workspace_id)
            .field("workspace_name", &self.workspace_name)
            .field("scopes", &self.scopes)
            .field("access_token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// Stores Slack installations in the OS credential vault.
#[derive(Debug, Clone)]
pub struct SlackTokenStore {
    vault: CredentialVault,
}

impl SlackTokenStore {
    /// Use the default `XELOXY/` credential namespace.
    pub fn new() -> Self {
        Self {
            vault: CredentialVault::new(),
        }
    }

    /// Use a custom vault (tests, alternate namespaces).
    pub fn with_vault(vault: CredentialVault) -> Self {
        Self { vault }
    }

    /// The credential name for a workspace.
    pub fn credential_name(workspace_id: &str) -> String {
        format!("{SLACK_CREDENTIAL_PREFIX}{workspace_id}")
    }

    /// The workspace id encoded in a credential name.
    pub fn workspace_from_name(name: &str) -> Option<&str> {
        name.strip_prefix(SLACK_CREDENTIAL_PREFIX)
    }

    /// Store an installation.
    pub fn save(&self, token: &SlackToken) -> Result<(), VaultError> {
        let name = Self::credential_name(&token.workspace_id);
        let payload = serde_json::to_string(token)
            .map_err(|e| VaultError::Api(format!("could not serialise token: {e}")))?;
        self.vault
            .store(&name, &payload, CredentialKind::OAuthToken)?;
        self.vault.remember_name(&name);
        Ok(())
    }

    /// Load one installation.
    pub fn load(&self, workspace_id: &str) -> Result<SlackToken, VaultError> {
        let name = Self::credential_name(workspace_id);
        let secret = self.vault.load(&name)?;
        let payload = secret.expose();
        serde_json::from_str(payload)
            .map_err(|e| VaultError::Api(format!("stored token is not valid: {e}")))
    }

    /// Whether an installation exists for a workspace.
    pub fn contains(&self, workspace_id: &str) -> bool {
        self.vault.contains(&Self::credential_name(workspace_id))
    }

    /// The ids of every connected workspace.
    pub fn connected_workspaces(&self) -> Vec<String> {
        self.vault
            .list()
            .into_iter()
            .filter_map(|name| Self::workspace_from_name(&name).map(str::to_string))
            .collect()
    }

    /// Remove an installation from the vault.
    pub fn delete(&self, workspace_id: &str) -> Result<bool, VaultError> {
        let name = Self::credential_name(workspace_id);
        let removed = self.vault.delete(&name)?;
        self.vault.forget_name(&name);
        Ok(removed)
    }

    /// Record that the connector reached Slack successfully.
    pub fn touch_last_sync(&self, workspace_id: &str) -> Result<(), VaultError> {
        let mut token = self.load(workspace_id)?;
        token.last_sync = Some(chrono::Utc::now());
        self.save(&token)
    }

    /// Store the Slack application credentials.
    pub fn save_app(&self, config: &SlackAppConfig) -> Result<(), VaultError> {
        let payload = serde_json::to_string(config)
            .map_err(|e| VaultError::Api(format!("could not serialise app config: {e}")))?;
        self.vault
            .store(SLACK_APP_CREDENTIAL, &payload, CredentialKind::OAuthToken)?;
        self.vault.remember_name(SLACK_APP_CREDENTIAL);
        Ok(())
    }

    /// Load the Slack application credentials.
    pub fn load_app(&self) -> Result<SlackAppConfig, VaultError> {
        let secret = self.vault.load(SLACK_APP_CREDENTIAL)?;
        serde_json::from_str(secret.expose())
            .map_err(|e| VaultError::Api(format!("stored app config is not valid: {e}")))
    }

    /// Whether the Slack application credentials are present.
    pub fn has_app(&self) -> bool {
        self.vault.contains(SLACK_APP_CREDENTIAL)
    }

    /// Remove the Slack application credentials.
    pub fn delete_app(&self) -> Result<bool, VaultError> {
        let removed = self.vault.delete(SLACK_APP_CREDENTIAL)?;
        self.vault.forget_name(SLACK_APP_CREDENTIAL);
        Ok(removed)
    }
}

impl Default for SlackTokenStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_token() -> SlackToken {
        SlackToken {
            access_token: crate::test_support::fixture_slack_token(),
            refresh_token: None,
            token_type: "bot".to_string(),
            scopes: vec!["channels:read".to_string()],
            workspace_id: "T123".to_string(),
            workspace_name: "Acme".to_string(),
            app_id: Some("A123".to_string()),
            bot_user_id: Some("U999".to_string()),
            authed_user_id: Some("U111".to_string()),
            connected_at: chrono::Utc::now(),
            last_sync: None,
        }
    }

    #[test]
    fn credential_names_encode_the_workspace() {
        assert_eq!(
            SlackTokenStore::credential_name("T123"),
            "connector/slack/T123"
        );
        assert_eq!(
            SlackTokenStore::workspace_from_name("connector/slack/T123"),
            Some("T123")
        );
        assert_eq!(SlackTokenStore::workspace_from_name("other/x"), None);
    }

    #[test]
    fn app_config_debug_never_leaks_the_client_secret() {
        let config = SlackAppConfig {
            client_id: "123.456".to_string(),
            client_secret: "super-secret".to_string(),
            redirect_uri: "http://127.0.0.1/callback".to_string(),
        };
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("super-secret"));
        assert!(rendered.contains("redacted"));
    }

    #[test]
    fn token_debug_never_leaks_the_access_token() {
        let token = sample_token();
        let rendered = format!("{token:?}");
        assert!(!rendered.contains(&token.access_token));
        assert!(rendered.contains("redacted"));
    }

    #[cfg(windows)]
    #[test]
    fn save_load_delete_round_trip() {
        let _vault = crate::test_support::vault_guard();
        // A temporary index directory and a vault that removes its own
        // entries keep this test out of the real profile and out of the way
        // of other runs, even when the test fails halfway through.
        let index_dir = tempfile::tempdir().expect("a temporary index directory");
        let vault = xeloxy_security::test_support::test_vault("slack", index_dir.path());
        let store = SlackTokenStore::with_vault(vault);
        let token = sample_token();

        store.save(&token).expect("save should succeed");
        assert!(store.contains("T123"));

        let loaded = store.load("T123").expect("load should succeed");
        assert_eq!(loaded.access_token, token.access_token);
        assert_eq!(loaded.workspace_name, "Acme");

        assert!(store.delete("T123").expect("delete should succeed"));
        assert!(!store.contains("T123"));
    }
}

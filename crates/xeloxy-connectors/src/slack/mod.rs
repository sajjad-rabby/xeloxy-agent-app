//! The first-class Slack connector.
//!
//! This is a **native OAuth** integration: XELOXY owns the installation flow,
//! stores the token in the OS vault and calls Slack's own Web API. It is not
//! an MCP server and must never be presented as one.
//!
//! Three gates stand between an agent and a Slack write:
//!
//! 1. **Scope** — Slack itself decides what the token can do. A missing scope
//!    is a hard error.
//! 2. **Permission** — XELOXY's least-privilege model decides whether the
//!    agent may use the connector at all.
//! 3. **Approval** — side-effecting operations (posting a message, uploading
//!    a file) additionally need an explicit, one-shot user approval.

pub mod api;
pub mod mock;
pub mod oauth;
pub mod scopes;
pub mod store;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use xeloxy_security::{Capability, Decision, PermissionSet};

use crate::{Connector, ConnectorHealth, ConnectorKind, ConnectorStatus, PermissionStatus};

pub use api::{SlackApiError, SlackChannel, SlackClient, SlackFile, SlackMessage, SlackUser};
pub use oauth::{SlackOAuthConfig, SlackOAuthError, SlackTokenResponse};
pub use store::{SlackToken, SlackTokenStore};

/// An operation the Slack connector can perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlackOperation {
    ListChannels,
    ChannelHistory,
    ThreadReplies,
    LookupUser,
    PostMessage,
    UploadFile,
}

impl SlackOperation {
    /// The Slack scope this operation needs.
    pub fn required_scope(&self) -> &'static str {
        match self {
            SlackOperation::ListChannels => "channels:read",
            SlackOperation::ChannelHistory => "channels:history",
            SlackOperation::ThreadReplies => "channels:history",
            SlackOperation::LookupUser => "users:read",
            SlackOperation::PostMessage => "chat:write",
            SlackOperation::UploadFile => "files:write",
        }
    }

    /// Whether the operation changes something outside XELOXY.
    pub fn requires_approval(&self) -> bool {
        matches!(
            self,
            SlackOperation::PostMessage | SlackOperation::UploadFile
        )
    }

    /// Stable identifier used in the API and the audit log.
    pub fn as_str(&self) -> &'static str {
        match self {
            SlackOperation::ListChannels => "list_channels",
            SlackOperation::ChannelHistory => "channel_history",
            SlackOperation::ThreadReplies => "thread_replies",
            SlackOperation::LookupUser => "lookup_user",
            SlackOperation::PostMessage => "post_message",
            SlackOperation::UploadFile => "upload_file",
        }
    }
}

impl std::fmt::Display for SlackOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Errors raised by the Slack connector.
#[derive(Debug, thiserror::Error)]
pub enum SlackError {
    #[error("slack is not connected")]
    NotConnected,

    #[error("slack scope `{required}` has not been granted (granted: {granted:?})")]
    ScopeMissing {
        required: String,
        granted: Vec<String>,
    },

    #[error("slack connector is not permitted: {0}")]
    PermissionDenied(String),

    #[error("slack operation `{operation}` needs user approval: {summary}")]
    ApprovalRequired {
        operation: SlackOperation,
        summary: String,
    },

    #[error("slack api error: {0}")]
    Api(#[from] SlackApiError),

    #[error("slack oauth error: {0}")]
    OAuth(#[from] SlackOAuthError),

    #[error("slack credential store error: {0}")]
    Vault(String),
}

impl From<xeloxy_security::VaultError> for SlackError {
    fn from(value: xeloxy_security::VaultError) -> Self {
        SlackError::Vault(value.to_string())
    }
}

/// The permission and approval policy applied to Slack operations.
#[derive(Debug, Clone)]
pub struct SlackPolicy {
    permissions: PermissionSet,
    approved: BTreeSet<SlackOperation>,
}

impl SlackPolicy {
    /// Build a policy from a permission set.
    pub fn new(permissions: PermissionSet) -> Self {
        Self {
            permissions,
            approved: BTreeSet::new(),
        }
    }

    /// The policy used once the user has completed the installation flow.
    ///
    /// Completing the OAuth flow *is* the user granting the connector
    /// permission, so `Capability::Connector` is allowed. Side-effecting
    /// operations still need a separate approval.
    pub fn for_connected_workspace() -> Self {
        let mut permissions = PermissionSet::default_agent();
        permissions.grant(Capability::Connector);
        Self::new(permissions)
    }

    /// The permission set backing this policy.
    pub fn permissions(&self) -> &PermissionSet {
        &self.permissions
    }

    /// Grant a one-shot approval for an operation.
    pub fn approve(&mut self, operation: SlackOperation) {
        self.approved.insert(operation);
    }

    /// Withdraw a one-shot approval.
    pub fn revoke_approval(&mut self, operation: SlackOperation) {
        self.approved.remove(&operation);
    }

    /// Whether an operation currently has a one-shot approval.
    pub fn is_approved(&self, operation: SlackOperation) -> bool {
        self.approved.contains(&operation)
    }

    /// The permission status shown to the user.
    pub fn permission_status(&self) -> PermissionStatus {
        match self.permissions.decide(Capability::Connector).decision {
            Decision::Allow => PermissionStatus::Allowed,
            Decision::NeedsApproval => PermissionStatus::NeedsApproval,
            Decision::Deny => PermissionStatus::Denied,
        }
    }
}

/// The Slack connector.
pub struct SlackConnector {
    client: SlackClient,
    token: SlackToken,
    policy: SlackPolicy,
}

impl SlackConnector {
    /// Build a connector for an installed workspace.
    pub fn new(client: SlackClient, token: SlackToken, policy: SlackPolicy) -> Self {
        Self {
            client,
            token,
            policy,
        }
    }

    /// The installation this connector uses.
    pub fn token(&self) -> &SlackToken {
        &self.token
    }

    /// The policy in force.
    pub fn policy(&self) -> &SlackPolicy {
        &self.policy
    }

    /// Mutable access to the policy, so the UI can grant approvals.
    pub fn policy_mut(&mut self) -> &mut SlackPolicy {
        &mut self.policy
    }

    /// The scopes Slack granted.
    pub fn scopes(&self) -> &[String] {
        &self.token.scopes
    }

    /// Check the scope gate, the permission gate and the approval gate.
    ///
    /// The order matters. A missing scope is reported first because no
    /// approval can make an ungranted scope work. A denied connector
    /// permission is reported next. Only then does the approval gate apply:
    /// side-effecting operations always need one, and read operations need one
    /// when the connector permission itself is still pending.
    fn gate(&self, operation: SlackOperation, summary: &str) -> Result<(), SlackError> {
        let required = operation.required_scope();
        if !scopes::scope_allows(&self.token.scopes, required) {
            return Err(SlackError::ScopeMissing {
                required: required.to_string(),
                granted: self.token.scopes.clone(),
            });
        }

        let decision = self.policy.permissions().decide(Capability::Connector);
        if decision.decision == Decision::Deny {
            return Err(SlackError::PermissionDenied(decision.detail));
        }

        let needs_approval =
            operation.requires_approval() || decision.decision == Decision::NeedsApproval;
        if needs_approval && !self.policy.is_approved(operation) {
            return Err(SlackError::ApprovalRequired {
                operation,
                summary: summary.to_string(),
            });
        }

        Ok(())
    }

    /// List the channels the bot can see.
    pub async fn list_channels(&self, limit: u32) -> Result<Vec<SlackChannel>, SlackError> {
        self.gate(
            SlackOperation::ListChannels,
            "list the channels XELOXY can see",
        )?;
        self.client
            .list_channels(limit)
            .await
            .map_err(SlackError::from)
    }

    /// Read recent messages from a channel.
    pub async fn channel_history(
        &self,
        channel: &str,
        limit: u32,
    ) -> Result<Vec<SlackMessage>, SlackError> {
        self.gate(
            SlackOperation::ChannelHistory,
            &format!("read the message history of channel {channel}"),
        )?;
        self.client
            .channel_history(channel, limit)
            .await
            .map_err(SlackError::from)
    }

    /// Read the replies in a thread.
    pub async fn thread_replies(
        &self,
        channel: &str,
        thread_ts: &str,
    ) -> Result<Vec<SlackMessage>, SlackError> {
        self.gate(
            SlackOperation::ThreadReplies,
            &format!("read the thread {thread_ts} in channel {channel}"),
        )?;
        self.client
            .thread_replies(channel, thread_ts)
            .await
            .map_err(SlackError::from)
    }

    /// Look up one member.
    pub async fn lookup_user(&self, user: &str) -> Result<SlackUser, SlackError> {
        self.gate(
            SlackOperation::LookupUser,
            &format!("look up the profile of member {user}"),
        )?;
        self.client
            .lookup_user(user)
            .await
            .map_err(SlackError::from)
    }

    /// Post a message. Requires an explicit approval.
    pub async fn post_message(
        &self,
        channel: &str,
        text: &str,
        thread_ts: Option<&str>,
    ) -> Result<SlackMessage, SlackError> {
        self.gate(
            SlackOperation::PostMessage,
            &format!("post a message to channel {channel}"),
        )?;
        self.client
            .post_message(channel, text, thread_ts)
            .await
            .map_err(SlackError::from)
    }

    /// Upload a file. Requires an explicit approval.
    pub async fn upload_file(
        &self,
        channel: &str,
        filename: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<SlackFile, SlackError> {
        self.gate(
            SlackOperation::UploadFile,
            &format!("upload `{filename}` to channel {channel}"),
        )?;
        self.client
            .upload_file(channel, filename, content_type, bytes)
            .await
            .map_err(SlackError::from)
    }
}

impl Connector for SlackConnector {
    fn id(&self) -> &str {
        "slack"
    }

    fn name(&self) -> &str {
        "Slack"
    }

    fn kind(&self) -> ConnectorKind {
        ConnectorKind::NativeOAuth
    }

    fn status(&self) -> ConnectorStatus {
        let missing = scopes::missing_required(&self.token.scopes);
        let health = if !missing.is_empty() {
            ConnectorHealth::Degraded
        } else {
            ConnectorHealth::Healthy
        };
        let detail = if missing.is_empty() {
            Some("connected with the minimum required scopes".to_string())
        } else {
            Some(format!("missing required scopes: {}", missing.join(", ")))
        };

        ConnectorStatus {
            id: "slack".to_string(),
            name: "Slack".to_string(),
            kind: ConnectorKind::NativeOAuth,
            connected: true,
            health,
            scopes: self.token.scopes.clone(),
            workspace: Some(self.token.workspace_name.clone()),
            last_sync: self.token.last_sync,
            permission_status: self.policy.permission_status(),
            detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_with(scopes: &[&str]) -> SlackToken {
        SlackToken {
            access_token: crate::test_support::fixture_slack_token(),
            refresh_token: None,
            token_type: "bot".to_string(),
            scopes: scopes.iter().map(|s| s.to_string()).collect(),
            workspace_id: "T1".to_string(),
            workspace_name: "Acme".to_string(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        }
    }

    fn connector(scopes: &[&str], policy: SlackPolicy) -> SlackConnector {
        SlackConnector::new(
            SlackClient::new(
                "http://127.0.0.1:1/api",
                crate::test_support::fixture_slack_token(),
            ),
            token_with(scopes),
            policy,
        )
    }

    #[test]
    fn operations_declare_their_scope() {
        assert_eq!(
            SlackOperation::ListChannels.required_scope(),
            "channels:read"
        );
        assert_eq!(SlackOperation::PostMessage.required_scope(), "chat:write");
        assert_eq!(SlackOperation::UploadFile.required_scope(), "files:write");
    }

    #[test]
    fn only_writes_require_approval() {
        assert!(!SlackOperation::ListChannels.requires_approval());
        assert!(!SlackOperation::ChannelHistory.requires_approval());
        assert!(!SlackOperation::LookupUser.requires_approval());
        assert!(SlackOperation::PostMessage.requires_approval());
        assert!(SlackOperation::UploadFile.requires_approval());
    }

    #[test]
    fn missing_scope_is_a_hard_error() {
        let connector = connector(&["channels:read"], SlackPolicy::for_connected_workspace());
        let err = connector
            .gate(SlackOperation::PostMessage, "post")
            .expect_err("chat:write was never granted");
        match err {
            SlackError::ScopeMissing { required, .. } => assert_eq!(required, "chat:write"),
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn denied_connector_permission_blocks_reads() {
        let mut permissions = PermissionSet::default_agent();
        permissions.refuse(Capability::Connector);
        let connector = connector(
            &["channels:read", "channels:history"],
            SlackPolicy::new(permissions),
        );
        let err = connector
            .gate(SlackOperation::ListChannels, "list")
            .expect_err("connector is denied");
        assert!(matches!(err, SlackError::PermissionDenied(_)));
    }

    #[test]
    fn writes_need_an_explicit_approval() {
        let connector = connector(
            &["channels:read", "chat:write"],
            SlackPolicy::for_connected_workspace(),
        );
        let err = connector
            .gate(SlackOperation::PostMessage, "post a message")
            .expect_err("write was not approved");
        match err {
            SlackError::ApprovalRequired { operation, .. } => {
                assert_eq!(operation, SlackOperation::PostMessage)
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn an_approval_unlocks_the_write() {
        let mut policy = SlackPolicy::for_connected_workspace();
        policy.approve(SlackOperation::PostMessage);
        let connector = connector(&["channels:read", "chat:write"], policy);
        assert!(connector.gate(SlackOperation::PostMessage, "post").is_ok());
    }

    #[test]
    fn reads_are_allowed_once_the_workspace_is_connected() {
        let connector = connector(
            &["channels:read", "channels:history", "users:read"],
            SlackPolicy::for_connected_workspace(),
        );
        assert!(connector.gate(SlackOperation::ListChannels, "list").is_ok());
        assert!(connector
            .gate(SlackOperation::ChannelHistory, "history")
            .is_ok());
        assert!(connector.gate(SlackOperation::LookupUser, "user").is_ok());
    }

    #[test]
    fn status_reports_the_native_oauth_kind() {
        let connector = connector(
            &[
                "channels:read",
                "channels:history",
                "users:read",
                "team:read",
            ],
            SlackPolicy::for_connected_workspace(),
        );
        let status = connector.status();
        assert_eq!(status.kind, ConnectorKind::NativeOAuth);
        assert_eq!(status.kind.label(), "Native OAuth");
        assert!(status.connected);
        assert_eq!(status.health, ConnectorHealth::Healthy);
        assert_eq!(status.workspace.as_deref(), Some("Acme"));
        assert_eq!(status.permission_status, PermissionStatus::Allowed);
    }

    #[test]
    fn status_is_degraded_when_a_required_scope_is_missing() {
        let connector = connector(&["channels:read"], SlackPolicy::for_connected_workspace());
        let status = connector.status();
        assert_eq!(status.health, ConnectorHealth::Degraded);
        assert!(status.detail.unwrap().contains("channels:history"));
    }
}

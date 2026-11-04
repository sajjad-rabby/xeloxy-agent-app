//! Slack OAuth scope catalogue and enforcement.
//!
//! Every scope XELOXY can request is listed here with a plain-language
//! description. The UI shows these descriptions *before* the user authorises
//! anything, so the consent screen is never a surprise.
//!
//! Scope enforcement is separate from XELOXY's own permission model: a scope
//! says what Slack will allow, a permission says what XELOXY's agent may do.
//! Both must pass.

use serde::{Deserialize, Serialize};

/// One Slack OAuth scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlackScope {
    /// The scope identifier Slack expects, e.g. `channels:read`.
    pub id: &'static str,
    /// Short title for the consent screen.
    pub title: &'static str,
    /// What the scope actually allows, in plain language.
    pub description: &'static str,
    /// Whether the scope is part of the minimum request.
    pub required: bool,
    /// Whether the scope grants a side-effecting capability.
    pub sensitive: bool,
}

/// Every scope XELOXY knows about.
pub const SLACK_SCOPES: &[SlackScope] = &[
    SlackScope {
        id: "team:read",
        title: "Workspace identity",
        description: "Read the workspace name and basic team information.",
        required: true,
        sensitive: false,
    },
    SlackScope {
        id: "channels:read",
        title: "Channel list",
        description: "List the public channels XELOXY has been invited to.",
        required: true,
        sensitive: false,
    },
    SlackScope {
        id: "channels:history",
        title: "Channel messages",
        description: "Read messages posted in public channels.",
        required: true,
        sensitive: false,
    },
    SlackScope {
        id: "users:read",
        title: "Member lookup",
        description: "Look up member profile details so replies address the right person.",
        required: true,
        sensitive: false,
    },
    SlackScope {
        id: "groups:read",
        title: "Private channel list",
        description: "List private channels XELOXY has been invited to.",
        required: false,
        sensitive: false,
    },
    SlackScope {
        id: "groups:history",
        title: "Private channel messages",
        description: "Read messages posted in private channels.",
        required: false,
        sensitive: false,
    },
    SlackScope {
        id: "im:read",
        title: "Direct messages",
        description: "Read messages in direct-message conversations.",
        required: false,
        sensitive: false,
    },
    SlackScope {
        id: "mpim:read",
        title: "Group direct messages",
        description: "Read messages in multi-person direct-message conversations.",
        required: false,
        sensitive: false,
    },
    SlackScope {
        id: "reactions:read",
        title: "Reactions",
        description: "Read emoji reactions on messages.",
        required: false,
        sensitive: false,
    },
    SlackScope {
        id: "files:read",
        title: "Shared files",
        description: "Read files that were shared in channels.",
        required: false,
        sensitive: false,
    },
    SlackScope {
        id: "chat:write",
        title: "Send messages",
        description:
            "Post messages as XELOXY. Every send is gated behind an explicit user approval.",
        required: false,
        sensitive: true,
    },
    SlackScope {
        id: "files:write",
        title: "Upload files",
        description:
            "Upload files into a channel. Every upload is gated behind an explicit user approval.",
        required: false,
        sensitive: true,
    },
];

/// The scopes requested by default: read-only, no side effects.
pub fn minimum_scopes() -> Vec<&'static str> {
    SLACK_SCOPES
        .iter()
        .filter(|scope| scope.required)
        .map(|scope| scope.id)
        .collect()
}

/// The scopes needed to perform side-effecting operations.
pub fn write_scopes() -> Vec<&'static str> {
    SLACK_SCOPES
        .iter()
        .filter(|scope| scope.sensitive)
        .map(|scope| scope.id)
        .collect()
}

/// Look up a scope definition.
pub fn scope_info(id: &str) -> Option<&'static SlackScope> {
    SLACK_SCOPES.iter().find(|scope| scope.id == id)
}

/// Describe a set of granted scopes for the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopeDescription {
    pub id: String,
    pub title: String,
    pub description: String,
    pub required: bool,
    pub sensitive: bool,
    /// Whether the scope is actually present in the granted set.
    pub granted: bool,
}

/// Build the consent-screen description for a requested scope set.
pub fn describe_requested(requested: &[String]) -> Vec<ScopeDescription> {
    SLACK_SCOPES
        .iter()
        .filter(|scope| requested.iter().any(|id| id == scope.id))
        .map(|scope| ScopeDescription {
            id: scope.id.to_string(),
            title: scope.title.to_string(),
            description: scope.description.to_string(),
            required: scope.required,
            sensitive: scope.sensitive,
            granted: true,
        })
        .collect()
}

/// Describe every known scope, marking which ones are granted.
pub fn describe_granted(granted: &[String]) -> Vec<ScopeDescription> {
    SLACK_SCOPES
        .iter()
        .map(|scope| ScopeDescription {
            id: scope.id.to_string(),
            title: scope.title.to_string(),
            description: scope.description.to_string(),
            required: scope.required,
            sensitive: scope.sensitive,
            granted: granted.iter().any(|id| id == scope.id),
        })
        .collect()
}

/// The required scopes that are missing from `granted`.
pub fn missing_required(granted: &[String]) -> Vec<&'static str> {
    SLACK_SCOPES
        .iter()
        .filter(|scope| scope.required && !granted.iter().any(|id| id == scope.id))
        .map(|scope| scope.id)
        .collect()
}

/// Whether `granted` contains `required`.
pub fn scope_allows(granted: &[String], required: &str) -> bool {
    granted.iter().any(|id| id == required)
}

/// Split a Slack scope string (`"a,b"`) into a list.
pub fn parse_scope_string(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_scopes_are_read_only() {
        let minimum = minimum_scopes();
        assert!(minimum.contains(&"channels:read"));
        assert!(minimum.contains(&"channels:history"));
        assert!(!minimum.contains(&"chat:write"));
        assert!(!minimum.contains(&"files:write"));
    }

    #[test]
    fn write_scopes_are_the_sensitive_ones() {
        let write = write_scopes();
        assert!(write.contains(&"chat:write"));
        assert!(write.contains(&"files:write"));
        for scope in &write {
            let info = scope_info(scope).expect("known scope");
            assert!(info.sensitive);
        }
    }

    #[test]
    fn missing_required_reports_gaps() {
        let granted = vec!["channels:read".to_string()];
        let missing = missing_required(&granted);
        assert!(missing.contains(&"channels:history"));
        assert!(missing.contains(&"users:read"));
        assert!(!missing.contains(&"channels:read"));
    }

    #[test]
    fn scope_allows_checks_membership() {
        let granted = vec!["chat:write".to_string()];
        assert!(scope_allows(&granted, "chat:write"));
        assert!(!scope_allows(&granted, "files:write"));
    }

    #[test]
    fn scope_strings_parse_into_lists() {
        let parsed = parse_scope_string("channels:read, channels:history ,");
        assert_eq!(parsed, vec!["channels:read", "channels:history"]);
    }

    #[test]
    fn describe_granted_marks_every_known_scope() {
        let described = describe_granted(&["chat:write".to_string()]);
        assert_eq!(described.len(), SLACK_SCOPES.len());
        let chat = described.iter().find(|s| s.id == "chat:write").unwrap();
        assert!(chat.granted);
        assert!(chat.sensitive);
        let files = described.iter().find(|s| s.id == "files:write").unwrap();
        assert!(!files.granted);
    }

    #[test]
    fn every_scope_has_a_description() {
        for scope in SLACK_SCOPES {
            assert!(!scope.title.is_empty());
            assert!(!scope.description.is_empty());
        }
    }
}

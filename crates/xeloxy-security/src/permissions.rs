//! Least-privilege permission model.
//!
//! Permissions are enforced in backend code. The UI can *request* a
//! capability, but only this module decides whether the request is granted,
//! and every decision is written to the audit log.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A capability an agent, tool or connector can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Read files inside the active workspace.
    FsRead,
    /// Write files inside the active workspace.
    FsWrite,
    /// Delete files inside the active workspace.
    FsDelete,
    /// Read files outside the active workspace.
    FsReadExternal,
    /// Write files outside the active workspace.
    FsWriteExternal,
    /// Execute shell commands.
    Shell,
    /// Execute commands that reach the network.
    Network,
    /// Install packages or modify the machine.
    Install,
    /// Use the camera or screen capture.
    Capture,
    /// Send data to a cloud model provider.
    CloudModel,
    /// Read and write the agent memory store.
    Memory,
    /// Use a connector (Slack, GitHub, Drive, ...).
    Connector,
    /// Inspect a Git repository (status, diff, log).
    Git,
    /// Perform consequential Git operations (commit, push, reset, branch deletion).
    GitWrite,
    /// Change XELOXY settings.
    Settings,
    /// Read the application's own status.
    ///
    /// The engines, the connected providers, the model in use and the
    /// workspace are facts about this machine, and reading them changes
    /// nothing. A model that cannot read them answers from memory, and a
    /// model that answers from memory says the OpenCode engine is not
    /// running while it is.
    AppState,
}

impl Capability {
    /// Stable identifier used in the API and the audit log.
    pub fn as_str(&self) -> &'static str {
        match self {
            Capability::FsRead => "fs_read",
            Capability::FsWrite => "fs_write",
            Capability::FsDelete => "fs_delete",
            Capability::FsReadExternal => "fs_read_external",
            Capability::FsWriteExternal => "fs_write_external",
            Capability::Shell => "shell",
            Capability::Network => "network",
            Capability::Install => "install",
            Capability::Capture => "capture",
            Capability::CloudModel => "cloud_model",
            Capability::Memory => "memory",
            Capability::Connector => "connector",
            Capability::Git => "git",
            Capability::GitWrite => "git_write",
            Capability::Settings => "settings",
            Capability::AppState => "app_state",
        }
    }

    /// Parse a capability identifier.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "fs_read" => Capability::FsRead,
            "fs_write" => Capability::FsWrite,
            "fs_delete" => Capability::FsDelete,
            "fs_read_external" => Capability::FsReadExternal,
            "fs_write_external" => Capability::FsWriteExternal,
            "shell" => Capability::Shell,
            "network" => Capability::Network,
            "install" => Capability::Install,
            "capture" => Capability::Capture,
            "cloud_model" => Capability::CloudModel,
            "memory" => Capability::Memory,
            "connector" => Capability::Connector,
            "git" => Capability::Git,
            "git_write" => Capability::GitWrite,
            "settings" => Capability::Settings,
            "app_state" => Capability::AppState,
            _ => return None,
        })
    }

    /// Whether this capability can touch data outside the workspace root.
    pub fn is_external(&self) -> bool {
        matches!(
            self,
            Capability::FsReadExternal | Capability::FsWriteExternal | Capability::Shell
        )
    }

    /// Whether this capability can change state on the machine.
    pub fn is_mutating(&self) -> bool {
        matches!(
            self,
            Capability::FsWrite
                | Capability::FsDelete
                | Capability::FsWriteExternal
                | Capability::Shell
                | Capability::Install
                | Capability::Settings
        )
    }
}

/// What the permission system decided about a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Granted without asking the user.
    Allow,
    /// The user must approve before the action runs.
    NeedsApproval,
    /// Refused outright.
    Deny,
}

/// Why a decision was reached.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionReason {
    pub decision: Decision,
    pub capability: Capability,
    pub detail: String,
}

/// The permission set that applies to one agent or tool.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PermissionSet {
    /// Capabilities granted outright.
    #[serde(default)]
    pub allow: Vec<Capability>,
    /// Capabilities that need explicit user approval.
    #[serde(default)]
    pub ask: Vec<Capability>,
    /// Capabilities that are always refused.
    #[serde(default)]
    pub deny: Vec<Capability>,
}

impl PermissionSet {
    /// A minimal set: read-only inside the workspace.
    pub fn read_only() -> Self {
        Self {
            allow: vec![
                Capability::FsRead,
                Capability::Memory,
                Capability::Git,
                Capability::AppState,
            ],
            ask: vec![],
            deny: vec![
                Capability::FsWrite,
                Capability::FsDelete,
                Capability::FsReadExternal,
                Capability::FsWriteExternal,
                Capability::Shell,
                Capability::Network,
                Capability::Install,
                Capability::Capture,
                Capability::CloudModel,
                Capability::Connector,
                Capability::GitWrite,
                Capability::Settings,
            ],
        }
    }

    /// The default agent set: workspace read/write, everything else asks.
    pub fn default_agent() -> Self {
        Self {
            allow: vec![
                Capability::FsRead,
                Capability::FsWrite,
                Capability::Memory,
                Capability::Git,
                Capability::AppState,
            ],
            ask: vec![
                Capability::FsDelete,
                Capability::FsReadExternal,
                Capability::FsWriteExternal,
                Capability::Shell,
                Capability::Network,
                Capability::Install,
                Capability::Capture,
                Capability::CloudModel,
                Capability::Connector,
                Capability::GitWrite,
            ],
            deny: vec![Capability::Settings],
        }
    }

    /// The set an assistant runs with.
    ///
    /// It is the default agent set with one change: a write is asked about
    /// rather than granted. The sidecar's configuration asks before an edit
    /// and before a command, and the two engines have to behave the same way
    /// — otherwise the answer depends on which engine the person happened to
    /// pick, and the stricter engine looks broken.
    pub fn assistant() -> Self {
        let mut set = Self::default_agent();
        set.allow
            .retain(|capability| *capability != Capability::FsWrite);
        set.ask.push(Capability::FsWrite);
        set
    }

    /// Decide whether a capability may be used.
    ///
    /// `Deny` always wins, then `Allow`, then `Ask`.
    pub fn decide(&self, capability: Capability) -> DecisionReason {
        if self.deny.contains(&capability) {
            return DecisionReason {
                decision: Decision::Deny,
                capability,
                detail: format!("{} is denied by policy", capability.as_str()),
            };
        }
        if self.allow.contains(&capability) {
            return DecisionReason {
                decision: Decision::Allow,
                capability,
                detail: format!("{} is granted by policy", capability.as_str()),
            };
        }
        if self.ask.contains(&capability) {
            return DecisionReason {
                decision: Decision::NeedsApproval,
                capability,
                detail: format!("{} requires user approval", capability.as_str()),
            };
        }
        DecisionReason {
            decision: Decision::NeedsApproval,
            capability,
            detail: format!("{} is not granted; approval required", capability.as_str()),
        }
    }

    /// Grant a capability outright.
    pub fn grant(&mut self, capability: Capability) {
        self.deny.retain(|c| *c != capability);
        self.ask.retain(|c| *c != capability);
        if !self.allow.contains(&capability) {
            self.allow.push(capability);
            self.allow.sort();
        }
    }

    /// Require approval for a capability.
    pub fn require_approval(&mut self, capability: Capability) {
        self.allow.retain(|c| *c != capability);
        self.deny.retain(|c| *c != capability);
        if !self.ask.contains(&capability) {
            self.ask.push(capability);
            self.ask.sort();
        }
    }

    /// Deny a capability.
    pub fn refuse(&mut self, capability: Capability) {
        self.allow.retain(|c| *c != capability);
        self.ask.retain(|c| *c != capability);
        if !self.deny.contains(&capability) {
            self.deny.push(capability);
            self.deny.sort();
        }
    }

    /// Render the set as a map for the UI.
    pub fn to_map(&self) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for capability in &self.allow {
            map.insert(capability.as_str().to_string(), "allow".to_string());
        }
        for capability in &self.ask {
            map.insert(capability.as_str().to_string(), "ask".to_string());
        }
        for capability in &self.deny {
            map.insert(capability.as_str().to_string(), "deny".to_string());
        }
        map
    }
}

/// A pending approval request shown to the user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub id: String,
    pub capability: Capability,
    pub summary: String,
    pub detail: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
    pub task_id: Option<String>,
}

/// The user's answer to an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalAnswer {
    /// Allow this one action.
    Once,
    /// Allow this capability for the rest of the task.
    Always,
    /// Refuse.
    Reject,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_beats_allow() {
        let mut set = PermissionSet::default_agent();
        set.grant(Capability::Shell);
        set.refuse(Capability::Shell);
        assert_eq!(set.decide(Capability::Shell).decision, Decision::Deny);
    }

    #[test]
    fn unlisted_capability_needs_approval() {
        let set = PermissionSet::default_agent();
        let reason = set.decide(Capability::Connector);
        assert_eq!(reason.decision, Decision::NeedsApproval);
    }

    #[test]
    fn read_only_denies_writes() {
        let set = PermissionSet::read_only();
        assert_eq!(set.decide(Capability::FsRead).decision, Decision::Allow);
        assert_eq!(set.decide(Capability::FsWrite).decision, Decision::Deny);
        assert_eq!(set.decide(Capability::Shell).decision, Decision::Deny);
    }

    #[test]
    fn grant_moves_capability_between_buckets() {
        let mut set = PermissionSet::read_only();
        set.grant(Capability::FsWrite);
        assert_eq!(set.decide(Capability::FsWrite).decision, Decision::Allow);
        set.require_approval(Capability::FsWrite);
        assert_eq!(
            set.decide(Capability::FsWrite).decision,
            Decision::NeedsApproval
        );
    }

    /// The assistant set asks before a write and before a command.
    ///
    /// The sidecar's configuration asks before an edit and before a shell,
    /// so the in-process engine has to ask as well. Otherwise the answer
    /// depends on which engine the person happened to pick, and the
    /// stricter engine looks broken.
    #[test]
    fn the_assistant_set_asks_before_a_write_and_before_a_command() {
        let set = PermissionSet::assistant();
        assert_eq!(
            set.decide(Capability::FsWrite).decision,
            Decision::NeedsApproval
        );
        assert_eq!(
            set.decide(Capability::Shell).decision,
            Decision::NeedsApproval
        );
        assert_eq!(set.decide(Capability::FsRead).decision, Decision::Allow);
        assert_eq!(set.decide(Capability::AppState).decision, Decision::Allow);
    }

    /// The app's own status is readable by default.
    ///
    /// A model that cannot read it answers from memory, and a model that
    /// answers from memory says the OpenCode engine is not running while it
    /// is.
    #[test]
    fn the_status_of_the_app_is_readable_by_default() {
        for set in [
            PermissionSet::read_only(),
            PermissionSet::default_agent(),
            PermissionSet::assistant(),
        ] {
            assert_eq!(set.decide(Capability::AppState).decision, Decision::Allow);
        }
    }

    #[test]
    fn capability_round_trips_through_strings() {
        for capability in [
            Capability::FsRead,
            Capability::Shell,
            Capability::Capture,
            Capability::Connector,
        ] {
            assert_eq!(Capability::parse(capability.as_str()), Some(capability));
        }
        assert_eq!(Capability::parse("nope"), None);
    }
}

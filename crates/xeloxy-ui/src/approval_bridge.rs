//! The approval bridge.
//!
//! Two engines ask for permission in two different ways. The Rig engine
//! calls the shared gate directly. The OpenCode sidecar keeps its own
//! permission queue, so this bridge reads that queue, turns each request
//! into a shared approval, and sends the answer back.
//!
//! The user sees one kind of approval card either way, and the answer is
//! recorded in one audit log.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use xeloxy_security::{
    ApprovalAnswer, ApprovalGate, ApprovalHub, ApprovalPrompt, ApprovalRequest, Capability,
};

/// The capability an OpenCode permission needs.
///
/// A permission that is not known needs [`Capability::Connector`], so an
/// unknown permission is never treated as harmless.
pub fn capability_for_permission(permission: &str) -> Capability {
    let permission = permission.to_ascii_lowercase();
    if permission.contains("bash") || permission.contains("shell") || permission.contains("command")
    {
        Capability::Shell
    } else if permission.contains("edit")
        || permission.contains("write")
        || permission.contains("patch")
        || permission.contains("delete")
    {
        Capability::FsWrite
    } else if permission.contains("read")
        || permission.contains("glob")
        || permission.contains("grep")
    {
        Capability::FsRead
    } else if permission.contains("webfetch")
        || permission.contains("websearch")
        || permission.contains("network")
        || permission.contains("fetch")
    {
        Capability::Network
    } else {
        Capability::Connector
    }
}

/// The answer the sidecar expects.
fn reply_for(answer: ApprovalAnswer) -> &'static str {
    match answer {
        ApprovalAnswer::Once => "once",
        ApprovalAnswer::Always => "always",
        ApprovalAnswer::Reject => "reject",
    }
}

/// A request as the UI shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalView {
    /// The id the UI answers with.
    pub id: String,
    /// What is being asked for, in plain language.
    pub summary: String,
    /// The detail, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The capability the request needs.
    pub capability: String,
    /// The project the request belongs to.
    pub project: String,
    /// The engine that asked.
    pub engine: String,
    /// The task the request belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

/// The pending requests, as the UI shows them.
pub fn pending(hub: &ApprovalHub) -> Vec<ApprovalView> {
    hub.pending()
        .into_iter()
        .map(|item| ApprovalView {
            id: item.id,
            summary: item.summary,
            detail: item.detail,
            capability: item.capability,
            project: item.project,
            engine: item.engine,
            task_id: item.task_id,
        })
        .collect()
}

/// The capabilities allowed for a project.
pub fn grants(hub: &ApprovalHub, project: &str) -> Vec<String> {
    hub.grants(project)
        .into_iter()
        .map(|capability| capability.as_str().to_string())
        .collect()
}

/// The bridge that carries the sidecar's permission queue into the shared
/// gate.
pub struct OpenCodeApprovalBridge {
    hub: Arc<ApprovalHub>,
    /// The requests that have already been asked, so the same request is
    /// not asked twice.
    seen: std::sync::Mutex<std::collections::HashSet<String>>,
}

impl OpenCodeApprovalBridge {
    /// Build the bridge.
    pub fn new(hub: Arc<ApprovalHub>) -> Self {
        Self {
            hub,
            seen: std::sync::Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Ask the gate about every request the sidecar has not answered yet.
    ///
    /// The answer is sent back to the sidecar as soon as the user gives it.
    /// A request that is already answered is left alone.
    pub async fn poll_once(
        &self,
        client: &xeloxy_engine::client::EngineClient,
        project: &str,
    ) -> usize {
        let Ok(requests) = client.permission_requests(project).await else {
            return 0;
        };
        let mut asked = 0usize;
        for request in requests {
            if !self.mark_new(&request.id) {
                continue;
            }
            asked += 1;
            let request_id = request.id.clone();
            let client = client.clone();
            let hub = Arc::clone(&self.hub);
            let project = project.to_string();
            let directory = project.clone();

            // The request is asked in the background: the sidecar keeps
            // waiting while the user decides.
            tokio::spawn(async move {
                let prompt = ApprovalPrompt {
                    request: ApprovalRequest {
                        id: request_id.clone(),
                        capability: capability_for_permission(&request.permission),
                        summary: format!("the agent wants to {}", request.permission),
                        detail: if request.patterns.is_empty() {
                            None
                        } else {
                            Some(request.patterns.join(", "))
                        },
                        created: chrono::Utc::now(),
                        task_id: None,
                    },
                    project,
                    engine: "opencode".to_string(),
                };
                let answer = hub.ask(prompt).await;
                let _ = client
                    .reply_permission(&request_id, reply_for(answer), None, &directory)
                    .await;
            });
        }
        asked
    }

    /// Whether this request has not been seen before.
    fn mark_new(&self, id: &str) -> bool {
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        seen.insert(id.to_string())
    }
}

/// The gate as the engines see it.
pub fn gate(hub: &Arc<ApprovalHub>) -> Arc<dyn ApprovalGate> {
    Arc::clone(hub) as Arc<dyn ApprovalGate>
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_permission_needs_the_shell_capability() {
        assert_eq!(capability_for_permission("bash"), Capability::Shell);
        assert_eq!(capability_for_permission("Bash"), Capability::Shell);
    }

    #[test]
    fn an_edit_permission_needs_the_write_capability() {
        assert_eq!(capability_for_permission("edit"), Capability::FsWrite);
        assert_eq!(capability_for_permission("write"), Capability::FsWrite);
    }

    #[test]
    fn a_read_permission_needs_the_read_capability() {
        assert_eq!(capability_for_permission("read"), Capability::FsRead);
    }

    #[test]
    fn a_network_permission_needs_the_network_capability() {
        assert_eq!(capability_for_permission("webfetch"), Capability::Network);
    }

    #[test]
    fn an_unknown_permission_is_never_treated_as_harmless() {
        assert_eq!(
            capability_for_permission("something-new"),
            Capability::Connector
        );
    }

    #[test]
    fn the_answer_is_translated_to_what_the_sidecar_expects() {
        assert_eq!(reply_for(ApprovalAnswer::Once), "once");
        assert_eq!(reply_for(ApprovalAnswer::Always), "always");
        assert_eq!(reply_for(ApprovalAnswer::Reject), "reject");
    }
}

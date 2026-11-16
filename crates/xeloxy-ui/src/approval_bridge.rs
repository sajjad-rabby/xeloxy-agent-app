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
    /// Whether the request is still waiting, or was left over from a
    /// previous run.
    pub state: xeloxy_security::ApprovalState,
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
            state: item.state,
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
            let session_id = request.session_id.clone().unwrap_or_default();
            let action = request.action.clone();
            let resources = request.resources.clone();
            let client = client.clone();
            let hub = Arc::clone(&self.hub);
            let project = project.to_string();

            // The request is asked in the background: the sidecar keeps
            // waiting while the user decides.
            tokio::spawn(async move {
                let prompt = ApprovalPrompt {
                    request: ApprovalRequest {
                        id: request_id.clone(),
                        capability: capability_for_permission(&action),
                        summary: format!("the agent wants to {}", action),
                        detail: if resources.is_empty() {
                            None
                        } else {
                            Some(resources.join(", "))
                        },
                        created: chrono::Utc::now(),
                        task_id: None,
                    },
                    project,
                    engine: "opencode".to_string(),
                };
                let answer = hub.ask(prompt).await;
                // The reply belongs to the session the request came from.
                let _ = client
                    .reply_permission(&session_id, &request_id, reply_for(answer), None)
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

/// What happened to the sidecar's own memory of a grant.
///
/// The sidecar remembers an "always" answer itself, so withdrawing a
/// grant has to reach the sidecar as well. When it cannot, the person
/// has to be told, because the next matching request would still be
/// allowed without asking.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SidecarRevocation {
    /// The sidecar had nothing saved for this capability.
    NothingToClear,
    /// The sidecar's saved permissions were removed.
    Cleared {
        /// How many were removed.
        count: usize,
    },
    /// The sidecar could not be reached, so its memory is still there.
    CouldNotClear {
        /// Why it could not be reached.
        reason: String,
    },
}

impl SidecarRevocation {
    /// Whether the sidecar's memory is clear.
    pub fn is_clear(&self) -> bool {
        !matches!(self, SidecarRevocation::CouldNotClear { .. })
    }
}

/// Withdraw a grant from the sidecar's own memory.
///
/// The sidecar saves the permissions it was told to allow "always", and
/// it does not ask again for those. A grant that is only withdrawn from
/// XELOXY's gate would therefore still be allowed by the sidecar, so the
/// saved permissions are listed and the matching ones are deleted.
pub async fn revoke_in_sidecar(
    client: &xeloxy_engine::client::EngineClient,
    project: &str,
    capability: Capability,
) -> SidecarRevocation {
    let project_id = match client.permission_project(project).await {
        Ok(Some(project_id)) => project_id,
        // The sidecar does not know this directory, so it cannot have
        // saved anything for it.
        Ok(None) => return SidecarRevocation::NothingToClear,
        Err(err) => {
            return SidecarRevocation::CouldNotClear {
                reason: err.to_string(),
            }
        }
    };

    let saved = match client.saved_permissions(Some(&project_id)).await {
        Ok(saved) => saved,
        Err(err) => {
            return SidecarRevocation::CouldNotClear {
                reason: err.to_string(),
            }
        }
    };

    let mut removed = 0usize;
    for permission in saved {
        if capability_for_permission(&permission.action) != capability {
            continue;
        }
        match client.remove_saved_permission(&permission.id).await {
            Ok(()) => removed += 1,
            Err(err) => {
                return SidecarRevocation::CouldNotClear {
                    reason: err.to_string(),
                }
            }
        }
    }

    if removed == 0 {
        SidecarRevocation::NothingToClear
    } else {
        SidecarRevocation::Cleared { count: removed }
    }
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

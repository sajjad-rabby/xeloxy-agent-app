//! The shared approval gate.
//!
//! Every tool call that needs a decision goes through this hub, whichever
//! engine asked. The hub owns three things:
//!
//! * the pending requests the UI shows as approval cards;
//! * the grants the user gave for a project, which can be revoked;
//! * the audit trail of every decision.
//!
//! The hub never decides on its own. It asks, it waits, and it records what
//! the user said. A capability that needs approval and has no gate attached
//! is refused by the caller, not allowed.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use xeloxy_core::{AppEvent, AvatarState, EventBus};

use crate::audit::{AuditKind, AuditLog};
use crate::permissions::{ApprovalAnswer, ApprovalRequest, Capability};

/// A future that answers an approval request.
pub type ApprovalFuture = Pin<Box<dyn Future<Output = ApprovalAnswer> + Send>>;

/// A request for approval, with the context the gate needs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalPrompt {
    /// What is being asked for.
    pub request: ApprovalRequest,
    /// The project the call belongs to.
    pub project: String,
    /// The engine that asked.
    pub engine: String,
}

/// The trait an engine adapter uses to ask for approval.
///
/// The adapter does not own the approval flow. It asks, and it waits for the
/// answer the UI produces.
pub trait ApprovalGate: Send + Sync {
    /// Ask the user whether `prompt` may proceed.
    fn request(&self, prompt: ApprovalPrompt) -> ApprovalFuture;
}

/// A pending request as the UI sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingApproval {
    pub id: String,
    pub capability: String,
    pub summary: String,
    pub detail: Option<String>,
    pub project: String,
    pub engine: String,
    pub task_id: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
}

struct Pending {
    prompt: ApprovalPrompt,
    sender: oneshot::Sender<ApprovalAnswer>,
}

#[derive(Default)]
struct HubState {
    pending: HashMap<String, Pending>,
    /// Capabilities the user allowed for a project.
    grants: HashMap<String, HashSet<Capability>>,
}

/// The shared approval gate.
pub struct ApprovalHub {
    inner: Mutex<HubState>,
    audit: AuditLog,
    bus: EventBus,
    /// A handle to the hub itself, so the trait implementation can hand the
    /// future a live hub without the hub holding a strong reference to
    /// itself.
    self_ref: std::sync::OnceLock<std::sync::Weak<ApprovalHub>>,
}

impl std::fmt::Debug for ApprovalHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalHub").finish_non_exhaustive()
    }
}

impl ApprovalHub {
    /// Build a hub that records to `audit` and announces on `bus`.
    pub fn new(audit: AuditLog, bus: EventBus) -> Arc<Self> {
        let hub = Arc::new(Self {
            inner: Mutex::new(HubState::default()),
            audit,
            bus,
            self_ref: std::sync::OnceLock::new(),
        });
        let _ = hub.self_ref.set(Arc::downgrade(&hub));
        hub
    }

    /// Ask the user and wait for the answer.
    ///
    /// A capability the user already allowed for this project is answered
    /// straight away, without a prompt. Everything else becomes a pending
    /// request the UI can show.
    pub async fn ask(&self, prompt: ApprovalPrompt) -> ApprovalAnswer {
        if self.is_granted(&prompt.project, prompt.request.capability) {
            self.audit.record(
                AuditKind::Permission,
                format!(
                    "{} allowed for this project",
                    prompt.request.capability.as_str()
                ),
                Some(&prompt.engine),
                Some(prompt.request.capability.as_str()),
                Some("allow"),
                serde_json::json!({
                    "engine": prompt.engine,
                    "project": prompt.project,
                    "reason": "already granted for this project",
                }),
            );
            return ApprovalAnswer::Always;
        }

        let id = prompt.request.id.clone();
        let (sender, receiver) = oneshot::channel();
        {
            let mut state = self.lock();
            state.pending.insert(
                id.clone(),
                Pending {
                    prompt: prompt.clone(),
                    sender,
                },
            );
        }

        self.audit.record(
            AuditKind::Permission,
            prompt.request.summary.clone(),
            Some(&prompt.engine),
            Some(prompt.request.capability.as_str()),
            Some("ask"),
            serde_json::json!({
                "engine": prompt.engine,
                "project": prompt.project,
                "request_id": id,
            }),
        );
        self.bus.publish(AppEvent::AvatarState {
            state: AvatarState::AwaitingApproval,
        });

        let answer = receiver.await.unwrap_or(ApprovalAnswer::Reject);

        if answer == ApprovalAnswer::Always {
            self.grant(&prompt.project, prompt.request.capability);
        }
        self.audit.record(
            AuditKind::Permission,
            prompt.request.summary.clone(),
            Some(&prompt.engine),
            Some(prompt.request.capability.as_str()),
            Some(match answer {
                ApprovalAnswer::Once => "allow_once",
                ApprovalAnswer::Always => "allow_always",
                ApprovalAnswer::Reject => "deny",
            }),
            serde_json::json!({
                "engine": prompt.engine,
                "project": prompt.project,
                "request_id": id,
            }),
        );
        answer
    }

    /// Answer a pending request.
    ///
    /// Returns `false` when the request is not pending any more, which is
    /// what the UI sees when a request was already answered.
    pub fn answer(&self, id: &str, answer: ApprovalAnswer) -> bool {
        let pending = {
            let mut state = self.lock();
            state.pending.remove(id)
        };
        let Some(pending) = pending else {
            return false;
        };
        let _ = pending.sender.send(answer);
        true
    }

    /// The requests waiting for an answer.
    pub fn pending(&self) -> Vec<PendingApproval> {
        let state = self.lock();
        let mut list: Vec<PendingApproval> = state
            .pending
            .iter()
            .map(|(id, pending)| PendingApproval {
                id: id.clone(),
                capability: pending.prompt.request.capability.as_str().to_string(),
                summary: pending.prompt.request.summary.clone(),
                detail: pending.prompt.request.detail.clone(),
                project: pending.prompt.project.clone(),
                engine: pending.prompt.engine.clone(),
                task_id: pending.prompt.request.task_id.clone(),
                created: pending.prompt.request.created,
            })
            .collect();
        list.sort_by_key(|item| item.created);
        list
    }

    /// How many requests are waiting.
    pub fn pending_count(&self) -> usize {
        self.lock().pending.len()
    }

    /// Whether a capability is already allowed for a project.
    pub fn is_granted(&self, project: &str, capability: Capability) -> bool {
        self.lock()
            .grants
            .get(project)
            .map(|set| set.contains(&capability))
            .unwrap_or(false)
    }

    /// Allow a capability for a project.
    pub fn grant(&self, project: &str, capability: Capability) {
        self.lock()
            .grants
            .entry(project.to_string())
            .or_default()
            .insert(capability);
    }

    /// The capabilities allowed for a project.
    pub fn grants(&self, project: &str) -> Vec<Capability> {
        let state = self.lock();
        let mut list: Vec<Capability> = state
            .grants
            .get(project)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default();
        list.sort_by_key(|capability| capability.as_str());
        list
    }

    /// Withdraw a grant. Returns `true` when one was withdrawn.
    pub fn revoke(&self, project: &str, capability: Capability) -> bool {
        let removed = self
            .lock()
            .grants
            .get_mut(project)
            .map(|set| set.remove(&capability))
            .unwrap_or(false);
        if removed {
            self.audit.record(
                AuditKind::Permission,
                format!("{} withdrawn for this project", capability.as_str()),
                None,
                Some(capability.as_str()),
                Some("revoke"),
                serde_json::json!({ "project": project }),
            );
        }
        removed
    }

    /// Refuse every pending request.
    ///
    /// Used when the app shuts down, so no tool call is left waiting for an
    /// answer that will never come.
    pub fn refuse_all(&self) -> usize {
        let pending: Vec<Pending> = {
            let mut state = self.lock();
            state.pending.drain().map(|(_, pending)| pending).collect()
        };
        let count = pending.len();
        for item in pending {
            let _ = item.sender.send(ApprovalAnswer::Reject);
        }
        count
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HubState> {
        // A poisoned lock means a previous holder panicked. The hub's state
        // is plain data, so the data is still usable.
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }
}

impl ApprovalGate for ApprovalHub {
    fn request(&self, prompt: ApprovalPrompt) -> ApprovalFuture {
        let hub = self.self_ref.get().and_then(|weak| weak.upgrade());
        Box::pin(async move {
            match hub {
                Some(hub) => hub.ask(prompt).await,
                // The hub is gone, so nobody can answer. Refusing is the only
                // safe answer.
                None => ApprovalAnswer::Reject,
            }
        })
    }
}

/// A test that the hub can be used through an `Arc`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::redact::Redactor;

    fn hub(dir: &std::path::Path) -> Arc<ApprovalHub> {
        let audit = AuditLog::new(dir.join("audit.jsonl"), Redactor::new());
        ApprovalHub::new(audit, EventBus::default())
    }

    fn prompt(id: &str, capability: Capability) -> ApprovalPrompt {
        ApprovalPrompt {
            request: ApprovalRequest {
                id: id.to_string(),
                capability,
                summary: format!("do {id}"),
                detail: None,
                created: chrono::Utc::now(),
                task_id: Some("tsk_1".to_string()),
            },
            project: "E:\\work".to_string(),
            engine: "rig".to_string(),
        }
    }

    #[tokio::test]
    async fn a_denied_request_is_refused_and_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());

        let ask = {
            let hub = Arc::clone(&hub);
            tokio::spawn(async move { hub.ask(prompt("r1", Capability::FsWrite)).await })
        };

        // Wait for the request to be pending.
        for _ in 0..50 {
            if hub.pending_count() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(hub.pending_count(), 1);
        assert!(hub.answer("r1", ApprovalAnswer::Reject));

        let answer = ask.await.expect("the ask finished");
        assert_eq!(answer, ApprovalAnswer::Reject);
        assert_eq!(hub.pending_count(), 0);

        let entries = hub.audit.read_all();
        assert!(entries
            .iter()
            .any(|entry| entry.outcome.as_deref() == Some("deny")));
    }

    #[tokio::test]
    async fn an_always_answer_grants_the_capability_for_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());

        let ask = {
            let hub = Arc::clone(&hub);
            tokio::spawn(async move { hub.ask(prompt("r2", Capability::FsWrite)).await })
        };
        for _ in 0..50 {
            if hub.pending_count() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(hub.answer("r2", ApprovalAnswer::Always));
        assert_eq!(ask.await.expect("the ask finished"), ApprovalAnswer::Always);

        assert!(hub.is_granted("E:\\work", Capability::FsWrite));
        assert_eq!(hub.grants("E:\\work"), vec![Capability::FsWrite]);

        // A second request for the same capability is answered without a
        // prompt.
        let answer = hub.ask(prompt("r3", Capability::FsWrite)).await;
        assert_eq!(answer, ApprovalAnswer::Always);
        assert_eq!(hub.pending_count(), 0);
    }

    #[tokio::test]
    async fn a_grant_can_be_revoked() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());
        hub.grant("E:\\work", Capability::Shell);

        assert!(hub.is_granted("E:\\work", Capability::Shell));
        assert!(hub.revoke("E:\\work", Capability::Shell));
        assert!(!hub.is_granted("E:\\work", Capability::Shell));
        assert!(!hub.revoke("E:\\work", Capability::Shell));
    }

    #[tokio::test]
    async fn a_grant_does_not_leak_into_another_project() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());
        hub.grant("E:\\work", Capability::FsWrite);

        assert!(!hub.is_granted("E:\\other", Capability::FsWrite));
    }

    #[tokio::test]
    async fn refusing_everything_closes_the_pending_requests() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());

        let ask = {
            let hub = Arc::clone(&hub);
            tokio::spawn(async move { hub.ask(prompt("r4", Capability::Shell)).await })
        };
        for _ in 0..50 {
            if hub.pending_count() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(hub.refuse_all(), 1);
        assert_eq!(ask.await.expect("the ask finished"), ApprovalAnswer::Reject);
    }
}

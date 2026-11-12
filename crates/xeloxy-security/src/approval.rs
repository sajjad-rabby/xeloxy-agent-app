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
use std::path::{Path, PathBuf};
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

/// Whether a pending request is still waiting for an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    /// The request is waiting for an answer.
    Waiting,
    /// The request was left over from a previous run.
    ///
    /// The work it belonged to is gone, so it cannot be answered. It is
    /// shown rather than dropped, because a request that vanishes
    /// without a word looks like the app lost it.
    Abandoned,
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
    /// Whether the request is still waiting.
    #[serde(default = "waiting_state")]
    pub state: ApprovalState,
}

fn waiting_state() -> ApprovalState {
    ApprovalState::Waiting
}

/// What happened to an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerOutcome {
    /// The request was waiting and the answer was delivered.
    Answered,
    /// The request was not waiting any more.
    NotPending,
    /// The request was left over from a previous run, so there was
    /// nothing to answer.
    Abandoned,
}

/// The file the pending requests are kept in.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredApprovals {
    /// The shape of the file, so a future change can be told apart.
    #[serde(default = "store_version")]
    version: u32,
    /// The requests that were waiting.
    #[serde(default)]
    pending: Vec<PendingApproval>,
}

fn store_version() -> u32 {
    1
}

struct Pending {
    prompt: ApprovalPrompt,
    sender: oneshot::Sender<ApprovalAnswer>,
}

#[derive(Default)]
struct HubState {
    pending: HashMap<String, Pending>,
    /// The requests that were left over from a previous run.
    abandoned: HashMap<String, PendingApproval>,
    /// Capabilities the user allowed for a project.
    grants: HashMap<String, HashSet<Capability>>,
}

/// The shared approval gate.
pub struct ApprovalHub {
    inner: Mutex<HubState>,
    audit: AuditLog,
    bus: EventBus,
    /// Where the pending requests are kept, so they survive a restart.
    store: Option<PathBuf>,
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
        Self::build(audit, bus, None)
    }

    /// Build a hub that also keeps the pending requests in a file.
    ///
    /// The requests that were waiting when the app was closed are brought
    /// back as abandoned: the work they belonged to is gone, so they
    /// cannot be answered, but the person can see that they were left
    /// behind rather than lost.
    pub fn with_store(audit: AuditLog, bus: EventBus, path: PathBuf) -> Arc<Self> {
        let restored = read_store(&path);
        Self::build(audit, bus, Some((path, restored)))
    }

    fn build(
        audit: AuditLog,
        bus: EventBus,
        store: Option<(PathBuf, Vec<PendingApproval>)>,
    ) -> Arc<Self> {
        let (path, restored) = match store {
            Some((path, restored)) => (Some(path), restored),
            None => (None, Vec::new()),
        };
        let hub = Arc::new(Self {
            inner: Mutex::new(HubState {
                abandoned: restored
                    .into_iter()
                    .map(|item| (item.id.clone(), item))
                    .collect(),
                ..HubState::default()
            }),
            audit,
            bus,
            store: path,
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
        self.persist();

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
    /// Returns what happened, so the UI can tell the difference between a
    /// request that was answered and one that was left over from a
    /// previous run.
    pub fn answer(&self, id: &str, answer: ApprovalAnswer) -> AnswerOutcome {
        let pending = {
            let mut state = self.lock();
            state.pending.remove(id)
        };
        let Some(pending) = pending else {
            let abandoned = self.lock().abandoned.contains_key(id);
            return if abandoned {
                AnswerOutcome::Abandoned
            } else {
                AnswerOutcome::NotPending
            };
        };
        let _ = pending.sender.send(answer);
        self.persist();
        AnswerOutcome::Answered
    }

    /// Put an abandoned request away.
    ///
    /// The work it belonged to is gone, so there is nothing to answer.
    /// The person can still put it away, so it does not sit in the list
    /// for ever.
    pub fn dismiss(&self, id: &str) -> bool {
        let removed = self.lock().abandoned.remove(id).is_some();
        if removed {
            self.persist();
        }
        removed
    }

    /// The requests waiting for an answer, and the ones left behind.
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
                state: ApprovalState::Waiting,
            })
            .collect();
        list.extend(state.abandoned.values().cloned());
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
    ///
    /// The record of what was waiting is kept: the work is gone, so the
    /// requests cannot be answered, but the person is shown that they were
    /// left behind rather than lost.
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

    /// Write the pending requests down, so they survive a restart.
    ///
    /// The file holds the requests that are waiting. The ones that were
    /// left over from a previous run are not written again: they are
    /// already in the file, and they are not waiting for anything.
    fn persist(&self) {
        let Some(path) = self.store.as_ref() else {
            return;
        };
        let pending: Vec<PendingApproval> = {
            let state = self.lock();
            state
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
                    state: ApprovalState::Waiting,
                })
                .collect()
        };
        if let Err(err) = write_store(path, &pending) {
            tracing::warn!(
                target: "xeloxy::security",
                "the pending requests could not be written: {err}"
            );
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HubState> {
        // A poisoned lock means a previous holder panicked. The hub's state
        // is plain data, so the data is still usable.
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }
}

/// Read the requests that were waiting when the app was closed.
///
/// A file that cannot be read is not a reason to refuse to start, so the
/// requests are simply none.
fn read_store(path: &Path) -> Vec<PendingApproval> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(stored) = serde_json::from_str::<StoredApprovals>(&raw) else {
        tracing::warn!(
            target: "xeloxy::security",
            "the pending requests file could not be read"
        );
        return Vec::new();
    };
    stored
        .pending
        .into_iter()
        .map(|mut item| {
            item.state = ApprovalState::Abandoned;
            item
        })
        .collect()
}

/// Write the requests that are waiting.
fn write_store(path: &Path, pending: &[PendingApproval]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let stored = StoredApprovals {
        version: store_version(),
        pending: pending.to_vec(),
    };
    let raw = serde_json::to_string_pretty(&stored)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    std::fs::write(path, raw)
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
        assert_eq!(
            hub.answer("r1", ApprovalAnswer::Reject),
            AnswerOutcome::Answered
        );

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
        assert_eq!(
            hub.answer("r2", ApprovalAnswer::Always),
            AnswerOutcome::Answered
        );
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

    /// A grant that was withdrawn asks again the next time.
    ///
    /// This is the truth a withdrawal has to have: the next matching
    /// request is a question again, not an answer the gate already knows.
    #[tokio::test]
    async fn a_revoked_grant_asks_again_the_next_time() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());
        hub.grant("E:\\work", Capability::Shell);

        // While the grant stands, the request is answered without a prompt.
        let answer = hub.ask(prompt("r5", Capability::Shell)).await;
        assert_eq!(answer, ApprovalAnswer::Always);
        assert_eq!(hub.pending_count(), 0);

        // Once it is withdrawn, the next matching request asks again.
        assert!(hub.revoke("E:\\work", Capability::Shell));

        let ask = {
            let hub = Arc::clone(&hub);
            tokio::spawn(async move { hub.ask(prompt("r6", Capability::Shell)).await })
        };
        for _ in 0..50 {
            if hub.pending_count() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(hub.pending_count(), 1);
        assert_eq!(
            hub.answer("r6", ApprovalAnswer::Reject),
            AnswerOutcome::Answered
        );
        assert_eq!(ask.await.expect("the ask finished"), ApprovalAnswer::Reject);
    }

    /// A request that was waiting when the app closed comes back as
    /// abandoned, and it cannot be answered.
    #[tokio::test]
    async fn a_request_left_over_from_a_previous_run_comes_back_as_abandoned() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("approvals.json");

        // The first run leaves a request waiting.
        {
            let hub = hub_with_store(dir.path(), &store);
            let ask = {
                let hub = Arc::clone(&hub);
                tokio::spawn(async move { hub.ask(prompt("r7", Capability::FsWrite)).await })
            };
            for _ in 0..50 {
                if hub.pending_count() == 1 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert_eq!(hub.pending_count(), 1);
            // The app is closed, so the waiting call is gone.
            hub.refuse_all();
            let _ = ask.await;
        }

        // The second run finds it, and says it was left behind.
        let hub = hub_with_store(dir.path(), &store);
        let pending = hub.pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, "r7");
        assert_eq!(pending[0].state, ApprovalState::Abandoned);

        // There is nothing to answer, and the person can put it away.
        assert_eq!(
            hub.answer("r7", ApprovalAnswer::Reject),
            AnswerOutcome::Abandoned
        );
        assert!(hub.dismiss("r7"));
        assert!(hub.pending().is_empty());
    }

    /// A request that was answered is not left behind.
    #[tokio::test]
    async fn an_answered_request_is_not_left_behind() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("approvals.json");

        {
            let hub = hub_with_store(dir.path(), &store);
            let ask = {
                let hub = Arc::clone(&hub);
                tokio::spawn(async move { hub.ask(prompt("r8", Capability::Shell)).await })
            };
            for _ in 0..50 {
                if hub.pending_count() == 1 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            hub.answer("r8", ApprovalAnswer::Reject);
            let _ = ask.await;
        }

        let hub = hub_with_store(dir.path(), &store);
        assert!(hub.pending().is_empty());
    }

    /// A hub that keeps the pending requests in a file.
    fn hub_with_store(dir: &std::path::Path, store: &std::path::Path) -> Arc<ApprovalHub> {
        let audit = AuditLog::new(dir.join("audit.jsonl"), Redactor::new());
        ApprovalHub::with_store(audit, EventBus::default(), store.to_path_buf())
    }
}

//! Cancelling a running message.
//!
//! The person can stop a message that is taking too long. Stopping it has to
//! reach the request that is actually in flight, not only the browser, so the
//! engine stops working on it instead of finishing into the void.
//!
//! One run is kept per conversation. A second run is not allowed to replace
//! the first one: XELOXY admits one run at a time and turns another
//! submission into a durable queue item instead.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio_util::sync::CancellationToken;

/// One run that is currently in flight.
#[derive(Clone)]
struct ActiveRun {
    token: CancellationToken,
    run_id: String,
    engine: String,
    generation: u64,
}

/// The run that is currently in flight for a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveRunInfo {
    pub run_id: String,
    pub engine: String,
    pub generation: u64,
}

/// Proof that a run was admitted for a conversation.
///
/// The permit owns the cancellation token. It is released when it is dropped,
/// including when a run fails before it reaches the engine, so a failed
/// preflight cannot leave the conversation permanently busy.
#[derive(Clone)]
pub struct RunPermit {
    token: CancellationToken,
    run_id: String,
    owner: ChatCancels,
    conversation_id: String,
}

impl RunPermit {
    /// The token the engine watches.
    pub fn token(&self) -> &CancellationToken {
        &self.token
    }

    /// The admitted run id.
    pub fn run_id(&self) -> &str {
        &self.run_id
    }
}

impl Drop for RunPermit {
    fn drop(&mut self) {
        self.owner.remove_if(&self.conversation_id, &self.run_id);
    }
}

/// The tokens of the runs that are in flight.
#[derive(Clone, Default)]
pub struct ChatCancels {
    tokens: Arc<Mutex<HashMap<String, ActiveRun>>>,
}

impl ChatCancels {
    fn tokens(&self) -> MutexGuard<'_, HashMap<String, ActiveRun>> {
        self.tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Admit a run when the conversation has no run in flight.
    ///
    /// The method refuses a second run instead of replacing the first one.
    /// Callers that want the older run stopped must use [`Self::cancel`]
    /// explicitly.
    pub async fn try_register(
        &self,
        key: &str,
        run_id: &str,
        engine: &str,
        generation: u64,
    ) -> Option<RunPermit> {
        let mut tokens = self.tokens();
        if tokens.contains_key(key) {
            return None;
        }
        let token = CancellationToken::new();
        tokens.insert(
            key.to_string(),
            ActiveRun {
                token: token.clone(),
                run_id: run_id.to_string(),
                engine: engine.to_string(),
                generation,
            },
        );
        Some(RunPermit {
            token,
            run_id: run_id.to_string(),
            owner: self.clone(),
            conversation_id: key.to_string(),
        })
    }

    /// Ask a run to stop.
    pub async fn cancel(&self, key: &str) -> bool {
        let tokens = self.tokens();
        match tokens.get(key) {
            Some(run) => {
                run.token.cancel();
                true
            }
            None => false,
        }
    }

    /// Forget a run that has finished.
    ///
    /// The id is checked so an older run cannot remove the token of a newer
    /// run in the same conversation.
    pub async fn finish(&self, key: &str, run_id: &str) {
        self.remove_if(key, run_id);
    }

    /// Whether a run is in flight for this conversation.
    pub async fn is_running(&self, key: &str) -> bool {
        self.tokens().contains_key(key)
    }

    /// The id of the run that is in flight for this conversation.
    pub async fn active_run_id(&self, key: &str) -> Option<String> {
        self.tokens().get(key).map(|run| run.run_id.clone())
    }

    /// The run that is in flight for this conversation.
    pub async fn active_run(&self, key: &str) -> Option<ActiveRunInfo> {
        self.tokens().get(key).map(|run| ActiveRunInfo {
            run_id: run.run_id.clone(),
            engine: run.engine.clone(),
            generation: run.generation,
        })
    }

    /// Record the engine that was actually selected for an admitted run.
    pub async fn update_engine(&self, key: &str, run_id: &str, engine: &str) {
        let mut tokens = self.tokens();
        if let Some(run) = tokens.get_mut(key) {
            if run.run_id == run_id {
                run.engine = engine.to_string();
            }
        }
    }

    fn remove_if(&self, key: &str, run_id: &str) {
        let mut tokens = self.tokens();
        if tokens
            .get(key)
            .is_some_and(|run| run.run_id.as_str() == run_id)
        {
            tokens.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_cancelled_run_is_told_to_stop() {
        let cancels = ChatCancels::default();
        let permit = cancels
            .try_register("conversation-1", "run-1", "rig", 0)
            .await
            .expect("the run is admitted");
        assert!(!permit.token().is_cancelled());

        assert!(cancels.cancel("conversation-1").await);
        assert!(permit.token().is_cancelled());
    }

    #[tokio::test]
    async fn cancelling_a_finished_run_does_nothing() {
        let cancels = ChatCancels::default();
        let permit = cancels
            .try_register("conversation-1", "run-1", "rig", 0)
            .await
            .expect("the run is admitted");
        cancels.finish("conversation-1", permit.run_id()).await;

        assert!(!cancels.cancel("conversation-1").await);
        assert!(!cancels.is_running("conversation-1").await);
    }

    #[tokio::test]
    async fn a_second_run_is_not_admitted_while_the_first_is_active() {
        let cancels = ChatCancels::default();
        let first = cancels
            .try_register("conversation-1", "run-1", "rig", 0)
            .await
            .expect("the first run is admitted");
        assert!(cancels
            .try_register("conversation-1", "run-2", "rig", 0)
            .await
            .is_none());

        cancels.cancel("conversation-1").await;
        assert!(first.token().is_cancelled());
    }

    #[tokio::test]
    async fn dropping_a_permit_releases_the_conversation() {
        let cancels = ChatCancels::default();
        {
            let _permit = cancels
                .try_register("conversation-1", "run-1", "rig", 0)
                .await
                .expect("the run is admitted");
            assert!(cancels.is_running("conversation-1").await);
        }
        assert!(!cancels.is_running("conversation-1").await);
    }
}

//! Cancelling a running message.
//!
//! The person can stop a message that is taking too long. Stopping it has to
//! reach the request that is actually in flight, not only the browser, so the
//! engine stops working on it instead of finishing into the void.
//!
//! One token is kept per conversation. A second message in the same
//! conversation replaces the token of the first, so a message that was
//! already finished is never cancelled by a later one.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// The tokens of the runs that are in flight.
#[derive(Clone, Default)]
pub struct ChatCancels {
    tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl ChatCancels {
    /// A token for a run that is about to start.
    ///
    /// The token of an earlier run in the same conversation is dropped, so a
    /// message that already finished is never cancelled by a later one.
    pub async fn register(&self, key: &str) -> CancellationToken {
        let token = CancellationToken::new();
        let mut tokens = self.tokens.lock().await;
        tokens.insert(key.to_string(), token.clone());
        token
    }

    /// Ask a run to stop.
    pub async fn cancel(&self, key: &str) -> bool {
        let tokens = self.tokens.lock().await;
        match tokens.get(key) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// Forget a run that has finished.
    pub async fn finish(&self, key: &str) {
        let mut tokens = self.tokens.lock().await;
        tokens.remove(key);
    }

    /// Whether a run is in flight for this conversation.
    pub async fn is_running(&self, key: &str) -> bool {
        let tokens = self.tokens.lock().await;
        tokens.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_cancelled_run_is_told_to_stop() {
        let cancels = ChatCancels::default();
        let token = cancels.register("conversation-1").await;
        assert!(!token.is_cancelled());

        assert!(cancels.cancel("conversation-1").await);
        assert!(token.is_cancelled());
    }

    #[tokio::test]
    async fn cancelling_a_finished_run_does_nothing() {
        let cancels = ChatCancels::default();
        cancels.register("conversation-1").await;
        cancels.finish("conversation-1").await;

        assert!(!cancels.cancel("conversation-1").await);
        assert!(!cancels.is_running("conversation-1").await);
    }

    #[tokio::test]
    async fn a_new_run_replaces_the_token_of_the_old_one() {
        let cancels = ChatCancels::default();
        let first = cancels.register("conversation-1").await;
        let second = cancels.register("conversation-1").await;

        cancels.cancel("conversation-1").await;

        assert!(second.is_cancelled(), "the run in flight is stopped");
        assert!(
            !first.is_cancelled(),
            "the earlier run already finished and is not touched"
        );
    }
}

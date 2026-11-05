//! A guard against running the same side-effecting tool call twice.
//!
//! A model can ask for the same tool call twice in one turn: once because it
//! did not see the result, and once because it genuinely wants to repeat the
//! action. The first case is harmless, the second is not. A tool that sends a
//! message, writes a file or charges an account must not run twice for one
//! request.
//!
//! The guard therefore records every side-effecting call per turn, keyed by
//! the capability name and a fingerprint of the arguments. A second identical
//! call in the same turn is refused. Read-only tools are not restricted,
//! because running them twice changes nothing.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::Value;
use xeloxy_core::{Result, XeloxyError};

/// How many turns are remembered before the oldest are dropped.
const MAX_TRACKED_TURNS: usize = 64;

/// What happened to one call in one turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRecord {
    pub capability: String,
    /// A fingerprint of the arguments, not the arguments themselves.
    pub fingerprint: u64,
    pub at_ms: u64,
}

/// The calls made during one turn.
#[derive(Debug, Default)]
struct TurnRecord {
    executions: Vec<ExecutionRecord>,
}

/// Refuses a repeated side-effecting call within one turn.
#[derive(Debug, Default)]
pub struct ReplayGuard {
    turns: Mutex<HashMap<String, TurnRecord>>,
}

impl ReplayGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Claim the right to run a call.
    ///
    /// Returns an error when the same side-effecting call already ran in this
    /// turn. A read-only call is always allowed.
    pub fn claim(
        &self,
        turn_id: &str,
        capability: &str,
        args: &Value,
        side_effecting: bool,
        now_ms: u64,
    ) -> Result<()> {
        if !side_effecting {
            return Ok(());
        }
        let fingerprint = fingerprint(capability, args);
        let mut turns = self
            .turns
            .lock()
            .map_err(|_| XeloxyError::Engine("the replay guard could not be locked".to_string()))?;
        prune(&mut turns);
        let turn = turns.entry(turn_id.to_string()).or_default();
        if turn
            .executions
            .iter()
            .any(|record| record.fingerprint == fingerprint)
        {
            return Err(XeloxyError::Engine(format!(
                "`{capability}` already ran in this turn; it was not run again"
            )));
        }
        turn.executions.push(ExecutionRecord {
            capability: capability.to_string(),
            fingerprint,
            at_ms: now_ms,
        });
        Ok(())
    }

    /// The calls made during one turn.
    pub fn executions(&self, turn_id: &str) -> Vec<ExecutionRecord> {
        let Ok(turns) = self.turns.lock() else {
            return Vec::new();
        };
        turns
            .get(turn_id)
            .map(|turn| turn.executions.clone())
            .unwrap_or_default()
    }

    /// Forget a turn. The next turn starts from a clean slate.
    pub fn end_turn(&self, turn_id: &str) {
        if let Ok(mut turns) = self.turns.lock() {
            turns.remove(turn_id);
        }
    }

    /// Forget every turn.
    pub fn reset(&self) {
        if let Ok(mut turns) = self.turns.lock() {
            turns.clear();
        }
    }
}

/// Drop the oldest turns when too many are remembered.
fn prune(turns: &mut HashMap<String, TurnRecord>) {
    while turns.len() > MAX_TRACKED_TURNS {
        let Some(oldest) = turns
            .iter()
            .min_by_key(|(_, turn)| {
                turn.executions
                    .iter()
                    .map(|record| record.at_ms)
                    .min()
                    .unwrap_or(u64::MAX)
            })
            .map(|(id, _)| id.clone())
        else {
            break;
        };
        turns.remove(&oldest);
    }
}

/// A stable fingerprint of a capability and its arguments.
///
/// The arguments are serialised in the canonical order `serde_json` uses for
/// maps, so two calls with the same content in a different key order share a
/// fingerprint.
pub fn fingerprint(capability: &str, args: &Value) -> u64 {
    let payload = format!("{capability}\u{1f}{args}");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in payload.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_repeated_side_effecting_call_is_refused() {
        let guard = ReplayGuard::new();
        guard
            .claim("turn-1", "mail::send", &json!({"to": "a@b.c"}), true, 1)
            .expect("the first call is allowed");
        let err = guard
            .claim("turn-1", "mail::send", &json!({"to": "a@b.c"}), true, 2)
            .expect_err("the second call must be refused");
        assert!(err.to_string().contains("already ran"));
    }

    #[test]
    fn a_read_only_call_may_repeat() {
        let guard = ReplayGuard::new();
        guard
            .claim("turn-1", "files::read", &json!({"path": "a"}), false, 1)
            .expect("allowed");
        guard
            .claim("turn-1", "files::read", &json!({"path": "a"}), false, 2)
            .expect("a read-only call may repeat");
    }

    #[test]
    fn different_arguments_are_a_different_call() {
        let guard = ReplayGuard::new();
        guard
            .claim("turn-1", "mail::send", &json!({"to": "a@b.c"}), true, 1)
            .expect("allowed");
        guard
            .claim("turn-1", "mail::send", &json!({"to": "d@e.f"}), true, 2)
            .expect("a different message is a different call");
    }

    #[test]
    fn the_key_order_does_not_change_the_fingerprint() {
        let one = fingerprint("x", &json!({"a": 1, "b": 2}));
        let two = fingerprint("x", &json!({"b": 2, "a": 1}));
        assert_eq!(one, two);
    }

    #[test]
    fn a_new_turn_starts_clean() {
        let guard = ReplayGuard::new();
        guard
            .claim("turn-1", "mail::send", &json!({}), true, 1)
            .expect("allowed");
        guard
            .claim("turn-2", "mail::send", &json!({}), true, 2)
            .expect("a later turn may run the same call");
        guard.end_turn("turn-1");
        assert!(guard.executions("turn-1").is_empty());
    }

    #[test]
    fn the_guard_remembers_what_ran() {
        let guard = ReplayGuard::new();
        guard
            .claim("turn-1", "mail::send", &json!({"to": "a@b.c"}), true, 7)
            .expect("allowed");
        let records = guard.executions("turn-1");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].capability, "mail::send");
        assert_eq!(records[0].at_ms, 7);
    }
}

//! XELOXY memory engine.
//!
//! A Karpathy-style markdown wiki with a pure Rust BM25 index, a JSON
//! knowledge graph, confidence decay, the twelve lifecycle hooks and the
//! self-learning skill synthesis loop.

pub mod bm25;
pub mod decay;
pub mod graph;
pub mod hooks;
pub mod skills;
pub mod store;
pub mod wiki;

pub use bm25::{Bm25Index, ScoredDoc};
pub use decay::decay_confidence;
pub use graph::{Entity, KnowledgeGraph, Relation};
pub use hooks::{HookEvent, HookOutcome, HookRunner, ALL_HOOKS};
pub use skills::{SkillSynthesizer, WorkflowSummary};
pub use store::{MemoryStore, SearchHit, WikiEntry};
pub use wiki::WikiDocument;

#[cfg(test)]
mod tests;

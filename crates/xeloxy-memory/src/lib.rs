//! XELOXY memory engine.
//!
//! A Karpathy-style markdown wiki with a pure Rust BM25 index, a JSON
//! knowledge graph, confidence decay, the twelve lifecycle hooks and the
//! self-learning skill synthesis loop.
//!
//! The wiki files are the authoritative record; the index and the graph are
//! derived artifacts that can always be rebuilt. Every write is atomic,
//! every fact carries its origin and its workspace, and the store can be
//! backed up, restored, exported, pruned and forgotten.

pub mod bm25;
pub mod decay;
pub mod governance;
pub mod graph;
pub mod hooks;
pub mod skills;
pub mod store;
pub mod wiki;

pub use bm25::{Bm25Index, ScoredDoc};
pub use decay::decay_confidence;
pub use governance::{
    write_atomic, write_atomic_bytes, BackupFile, BackupManifest, ExportBundle, ExportedDocument,
    IndexStatus, RetentionPolicy, DEFAULT_WORKSPACE, MEMORY_SCHEMA_VERSION,
};
pub use graph::{Entity, KnowledgeGraph, Relation};
pub use hooks::{HookEvent, HookOutcome, HookRunner, ALL_HOOKS};
pub use skills::{SkillSynthesizer, WorkflowSummary};
pub use store::{MemoryStore, SearchHit, WikiEntry};
pub use wiki::WikiDocument;

#[cfg(test)]
mod tests;

//! On demand migration engine.
//!
//! Imports skills, memories, rules, provider keys and MCP server definitions
//! from OpenCode, Claude Code, OpenClaw, Hermes, Cursor, Windsurf, Cline,
//! Dot, OpenWork and Laya/LAI setups.

pub mod apply;
pub mod plan;
pub mod sources;

pub use apply::{MigrationEngine, MigrationReport};
pub use plan::{ItemKind, MigrationItem, MigrationPayload, MigrationPlan};
pub use sources::{MigrationSource, SourceDetector};

#[cfg(test)]
mod tests;

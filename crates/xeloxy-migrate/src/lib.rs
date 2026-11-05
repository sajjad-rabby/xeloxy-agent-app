//! On demand migration engine.
//!
//! Imports skills, memories, rules, provider keys and MCP server definitions
//! from OpenCode, Claude Code, OpenClaw, Hermes, Cursor, Windsurf, Cline,
//! Dot, OpenWork and Laya/LAI setups.
//!
//! Every import lands somewhere the runtime reads: memories and rules become
//! wiki pages the search index picks up, MCP servers are merged into the
//! registry the supervisor loads, and provider key values go to the OS
//! credential vault rather than to a file.

pub mod apply;
pub mod plan;
pub mod profiles;
pub mod sources;
pub mod support;
pub mod yaml;

pub use apply::{MigrationEngine, MigrationReport};
pub use plan::{ItemKind, MigrationItem, MigrationPayload, MigrationPlan, ProviderKeyImport};
pub use profiles::{profile, ConfigFormat, ConfigSpec, SourceProfile};
pub use sources::{MigrationSource, SourceDetector};
pub use support::{support_for, support_matrix, SourceSupport, SupportLevel};

#[cfg(test)]
mod tests;

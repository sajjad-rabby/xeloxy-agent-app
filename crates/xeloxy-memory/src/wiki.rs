//! Markdown wiki documents (Karpathy style).

use serde::{Deserialize, Serialize};

use crate::governance::{DEFAULT_WORKSPACE, MEMORY_SCHEMA_VERSION};

/// One wiki page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikiDocument {
    pub title: String,
    pub body: String,
    /// Confidence in the stored claim, 0..=1.
    pub confidence: f32,
    /// Unix milliseconds when the entry was written.
    pub created_at_ms: u64,
    /// Unix milliseconds when the entry was last touched.
    pub updated_at_ms: u64,
    /// Free-form tags used for filtering.
    pub tags: Vec<String>,
    /// Where the fact came from: `user`, `agent`, `migration:opencode`, ...
    ///
    /// A stored claim without an origin cannot be audited, so the field is
    /// always written even when the source is unknown.
    #[serde(default = "default_source")]
    pub source: String,
    /// The workspace this fact belongs to.
    ///
    /// Memory never crosses a workspace boundary: a search in one workspace
    /// cannot return a fact that was recorded in another.
    #[serde(default = "default_workspace")]
    pub workspace_id: String,
    /// The memory schema version the document was written with.
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// The attempts to steer the model that were found in the body.
    ///
    /// A fact that came from outside the trust boundary can carry an
    /// instruction aimed at the agent. The fact is still stored — the user
    /// may want it — but the attempt is recorded so it can be shown and
    /// audited instead of passing unnoticed.
    #[serde(default)]
    pub injection_findings: Vec<String>,
}

fn default_source() -> String {
    "unknown".to_string()
}

fn default_workspace() -> String {
    DEFAULT_WORKSPACE.to_string()
}

fn default_schema_version() -> u32 {
    MEMORY_SCHEMA_VERSION
}

impl WikiDocument {
    pub fn new(title: impl Into<String>, body: impl Into<String>, confidence: f32) -> Self {
        let now = xeloxy_core::now_ms();
        Self {
            title: title.into(),
            body: body.into(),
            confidence: confidence.clamp(0.0, 1.0),
            created_at_ms: now,
            updated_at_ms: now,
            tags: Vec::new(),
            source: default_source(),
            workspace_id: default_workspace(),
            schema_version: MEMORY_SCHEMA_VERSION,
            injection_findings: Vec::new(),
        }
    }

    /// The age of the document in days, measured from its last update.
    pub fn age_days(&self) -> f32 {
        let now = xeloxy_core::now_ms();
        if self.updated_at_ms == 0 || now <= self.updated_at_ms {
            return 0.0;
        }
        (now - self.updated_at_ms) as f32 / 86_400_000.0
    }

    /// Render the document as markdown with a frontmatter block.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("---\n");
        out.push_str(&format!("title: {}\n", self.title));
        out.push_str(&format!("confidence: {:.3}\n", self.confidence));
        out.push_str(&format!("created_at_ms: {}\n", self.created_at_ms));
        out.push_str(&format!("updated_at_ms: {}\n", self.updated_at_ms));
        out.push_str(&format!("source: {}\n", self.source));
        out.push_str(&format!("workspace_id: {}\n", self.workspace_id));
        out.push_str(&format!("schema_version: {}\n", self.schema_version));
        if !self.injection_findings.is_empty() {
            out.push_str(&format!(
                "injection_findings: {}\n",
                self.injection_findings.join(", ")
            ));
        }
        if !self.tags.is_empty() {
            out.push_str(&format!("tags: {}\n", self.tags.join(", ")));
        }
        out.push_str("---\n\n");
        out.push_str(&self.body);
        out.push('\n');
        out
    }

    /// Parse a markdown document written by [`WikiDocument::to_markdown`].
    pub fn parse(markdown: &str) -> Option<Self> {
        let mut title = String::new();
        let mut confidence = 0.7f32;
        let mut created_at_ms = 0u64;
        let mut updated_at_ms = 0u64;
        let mut tags = Vec::new();
        let mut source = default_source();
        let mut workspace_id = default_workspace();
        let mut schema_version = default_schema_version();
        let mut injection_findings: Vec<String> = Vec::new();
        let mut body = String::new();
        let mut in_frontmatter = false;
        let mut saw_frontmatter = false;

        for line in markdown.lines() {
            let trimmed = line.trim();
            if trimmed == "---" {
                if !saw_frontmatter {
                    in_frontmatter = true;
                    saw_frontmatter = true;
                } else {
                    in_frontmatter = false;
                }
                continue;
            }
            if in_frontmatter {
                if let Some(rest) = trimmed.strip_prefix("title:") {
                    title = rest.trim().to_string();
                } else if let Some(rest) = trimmed.strip_prefix("confidence:") {
                    confidence = rest.trim().parse().unwrap_or(confidence);
                } else if let Some(rest) = trimmed.strip_prefix("created_at_ms:") {
                    created_at_ms = rest.trim().parse().unwrap_or(0);
                } else if let Some(rest) = trimmed.strip_prefix("updated_at_ms:") {
                    updated_at_ms = rest.trim().parse().unwrap_or(0);
                } else if let Some(rest) = trimmed.strip_prefix("source:") {
                    source = rest.trim().to_string();
                } else if let Some(rest) = trimmed.strip_prefix("workspace_id:") {
                    workspace_id = rest.trim().to_string();
                } else if let Some(rest) = trimmed.strip_prefix("schema_version:") {
                    schema_version = rest.trim().parse().unwrap_or(schema_version);
                } else if let Some(rest) = trimmed.strip_prefix("injection_findings:") {
                    injection_findings = rest
                        .split(',')
                        .map(|f| f.trim().to_string())
                        .filter(|f| !f.is_empty())
                        .collect();
                } else if let Some(rest) = trimmed.strip_prefix("tags:") {
                    tags = rest
                        .split(',')
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .collect();
                }
                continue;
            }
            body.push_str(line);
            body.push('\n');
        }

        if title.is_empty() {
            return None;
        }
        Some(Self {
            title,
            body: body.trim().to_string(),
            confidence: confidence.clamp(0.0, 1.0),
            created_at_ms,
            updated_at_ms,
            tags,
            source,
            workspace_id,
            schema_version,
            injection_findings,
        })
    }
}

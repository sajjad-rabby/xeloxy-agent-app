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
        // Every frontmatter value is forced onto one line: a value carrying
        // a newline must not be able to write extra frontmatter keys of its
        // own (for example a title ending in `\nworkspace_id: evil`).
        out.push_str(&format!("title: {}\n", single_line(&self.title)));
        out.push_str(&format!("confidence: {:.3}\n", self.confidence));
        out.push_str(&format!("created_at_ms: {}\n", self.created_at_ms));
        out.push_str(&format!("updated_at_ms: {}\n", self.updated_at_ms));
        out.push_str(&format!("source: {}\n", single_line(&self.source)));
        out.push_str(&format!(
            "workspace_id: {}\n",
            single_line(&self.workspace_id)
        ));
        out.push_str(&format!("schema_version: {}\n", self.schema_version));
        if !self.injection_findings.is_empty() {
            let findings: Vec<String> = self
                .injection_findings
                .iter()
                .map(|f| single_line(f))
                .collect();
            out.push_str(&format!("injection_findings: {}\n", findings.join(", ")));
        }
        if !self.tags.is_empty() {
            let tags: Vec<String> = self.tags.iter().map(|t| single_line(t)).collect();
            out.push_str(&format!("tags: {}\n", tags.join(", ")));
        }
        out.push_str("---\n\n");
        out.push_str(&self.body);
        out.push('\n');
        out
    }

    /// Parse a markdown document written by [`WikiDocument::to_markdown`].
    ///
    /// Frontmatter is only the first block: an opening `---` as the first
    /// non-blank line, closed by the next `---`. Everything after that is
    /// body verbatim, so a horizontal rule (or a forged frontmatter block)
    /// in the body can neither consume body text nor set metadata such as
    /// `workspace_id`.
    pub fn parse(markdown: &str) -> Option<Self> {
        let markdown = markdown.strip_prefix('\u{feff}').unwrap_or(markdown);
        let lines: Vec<&str> = markdown.lines().collect();

        // Allow leading blank lines before the opening fence.
        let first = lines.iter().position(|line| !line.trim().is_empty());
        let (frontmatter, body_lines): (&[&str], &[&str]) = match first {
            Some(open) if lines[open].trim() == "---" => {
                match lines[open + 1..]
                    .iter()
                    .position(|line| line.trim() == "---")
                {
                    Some(close) => (
                        &lines[open + 1..open + 1 + close],
                        &lines[open + 1 + close + 1..],
                    ),
                    // An unclosed fence: the rest is frontmatter, no body.
                    None => (&lines[open + 1..], &[]),
                }
            }
            // No frontmatter block: the whole document is body.
            _ => (&[], &lines[..]),
        };

        let mut title = String::new();
        let mut confidence = 0.7f32;
        let mut created_at_ms = 0u64;
        let mut updated_at_ms = 0u64;
        let mut tags = Vec::new();
        let mut source = default_source();
        let mut workspace_id = default_workspace();
        let mut schema_version = default_schema_version();
        let mut injection_findings: Vec<String> = Vec::new();

        for line in frontmatter {
            let trimmed = line.trim();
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
        }

        if title.is_empty() {
            return None;
        }
        Some(Self {
            title,
            body: body_lines.join("\n").trim().to_string(),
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

/// Force a frontmatter value onto a single line.
fn single_line(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

//! Markdown wiki documents (Karpathy style).

use serde::{Deserialize, Serialize};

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
        }
    }

    /// Render the document as markdown with a frontmatter block.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("---\n");
        out.push_str(&format!("title: {}\n", self.title));
        out.push_str(&format!("confidence: {:.3}\n", self.confidence));
        out.push_str(&format!("created_at_ms: {}\n", self.created_at_ms));
        out.push_str(&format!("updated_at_ms: {}\n", self.updated_at_ms));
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
        })
    }
}

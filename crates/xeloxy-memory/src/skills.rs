//! Self-learning skill synthesis from completed workflows.

use serde::{Deserialize, Serialize};

/// A summary of a completed workflow, used to synthesise a skill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowSummary {
    /// What the workflow accomplished.
    pub title: String,
    /// The steps that were executed, in order.
    pub steps: Vec<String>,
    /// Tools or providers that were used.
    pub tools: Vec<String>,
    /// Free-form notes worth remembering.
    pub notes: Vec<String>,
}

impl WorkflowSummary {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            steps: Vec::new(),
            tools: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn with_step(mut self, step: impl Into<String>) -> Self {
        self.steps.push(step.into());
        self
    }

    pub fn with_tool(mut self, tool: impl Into<String>) -> Self {
        self.tools.push(tool.into());
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }
}

/// Collapse free text into a single safe line.
///
/// A generated skill must never be able to write a frontmatter key of its
/// own. A note containing a newline could otherwise add a `permissions:`
/// block, and a note containing `---` could reopen the frontmatter parser
/// from the body. Every piece of free text therefore passes through here
/// before it reaches the document.
fn sanitize_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        if ch.is_control() {
            pending_space = true;
            continue;
        }
        if pending_space {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            pending_space = false;
        }
        out.push(ch);
    }
    let trimmed = out.trim();
    // A bare `---` would still read as a frontmatter delimiter.
    if trimmed == "---" {
        return "- - -".to_string();
    }
    trimmed.to_string()
}

/// Turns workflow summaries into `SKILL.md` documents.
pub struct SkillSynthesizer;

impl SkillSynthesizer {
    /// Build the markdown body of a `SKILL.md`.
    ///
    /// The generated skill declares no permissions and is marked
    /// `review: pending`. It holds nothing until a human reviews it, so a
    /// synthesised skill can never silently gain shell, filesystem, network
    /// or connector access.
    pub fn synthesize(workflow: &WorkflowSummary) -> String {
        let name = xeloxy_core::slugify(&workflow.title);
        let description = if workflow.notes.is_empty() {
            format!("Reusable workflow: {}", sanitize_inline(&workflow.title))
        } else {
            sanitize_inline(&workflow.notes.join(" "))
        };
        let title = sanitize_inline(&workflow.title);

        let mut out = String::new();
        out.push_str("---\n");
        out.push_str(&format!("name: {name}\n"));
        out.push_str(&format!("description: {description}\n"));
        out.push_str("version: 1\n");
        out.push_str("review: pending\n");
        out.push_str("---\n\n");
        out.push_str(&format!("# {title}\n\n"));
        out.push_str("## When to use\n\n");
        out.push_str(&format!(
            "Use this skill when the task matches: {title}.\n\n"
        ));

        out.push_str("## Steps\n\n");
        if workflow.steps.is_empty() {
            out.push_str("1. Review the request and confirm the goal.\n");
        } else {
            for (index, step) in workflow.steps.iter().enumerate() {
                out.push_str(&format!("{}. {}\n", index + 1, sanitize_inline(step)));
            }
        }

        if !workflow.tools.is_empty() {
            out.push_str("\n## Tools\n\n");
            for tool in &workflow.tools {
                out.push_str(&format!("- {}\n", sanitize_inline(tool)));
            }
        }

        if !workflow.notes.is_empty() {
            out.push_str("\n## Notes\n\n");
            for note in &workflow.notes {
                out.push_str(&format!("- {}\n", sanitize_inline(note)));
            }
        }

        out
    }

    /// The skill slug for a workflow.
    pub fn skill_name(workflow: &WorkflowSummary) -> String {
        xeloxy_core::slugify(&workflow.title)
    }
}

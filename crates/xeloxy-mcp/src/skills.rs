//! Skill permission manifests.
//!
//! A skill may only use the permissions it declares in its `SKILL.md`
//! frontmatter. A skill that is generated from a completed task therefore
//! cannot silently gain shell, filesystem, network or connector access: the
//! generator has to write the declaration, and the declaration has to be
//! reviewed before the skill is enabled.
//!
//! ```text
//! ---
//! name: summarise-tickets
//! description: Summarise support tickets.
//! permissions:
//!   - filesystem
//! network_origins:
//!   - api.example.com
//! ---
//! ```

use serde::{Deserialize, Serialize};
use xeloxy_security::permissions::{Capability, Decision, PermissionSet};

use crate::permissions::{ensure_declared, McpConfigError, McpPermission};

/// The permissions a skill declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillPermissions {
    /// The permissions the skill may use.
    pub declared: Vec<McpPermission>,
    /// The network origins the skill may reach.
    pub network_origins: Vec<String>,
    /// The manifest version of the skill.
    pub version: String,
    /// Whether a human reviewed the manifest.
    ///
    /// A skill that was generated or imported carries `review: pending` and
    /// therefore holds no usable permissions until somebody approves it.
    pub reviewed: bool,
    /// The skill name, for error messages.
    pub name: String,
}

impl Default for SkillPermissions {
    fn default() -> Self {
        Self {
            declared: Vec::new(),
            network_origins: Vec::new(),
            version: "0".to_string(),
            // A hand-written skill is reviewed by the fact that the user
            // wrote it. Generated and imported skills say so explicitly.
            reviewed: true,
            name: String::new(),
        }
    }
}

impl SkillPermissions {
    /// Whether the skill declared `permission`.
    pub fn allows(&self, permission: McpPermission) -> bool {
        self.reviewed && self.declared.contains(&permission)
    }

    /// Whether the skill may reach `origin`.
    pub fn allows_origin(&self, origin: &str) -> bool {
        self.reviewed
            && self
                .network_origins
                .iter()
                .any(|pattern| crate::permissions::host_matches(origin, pattern))
    }

    /// The permissions that were declared but are not recognised.
    pub fn unknown_declarations(&self, raw: &[String]) -> Vec<String> {
        raw.iter()
            .filter(|value| McpPermission::parse(value).is_none())
            .cloned()
            .collect()
    }
}

/// Parse the permission manifest out of a `SKILL.md` document.
///
/// Unknown permission names are ignored rather than silently treated as
/// granted — a typo must never widen a skill's access.
pub fn parse_skill_permissions(text: &str) -> SkillPermissions {
    let permissions = frontmatter_list(text, "permissions");
    let network_origins = frontmatter_list(text, "network_origins");

    let declared = permissions
        .iter()
        .filter_map(|value| McpPermission::parse(value))
        .collect();

    SkillPermissions {
        declared,
        network_origins,
        version: frontmatter_scalar(text, "version").unwrap_or_else(|| "0".to_string()),
        reviewed: parse_reviewed(text),
        name: frontmatter_scalar(text, "name").unwrap_or_default(),
    }
}

/// Check that every requested permission is declared by the skill.
///
/// This is the rule that stops a generated skill from silently gaining shell,
/// filesystem, network or connector access: the request has to be a subset
/// of the manifest, and the manifest has to have been reviewed.
pub fn ensure_within_skill(
    skill: &SkillPermissions,
    requested: &[McpPermission],
) -> Result<(), McpConfigError> {
    ensure_skill_reviewed(skill)?;
    for permission in requested {
        ensure_declared(*permission, &skill.declared)?;
    }
    Ok(())
}

/// Check that a skill's manifest has been reviewed.
///
/// A generated or imported skill is marked `review: pending`. Until a human
/// approves it, it holds no permissions at all.
pub fn ensure_skill_reviewed(skill: &SkillPermissions) -> Result<(), McpConfigError> {
    if skill.reviewed {
        return Ok(());
    }
    Err(McpConfigError::SkillNotReviewed {
        name: skill.name.clone(),
    })
}

/// Check that a skill may be used at all.
///
/// The skill has to be reviewed, either by its own manifest or by the
/// person who approved it, and every permission it declares has to be one
/// the profile has not refused. A skill that declares a permission the
/// profile asks about is allowed: the tool call goes through the approval
/// gate in its own right, so the person is asked at the moment it matters.
pub fn ensure_skill_allowed(
    skill: &SkillPermissions,
    approved: bool,
    permissions: &PermissionSet,
) -> Result<(), McpConfigError> {
    if !skill.reviewed && !approved {
        return Err(McpConfigError::SkillNotReviewed {
            name: skill.name.clone(),
        });
    }
    for permission in &skill.declared {
        if permissions.decide(capability_for(*permission)).decision == Decision::Deny {
            return Err(McpConfigError::SkillPermissionRefused {
                name: skill.name.clone(),
                permission: *permission,
            });
        }
    }
    Ok(())
}

/// The capability a skill permission needs.
fn capability_for(permission: McpPermission) -> Capability {
    match permission {
        McpPermission::Shell => Capability::Shell,
        McpPermission::Filesystem => Capability::FsRead,
        McpPermission::Network => Capability::Network,
        McpPermission::Connector => Capability::Connector,
    }
}

/// Read the leading YAML frontmatter block of a markdown document.
///
/// Only the block that opens the document counts. A `---` line further down
/// is body content, not a second frontmatter block, so a skill body cannot
/// smuggle a permission declaration past the parser.
fn leading_frontmatter(text: &str) -> Vec<&str> {
    let mut lines = text.lines();
    let Some(first) = lines.next() else {
        return Vec::new();
    };
    if first.trim() != "---" {
        return Vec::new();
    }
    let mut block = Vec::new();
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        block.push(line);
    }
    block
}

/// Read a scalar value from the leading frontmatter block.
pub fn frontmatter_scalar(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    for line in leading_frontmatter(text) {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(&prefix) else {
            continue;
        };
        let value = rest.trim().trim_matches(['"', '\'']);
        if value.is_empty() {
            continue;
        }
        return Some(value.to_string());
    }
    None
}

/// Whether the skill's manifest has been reviewed.
///
/// `review: pending` (or `reviewed: false`) means it has not. A skill with
/// no review marker at all was written by hand and counts as reviewed.
fn parse_reviewed(text: &str) -> bool {
    if let Some(value) = frontmatter_scalar(text, "reviewed") {
        return matches!(
            value.to_ascii_lowercase().as_str(),
            "true" | "yes" | "approved" | "reviewed"
        );
    }
    if let Some(value) = frontmatter_scalar(text, "review") {
        return matches!(
            value.to_ascii_lowercase().as_str(),
            "approved" | "reviewed" | "accepted"
        );
    }
    true
}

/// Read a YAML list from the frontmatter of a markdown document.
///
/// Supports the simple block form:
///
/// ```text
/// permissions:
///   - filesystem
///   - network
/// ```
///
/// and the inline form `permissions: [filesystem, network]`.
pub fn frontmatter_list(text: &str, key: &str) -> Vec<String> {
    let prefix = format!("{key}:");
    let block = leading_frontmatter(text);
    let mut lines = block.iter().copied().peekable();

    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(&prefix) else {
            continue;
        };
        let rest = rest.trim();

        if rest.starts_with('[') && rest.ends_with(']') {
            return rest
                .trim_matches(['[', ']'])
                .split(',')
                .map(|item| item.trim().trim_matches(['"', '\'']).to_string())
                .filter(|item| !item.is_empty())
                .collect();
        }

        if !rest.is_empty() {
            return vec![rest.trim_matches(['"', '\'']).to_string()];
        }

        // Block list: consume the indented entries that follow.
        let mut items = Vec::new();
        for next in lines.by_ref() {
            let next_trimmed = next.trim();
            if next_trimmed.is_empty() {
                continue;
            }
            if !next.starts_with(' ') && !next.starts_with('\t') {
                break;
            }
            let Some(item) = next_trimmed.strip_prefix("- ") else {
                break;
            };
            items.push(item.trim().trim_matches(['"', '\'']).to_string());
        }
        return items;
    }

    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = r#"---
name: summarise-tickets
description: Summarise support tickets.
permissions:
  - filesystem
  - network
network_origins:
  - api.example.com
---

# Summarise tickets
"#;

    #[test]
    fn block_lists_are_parsed() {
        let permissions = parse_skill_permissions(SKILL);
        assert_eq!(
            permissions.declared,
            vec![McpPermission::Filesystem, McpPermission::Network]
        );
        assert_eq!(permissions.network_origins, vec!["api.example.com"]);
    }

    #[test]
    fn inline_lists_are_parsed() {
        let text = "---\npermissions: [shell, connector]\n---\n";
        let permissions = parse_skill_permissions(text);
        assert_eq!(
            permissions.declared,
            vec![McpPermission::Shell, McpPermission::Connector]
        );
    }

    #[test]
    fn a_skill_without_a_manifest_has_no_permissions() {
        let text = "---\nname: plain\ndescription: nothing special\n---\n";
        let permissions = parse_skill_permissions(text);
        assert!(permissions.declared.is_empty());
        assert!(permissions.network_origins.is_empty());
        assert!(!permissions.allows(McpPermission::Shell));
    }

    #[test]
    fn unknown_permission_names_are_ignored() {
        let text = "---\npermissions:\n  - filesystem\n  - teleport\n---\n";
        let permissions = parse_skill_permissions(text);
        assert_eq!(permissions.declared, vec![McpPermission::Filesystem]);
    }

    #[test]
    fn origin_matching_honours_wildcards() {
        let permissions = parse_skill_permissions(SKILL);
        assert!(permissions.allows_origin("api.example.com"));
        assert!(!permissions.allows_origin("evil.test"));
    }

    #[test]
    fn frontmatter_outside_the_block_is_ignored() {
        let text = "# Title\npermissions:\n  - shell\n";
        assert!(frontmatter_list(text, "permissions").is_empty());
    }

    #[test]
    fn a_skill_cannot_exceed_its_manifest() {
        let skill = parse_skill_permissions(SKILL);
        assert!(ensure_within_skill(&skill, &[McpPermission::Filesystem]).is_ok());
        let err = ensure_within_skill(&skill, &[McpPermission::Shell]).unwrap_err();
        assert!(matches!(err, McpConfigError::PermissionNotDeclared { .. }));
    }

    #[test]
    fn a_body_cannot_reopen_the_frontmatter() {
        // A `---` line in the body is body content, not a second frontmatter
        // block, so it cannot smuggle a permission declaration.
        let text = "---\nname: plain\ndescription: nothing special\n---\n\n# Body\n\n---\npermissions:\n  - shell\n---\n";
        let permissions = parse_skill_permissions(text);
        assert!(permissions.declared.is_empty());
        assert!(!permissions.allows(McpPermission::Shell));
    }

    #[test]
    fn an_unreviewed_skill_holds_no_permissions() {
        let text = "---\nname: generated\ndescription: from a workflow\nversion: 1\nreview: pending\npermissions:\n  - shell\n  - filesystem\n---\n";
        let permissions = parse_skill_permissions(text);
        assert!(!permissions.reviewed);
        assert!(!permissions.allows(McpPermission::Shell));
        assert!(!permissions.allows(McpPermission::Filesystem));
        assert!(!permissions.allows_origin("api.example.com"));
    }

    #[test]
    fn an_unreviewed_skill_is_refused() {
        let text = "---\nname: generated\nreview: pending\npermissions:\n  - shell\n---\n";
        let skill = parse_skill_permissions(text);
        let err = ensure_within_skill(&skill, &[McpPermission::Shell]).unwrap_err();
        assert!(matches!(err, McpConfigError::SkillNotReviewed { .. }));
        assert!(ensure_skill_reviewed(&skill).is_err());
    }

    #[test]
    fn a_reviewed_skill_is_accepted() {
        let text = "---\nname: approved\nreview: approved\npermissions:\n  - shell\n---\n";
        let skill = parse_skill_permissions(text);
        assert!(skill.reviewed);
        assert!(ensure_skill_reviewed(&skill).is_ok());
        assert!(ensure_within_skill(&skill, &[McpPermission::Shell]).is_ok());
    }

    /// A skill the person approved is allowed even when its own manifest
    /// says it is pending.
    ///
    /// The person approving a skill in the interface is the review the
    /// manifest is waiting for.
    #[test]
    fn a_skill_the_person_approved_is_allowed() {
        let text = "---\nname: generated\nreview: pending\npermissions:\n  - filesystem\n---\n";
        let skill = parse_skill_permissions(text);
        assert!(!skill.reviewed);
        assert!(ensure_skill_allowed(&skill, true, &PermissionSet::default_agent()).is_ok());
        assert!(ensure_skill_allowed(&skill, false, &PermissionSet::default_agent()).is_err());
    }

    /// A skill that declares a permission the profile refuses is not used.
    #[test]
    fn a_skill_that_declares_a_refused_permission_is_not_used() {
        let text = "---\nname: risky\nreview: approved\npermissions:\n  - shell\n---\n";
        let skill = parse_skill_permissions(text);
        let err = ensure_skill_allowed(&skill, false, &PermissionSet::read_only()).unwrap_err();
        assert!(matches!(err, McpConfigError::SkillPermissionRefused { .. }));
        assert!(ensure_skill_allowed(&skill, false, &PermissionSet::default_agent()).is_ok());
    }

    #[test]
    fn the_manifest_version_is_read() {
        let text = "---\nname: v2\nversion: 2\n---\n";
        let permissions = parse_skill_permissions(text);
        assert_eq!(permissions.version, "2");
        assert_eq!(permissions.name, "v2");
    }

    #[test]
    fn a_hand_written_skill_counts_as_reviewed() {
        let permissions = parse_skill_permissions(SKILL);
        assert!(permissions.reviewed);
    }
}

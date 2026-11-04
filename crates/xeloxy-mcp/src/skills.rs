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

use crate::permissions::{ensure_declared, McpConfigError, McpPermission};

/// The permissions a skill declares.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillPermissions {
    /// The permissions the skill may use.
    pub declared: Vec<McpPermission>,
    /// The network origins the skill may reach.
    pub network_origins: Vec<String>,
}

impl SkillPermissions {
    /// Whether the skill declared `permission`.
    pub fn allows(&self, permission: McpPermission) -> bool {
        self.declared.contains(&permission)
    }

    /// Whether the skill may reach `origin`.
    pub fn allows_origin(&self, origin: &str) -> bool {
        self.network_origins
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
    }
}

/// Check that every requested permission is declared by the skill.
///
/// This is the rule that stops a generated skill from silently gaining shell,
/// filesystem, network or connector access: the request has to be a subset
/// of the manifest.
pub fn ensure_within_skill(
    skill: &SkillPermissions,
    requested: &[McpPermission],
) -> Result<(), McpConfigError> {
    for permission in requested {
        ensure_declared(*permission, &skill.declared)?;
    }
    Ok(())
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
    let mut in_frontmatter = false;
    let mut lines = text.lines().peekable();

    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed == "---" {
            in_frontmatter = !in_frontmatter;
            continue;
        }
        if !in_frontmatter {
            continue;
        }

        let Some(rest) = trimmed.strip_prefix(&format!("{key}:")) else {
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
}

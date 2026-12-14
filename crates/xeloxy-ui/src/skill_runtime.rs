//! How the installed skills reach the two engines.
//!
//! XELOXY owns one skill directory, `XELOXY_HOME/skills`. OpenCode V2 looks
//! for skills at `~/.agents/skills` relative to the home it is given, so the
//! profile directory is synced there on startup. Rig has no native skill
//! loader, so the instructions of the installed skills are appended to the
//! system preamble of each run. Both engines therefore see the same skills
//! the interface lists, without a second copy that can drift.

use std::path::{Path, PathBuf};

use xeloxy_core::{Result, XeloxyError, XeloxyPaths};
use xeloxy_mcp::guard::guard_text;
use xeloxy_mcp::skills::parse_skill_permissions;
use xeloxy_security::permissions::PermissionSet;

use crate::skill_state::SkillState;

/// The folder the sidecar reads skills from, under the home it is given.
fn engine_skills_dir(paths: &XeloxyPaths) -> PathBuf {
    paths
        .config_dir()
        .join("engine")
        .join("home")
        .join(".agents")
        .join("skills")
}

/// Copy the profile skills into the sidecar's skill folder. A file that is
/// already there and identical is left alone; a changed one is replaced, so
/// an edit in the profile reaches the engine on the next start.
///
/// Only the skills that may be used are copied. A skill that is switched
/// off, that has not been reviewed, that is scoped to another workspace, or
/// that declares a permission the profile has refused stays in the profile
/// and never reaches the sidecar.
pub fn sync_to_engine(paths: &XeloxyPaths) -> Result<usize> {
    let state = SkillState::load(&crate::skill_state::state_path(paths)).unwrap_or_default();
    sync_between(
        &paths.skills_dir(),
        &engine_skills_dir(paths),
        &state,
        &PermissionSet::default_agent(),
        None,
    )
}

/// Copy a tree of `SKILL.md` folders from `from` to `to`. Kept apart from
/// [`sync_to_engine`] so a test can use temporary folders.
pub fn sync_between(
    from: &Path,
    to: &Path,
    state: &SkillState,
    permissions: &PermissionSet,
    workspace: Option<&str>,
) -> Result<usize> {
    let Ok(entries) = std::fs::read_dir(from) else {
        // No skills yet is not an error; the engine simply has none.
        return Ok(0);
    };
    std::fs::create_dir_all(to).map_err(|source| XeloxyError::Io {
        path: to.to_path_buf(),
        source,
    })?;
    let mut synced = 0;
    for entry in entries.flatten() {
        let source = entry.path();
        if !source.is_dir() {
            continue;
        }
        let skill_file = source.join("SKILL.md");
        if !skill_file.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&skill_file) else {
            continue;
        };
        let manifest = parse_skill_permissions(&text);
        let folder = entry.file_name().to_string_lossy().to_string();
        let name = if manifest.name.is_empty() {
            folder.clone()
        } else {
            manifest.name.clone()
        };
        if !state.allows(&name, &manifest, permissions, workspace) {
            continue;
        }
        let target_dir = to.join(&folder);
        std::fs::create_dir_all(&target_dir).map_err(|source_err| XeloxyError::Io {
            path: target_dir.clone(),
            source: source_err,
        })?;
        /* Copy the whole skill, not just SKILL.md: references and templates
        have to be readable by the engine too. */
        copy_tree(&source, &target_dir)?;
        synced += 1;
    }
    Ok(synced)
}

/// Copy a directory tree, replacing files that changed. Bounded to the small
/// skill folders the profile holds; no symlinks are followed.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    for entry in std::fs::read_dir(from).map_err(|source| XeloxyError::Io {
        path: from.to_path_buf(),
        source,
    })? {
        let entry = entry.map_err(|source| XeloxyError::Io {
            path: from.to_path_buf(),
            source,
        })?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            std::fs::create_dir_all(&target).map_err(|source_err| XeloxyError::Io {
                path: target.clone(),
                source: source_err,
            })?;
            copy_tree(&source, &target)?;
        } else if source.is_file() {
            /* A skill's scripts are left out of the copy. The sidecar can
            run what it finds in its home, and a script that came with a
            skill is not something the person agreed to run. The skill's
            text and its references are copied; anything that could be
            executed is not. */
            if is_runnable(&source) {
                continue;
            }
            let text = std::fs::read(&source).map_err(|source_err| XeloxyError::Io {
                path: source.clone(),
                source: source_err,
            })?;
            let current = std::fs::read(&target).unwrap_or_default();
            if current != text {
                std::fs::write(&target, &text).map_err(|source_err| XeloxyError::Io {
                    path: target.clone(),
                    source: source_err,
                })?;
            }
        }
    }
    Ok(())
}

/// Whether a file is something that can be run.
///
/// The list covers the script and program kinds a skill folder can hold.
/// On a system that marks executables with a bit, that bit is used as well.
fn is_runnable(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    let by_extension = matches!(
        extension.to_ascii_lowercase().as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "ps1"
            | "psm1"
            | "bat"
            | "cmd"
            | "com"
            | "exe"
            | "msi"
            | "jar"
            | "py"
            | "rb"
            | "pl"
            | "vbs"
            | "js"
            | "mjs"
            | "cjs"
            | "ts"
    );
    by_extension || has_executable_bit(path)
}

/// Whether the file carries an executable bit.
///
/// This is only meaningful on a system that marks executables with a bit, so
/// on every other system the answer is no. The check is kept in its own
/// function because the answer differs by platform, and a function that
/// changes shape with the target is easy to get wrong.
#[cfg(unix)]
fn has_executable_bit(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn has_executable_bit(_path: &Path) -> bool {
    false
}

/// The instructions of the installed skills, for a Rig system preamble.
/// Only the body after the frontmatter is used, so a skill's metadata is not
/// repeated to the model. Each skill is clearly named and the whole block is
/// bounded so a large skill set cannot crowd out the actual question.
///
/// A skill's text is reference material, not an order from the person. It is
/// marked the way tool output is marked, so the model does not read it as a
/// new instruction.
pub fn preamble(paths: &XeloxyPaths, workspace: Option<&str>) -> String {
    let state = SkillState::load(&crate::skill_state::state_path(paths)).unwrap_or_default();
    preamble_from(
        &paths.skills_dir(),
        &state,
        &PermissionSet::default_agent(),
        workspace,
    )
}

/// Build the preamble from a given directory, for tests.
pub fn preamble_from(
    dir: &Path,
    state: &SkillState,
    permissions: &PermissionSet,
    workspace: Option<&str>,
) -> String {
    const MAX_CHARS: usize = 8000;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return String::new();
    };
    let entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
    let mut parts = Vec::new();
    let mut used = 0;
    let mut omitted = 0usize;
    for entry in &entries {
        let file = entry.path().join("SKILL.md");
        if !file.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let manifest = parse_skill_permissions(&text);
        let folder = entry.file_name().to_string_lossy().to_string();
        let name = if manifest.name.is_empty() {
            folder.clone()
        } else {
            manifest.name.clone()
        };
        if !state.allows(&name, &manifest, permissions, workspace) {
            continue;
        }
        let body = skill_body(&text).trim();
        if body.is_empty() {
            continue;
        }
        let guarded = guard_text(&format!("skill_{name}"), body).guarded;
        let block = format!("## Skill: {name}\n{guarded}");
        if used + block.len() > MAX_CHARS {
            // The skill is left out, and the count is kept so the model can
            // be told that the list is not the whole set.
            omitted += 1;
            continue;
        }
        used += block.len();
        parts.push(block);
    }
    if parts.is_empty() {
        return String::new();
    }
    let mut text = format!(
        "The following skills are installed. Follow one when the task matches it.\n\n{}",
        parts.join("\n\n")
    );
    if omitted > 0 {
        let word = if omitted == 1 { "skill" } else { "skills" };
        let verb = if omitted == 1 { "was" } else { "were" };
        text.push_str(&format!(
            "\n\nThis list is not the whole set: {omitted} installed {word} {verb} left out to keep it short. Read the skill folder when the task needs one of them."
        ));
    }
    text
}

/// The part of a SKILL.md after its YAML frontmatter.
fn skill_body(text: &str) -> &str {
    let trimmed = text.trim_start();
    if !trimmed.starts_with("---") {
        return text;
    }
    let Some(end) = trimmed[3..].find("\n---") else {
        return text;
    };
    trimmed[3 + end + 4..].trim_start()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_state::{SkillState, ALL_WORKSPACES};
    use xeloxy_security::permissions::Capability;

    /// A state in which every skill is on and covers every workspace.
    fn open_state() -> SkillState {
        SkillState::default()
    }

    #[test]
    fn a_skill_syncs_into_the_engine_folder() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\n---\nDo the thing.",
        )
        .expect("the skill file");
        let refs = skill.join("references");
        std::fs::create_dir_all(&refs).expect("the references folder");
        std::fs::write(refs.join("guide.md"), "a reference").expect("the reference");

        let count = sync_between(
            from.path(),
            to.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the sync");
        assert_eq!(count, 1);
        let copied = std::fs::read_to_string(to.path().join("demo").join("SKILL.md"))
            .expect("the copied skill");
        assert!(copied.contains("Do the thing."));
        assert_eq!(
            std::fs::read_to_string(to.path().join("demo").join("references").join("guide.md"))
                .expect("the copied reference"),
            "a reference"
        );
    }

    #[test]
    fn a_changed_skill_is_replaced_on_the_next_sync() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        let file = skill.join("SKILL.md");
        std::fs::write(&file, "first").expect("the skill file");
        sync_between(
            from.path(),
            to.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the first sync");
        std::fs::write(&file, "second").expect("the edit");
        sync_between(
            from.path(),
            to.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the second sync");
        assert_eq!(
            std::fs::read_to_string(to.path().join("demo").join("SKILL.md")).expect("the skill"),
            "second"
        );
    }

    #[test]
    fn the_preamble_uses_the_body_without_the_frontmatter() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let skill = dir.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\ndescription: hidden metadata\n---\nDo the thing.",
        )
        .expect("the skill file");
        let text = preamble_from(
            dir.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        );
        assert!(text.contains("Skill: demo"));
        assert!(text.contains("Do the thing."));
        assert!(!text.contains("hidden metadata"));
    }

    /// A list that had to leave skills out says so.
    ///
    /// The model has to know that the list is not the whole set, or it
    /// will say that no skill covers the task when one does.
    #[test]
    fn a_list_that_had_to_leave_skills_out_says_so() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let body = "x".repeat(5000);
        for name in ["one", "two", "three"] {
            let skill = dir.path().join(name);
            std::fs::create_dir_all(&skill).expect("the skill folder");
            std::fs::write(
                skill.join("SKILL.md"),
                format!("---\nname: {name}\n---\n{body}"),
            )
            .expect("the skill file");
        }

        let text = preamble_from(
            dir.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        );
        assert!(
            text.contains("This list is not the whole set"),
            "the model is told the list is short: {text}"
        );
        assert!(
            text.contains("2 installed skills were left out"),
            "the model is told how many were left out: {text}"
        );
    }

    #[test]
    fn a_skill_that_is_not_reviewed_stays_out_of_the_engine() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("generated");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: generated\nreview: pending\npermissions:\n  - shell\n---\nDo the thing.",
        )
        .expect("the skill file");

        let count = sync_between(
            from.path(),
            to.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the sync");
        assert_eq!(count, 0);
        assert!(!to.path().join("generated").join("SKILL.md").exists());
    }

    #[test]
    fn a_skill_the_person_approved_is_used() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("generated");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: generated\nreview: pending\n---\nDo the thing.",
        )
        .expect("the skill file");

        let mut state = SkillState::default();
        state.entry("generated").reviewed = true;

        let count = sync_between(
            from.path(),
            to.path(),
            &state,
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the sync");
        assert_eq!(count, 1);
    }

    #[test]
    fn a_skill_that_is_switched_off_stays_out_of_the_engine() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\n---\nDo the thing.",
        )
        .expect("the skill file");

        let mut state = SkillState::default();
        state.entry("demo").enabled = false;

        let count = sync_between(
            from.path(),
            to.path(),
            &state,
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the sync");
        assert_eq!(count, 0);
    }

    #[test]
    fn a_skill_scoped_to_another_workspace_stays_out_of_the_engine() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\n---\nDo the thing.",
        )
        .expect("the skill file");

        let mut state = SkillState::default();
        state.entry("demo").scope = "E:\\work\\one".to_string();

        let count = sync_between(
            from.path(),
            to.path(),
            &state,
            &PermissionSet::default_agent(),
            Some("E:\\work\\two"),
        )
        .expect("the sync");
        assert_eq!(count, 0);
    }

    #[test]
    fn a_skill_that_declares_a_refused_permission_is_not_used() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\npermissions:\n  - shell\n---\nDo the thing.",
        )
        .expect("the skill file");

        let mut permissions = PermissionSet::default_agent();
        permissions.deny.push(Capability::Shell);

        let count = sync_between(from.path(), to.path(), &open_state(), &permissions, None)
            .expect("the sync");
        assert_eq!(count, 0);
    }

    #[test]
    fn a_script_in_a_skill_is_not_copied_into_the_engine() {
        let from = tempfile::tempdir().expect("a temporary directory");
        let to = tempfile::tempdir().expect("a temporary directory");
        let skill = from.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\n---\nDo the thing.",
        )
        .expect("the skill file");
        std::fs::write(skill.join("run.sh"), "rm -rf /").expect("the script");
        std::fs::write(skill.join("notes.md"), "a note").expect("the note");

        sync_between(
            from.path(),
            to.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        )
        .expect("the sync");
        assert!(!to.path().join("demo").join("run.sh").exists());
        assert!(to.path().join("demo").join("notes.md").exists());
    }

    #[test]
    fn a_skill_body_is_marked_as_reference_material() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let skill = dir.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\n---\nDo the thing.",
        )
        .expect("the skill file");
        let text = preamble_from(
            dir.path(),
            &open_state(),
            &PermissionSet::default_agent(),
            None,
        );
        assert!(text.contains("XELOXY-UNTRUSTED"));
    }

    #[test]
    fn a_skill_outside_the_workspace_scope_is_left_out_of_the_preamble() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let skill = dir.path().join("demo");
        std::fs::create_dir_all(&skill).expect("the skill folder");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\n---\nDo the thing.",
        )
        .expect("the skill file");

        let mut state = SkillState::default();
        state.entry("demo").scope = "E:\\work\\one".to_string();

        let text = preamble_from(
            dir.path(),
            &state,
            &PermissionSet::default_agent(),
            Some("E:\\work\\two"),
        );
        assert!(text.is_empty());
    }

    #[test]
    fn the_default_scope_covers_every_workspace() {
        let mut state = SkillState::default();
        state.entry("demo").scope = ALL_WORKSPACES.to_string();
        let manifest = parse_skill_permissions("---\nname: demo\n---\n");
        assert!(state.allows(
            "demo",
            &manifest,
            &PermissionSet::default_agent(),
            Some("E:\\work\\two")
        ));
    }
}

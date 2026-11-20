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
pub fn sync_to_engine(paths: &XeloxyPaths) -> Result<usize> {
    sync_between(&paths.skills_dir(), &engine_skills_dir(paths))
}

/// Copy a tree of `SKILL.md` folders from `from` to `to`. Kept apart from
/// [`sync_to_engine`] so a test can use temporary folders.
pub fn sync_between(from: &Path, to: &Path) -> Result<usize> {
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
        let target_dir = to.join(entry.file_name());
        std::fs::create_dir_all(&target_dir).map_err(|source_err| XeloxyError::Io {
            path: target_dir.clone(),
            source: source_err,
        })?;
        /* Copy the whole skill, not just SKILL.md: references, templates and
        scripts have to be readable by the engine too. */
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

/// The instructions of the installed skills, for a Rig system preamble.
/// Only the body after the frontmatter is used, so a skill's metadata is not
/// repeated to the model. Each skill is clearly named and the whole block is
/// bounded so a large skill set cannot crowd out the actual question.
pub fn preamble(paths: &XeloxyPaths) -> String {
    preamble_from(&paths.skills_dir())
}

/// Build the preamble from a given directory, for tests.
pub fn preamble_from(dir: &Path) -> String {
    const MAX_CHARS: usize = 8000;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return String::new();
    };
    let mut parts = Vec::new();
    let mut used = 0;
    for entry in entries.flatten() {
        let file = entry.path().join("SKILL.md");
        if !file.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let body = skill_body(&text).trim();
        if body.is_empty() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let block = format!("## Skill: {name}\n{body}");
        if used + block.len() > MAX_CHARS {
            break;
        }
        used += block.len();
        parts.push(block);
    }
    if parts.is_empty() {
        return String::new();
    }
    format!(
        "The following skills are installed. Follow one when the task matches it.\n\n{}",
        parts.join("\n\n")
    )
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

        let count = sync_between(from.path(), to.path()).expect("the sync");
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
        sync_between(from.path(), to.path()).expect("the first sync");
        std::fs::write(&file, "second").expect("the edit");
        sync_between(from.path(), to.path()).expect("the second sync");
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
        let text = preamble_from(dir.path());
        assert!(text.contains("Skill: demo"));
        assert!(text.contains("Do the thing."));
        assert!(!text.contains("hidden metadata"));
    }
}

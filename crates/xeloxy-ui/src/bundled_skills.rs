//! The skills bundled into the release.
//!
//! A small, licence-cleared set is embedded in the binary and written into
//! the profile on first run. A skill the person already has is left alone:
//! the bundle never overwrites a user's work. The full set of installed
//! skills is inventoried in `docs/SKILLS.md`; only the clearly licensed,
//! dependency-free ones are embedded here.

use std::path::Path;

use xeloxy_core::{Result, XeloxyError, XeloxyPaths};

/// One embedded skill: its folder name and its `SKILL.md`.
struct Bundled {
    name: &'static str,
    skill_md: &'static str,
}

/// The embedded set. Both are MIT with attribution in the file itself, and
/// neither needs an external tool, runtime or account to be useful.
const BUNDLED: &[Bundled] = &[
    Bundled {
        name: "karpathy-guidelines",
        skill_md: include_str!("assets/bundled-skills/karpathy-guidelines/SKILL.md"),
    },
    Bundled {
        name: "fixing-metadata",
        skill_md: include_str!("assets/bundled-skills/fixing-metadata/SKILL.md"),
    },
];

/// Write the bundled skills into the profile, skipping any that are already
/// there. Returns how many were written.
pub fn install(paths: &XeloxyPaths) -> Result<usize> {
    install_into(&paths.skills_dir())
}

/// Write into a given directory. Kept apart from [`install`] so a test can
/// use a temporary folder.
pub fn install_into(dir: &Path) -> Result<usize> {
    std::fs::create_dir_all(dir).map_err(|source| XeloxyError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut written = 0;
    for skill in BUNDLED {
        let folder = dir.join(skill.name);
        let file = folder.join("SKILL.md");
        if file.exists() {
            continue;
        }
        std::fs::create_dir_all(&folder).map_err(|source| XeloxyError::Io {
            path: folder.clone(),
            source,
        })?;
        std::fs::write(&file, skill.skill_md).map_err(|source| XeloxyError::Io {
            path: file.clone(),
            source,
        })?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_writes_into_an_empty_profile() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let written = install_into(dir.path()).expect("the bundle installs");
        assert_eq!(written, BUNDLED.len());
        for skill in BUNDLED {
            let file = dir.path().join(skill.name).join("SKILL.md");
            assert!(file.is_file(), "{} was written", skill.name);
            let text = std::fs::read_to_string(&file).expect("the skill reads");
            assert!(
                text.starts_with("---"),
                "{} keeps its frontmatter",
                skill.name
            );
        }
    }

    #[test]
    fn the_bundle_never_overwrites_a_skill_the_person_changed() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        install_into(dir.path()).expect("the first install");
        let file = dir.path().join(BUNDLED[0].name).join("SKILL.md");
        std::fs::write(&file, "my own version").expect("the person edits it");

        let written = install_into(dir.path()).expect("a second install");
        assert_eq!(written, 0);
        assert_eq!(
            std::fs::read_to_string(&file).expect("the skill reads"),
            "my own version"
        );
    }
}

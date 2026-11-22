//! The skills bundled into the release.
//!
//! A small, licence-cleared set is embedded in the binary and written into
//! the profile on first run. A skill the person has changed is left alone:
//! the bundle never overwrites a person's work. A skill that is still the
//! copy XELOXY wrote is refreshed when the embedded copy changes, so a fix
//! in a release reaches the profiles that already have it. The full set of
//! installed skills is inventoried in `docs/SKILLS.md`; only the clearly
//! licensed, dependency-free ones are embedded here.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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

/// The file that records the copies XELOXY wrote.
///
/// The record is what tells a copy the person has not touched from one they
/// have. Without it a bundled skill could never be refreshed, because a
/// changed file and an older copy look the same.
const MANIFEST: &str = ".xeloxy-bundled.json";

/// The recorded copies.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Manifest {
    /// The digest of the copy XELOXY wrote, by skill name.
    #[serde(default)]
    skills: BTreeMap<String, String>,
}

/// Write the bundled skills into the profile, skipping any that are already
/// there. Returns how many were written.
pub fn install(paths: &XeloxyPaths) -> Result<usize> {
    install_into(&paths.skills_dir())
}

/// Write into a given directory. Kept apart from [`install`] so a test can
/// use a temporary folder.
pub fn install_into(dir: &Path) -> Result<usize> {
    install_set_into(dir, BUNDLED)
}

/// Write a given set into a directory.
///
/// The set is a parameter so a test can offer a newer copy of a skill and
/// watch the old one be replaced.
fn install_set_into(dir: &Path, bundle: &[Bundled]) -> Result<usize> {
    std::fs::create_dir_all(dir).map_err(|source| XeloxyError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    let manifest_path = dir.join(MANIFEST);
    let mut manifest = read_manifest(&manifest_path);
    let mut written = 0;
    for skill in bundle {
        let folder = dir.join(skill.name);
        let file = folder.join("SKILL.md");
        let embedded = digest(skill.skill_md.as_bytes());

        if file.exists() {
            let current = std::fs::read(&file)
                .ok()
                .map(|bytes| digest(&bytes))
                .unwrap_or_default();
            let recorded = manifest.skills.get(skill.name).cloned();
            /* The copy is the person's when it no longer matches what
             * XELOXY wrote. A copy that matches the embedded one is
             * recorded, so a later release can refresh it. */
            let untouched = match recorded {
                Some(recorded) => current == recorded,
                None => current == embedded,
            };
            if !untouched {
                continue;
            }
            if current == embedded {
                manifest.skills.insert(skill.name.to_string(), embedded);
                continue;
            }
        }

        std::fs::create_dir_all(&folder).map_err(|source| XeloxyError::Io {
            path: folder.clone(),
            source,
        })?;
        std::fs::write(&file, skill.skill_md).map_err(|source| XeloxyError::Io {
            path: file.clone(),
            source,
        })?;
        manifest.skills.insert(skill.name.to_string(), embedded);
        written += 1;
    }
    write_manifest(&manifest_path, &manifest)?;
    Ok(written)
}

/// The digest of a copy, so a change can be seen.
fn digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The record of the copies XELOXY wrote.
fn read_manifest(path: &Path) -> Manifest {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Manifest::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Write the record down.
fn write_manifest(path: &Path, manifest: &Manifest) -> Result<()> {
    let text = serde_json::to_string_pretty(manifest)
        .map_err(|err| XeloxyError::Config(format!("the bundled skill record: {err}")))?;
    std::fs::write(path, text).map_err(|source| XeloxyError::Io {
        path: path.to_path_buf(),
        source,
    })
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

    /// A copy the person has not touched is refreshed.
    ///
    /// The record of what XELOXY wrote is what makes this possible: the
    /// copy is still the one from the release, so a newer release may
    /// replace it.
    #[test]
    fn a_copy_the_person_has_not_touched_is_refreshed() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let old = Bundled {
            name: "demo",
            skill_md: "the copy from the first release",
        };
        let new = Bundled {
            name: "demo",
            skill_md: "the copy from the second release",
        };
        install_set_into(dir.path(), &[old]).expect("the first install");
        let file = dir.path().join("demo").join("SKILL.md");

        // The person has not touched the copy, so the newer one replaces it.
        let written =
            install_set_into(dir.path(), std::slice::from_ref(&new)).expect("the second install");
        assert_eq!(written, 1);
        assert_eq!(
            std::fs::read_to_string(&file).expect("the skill reads"),
            "the copy from the second release"
        );

        // The record now names the newer copy.
        let manifest = read_manifest(&dir.path().join(MANIFEST));
        assert_eq!(
            manifest.skills.get("demo"),
            Some(&digest(new.skill_md.as_bytes()))
        );
    }

    /// A copy the person has changed is left alone, even when a newer copy
    /// is on offer.
    #[test]
    fn a_copy_the_person_has_changed_is_not_refreshed() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let old = Bundled {
            name: "demo",
            skill_md: "the copy from the first release",
        };
        let new = Bundled {
            name: "demo",
            skill_md: "the copy from the second release",
        };
        install_set_into(dir.path(), &[old]).expect("the first install");
        let file = dir.path().join("demo").join("SKILL.md");
        std::fs::write(&file, "my own version").expect("the person edits it");

        let written = install_set_into(dir.path(), &[new]).expect("the second install");
        assert_eq!(written, 0);
        assert_eq!(
            std::fs::read_to_string(&file).expect("the skill reads"),
            "my own version"
        );
    }

    /// The bundled skills say that they were reviewed.
    ///
    /// A skill with no review marker counts as reviewed because a person
    /// wrote it. These were written by XELOXY, so they say so.
    #[test]
    fn the_bundled_skills_carry_a_review_marker() {
        for skill in BUNDLED {
            let manifest = xeloxy_mcp::parse_skill_permissions(skill.skill_md);
            assert!(
                manifest.reviewed,
                "{} says that it was reviewed",
                skill.name
            );
        }
    }
}

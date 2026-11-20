//! The part of a skill's state that the person changes.
//!
//! The `SKILL.md` is the skill's definition and is read from disk. What the
//! person does with it, whether it is enabled, where it is available and how
//! often it was used, belongs to the profile and survives a restart. It is
//! kept in one small JSON file beside the other profile settings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError, XeloxyPaths};

/// One skill's mutable state, keyed by its name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillStateEntry {
    pub enabled: bool,
    pub scope: String,
    pub used: u64,
}

/// The whole map, keyed by skill name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillState {
    pub skills: BTreeMap<String, SkillStateEntry>,
}

impl SkillState {
    /// Load from a file, or start empty when it is not there yet.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(|source| XeloxyError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        serde_json::from_str(&text)
            .map_err(|err| XeloxyError::Config(format!("skill state: {err}")))
    }

    /// Save to a file, writing through a temporary file so a crash cannot
    /// leave a half-written state behind.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| XeloxyError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| XeloxyError::Config(format!("skill state: {err}")))?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, &text).map_err(|source| XeloxyError::Io {
            path: temp.clone(),
            source,
        })?;
        std::fs::rename(&temp, path).map_err(|source| XeloxyError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    /// The entry for a skill, creating a default one when absent.
    pub fn entry(&mut self, name: &str) -> &mut SkillStateEntry {
        self.skills
            .entry(name.to_string())
            .or_insert_with(|| SkillStateEntry {
                enabled: true,
                scope: "All workspaces".to_string(),
                used: 0,
            })
    }
}

/// Where the state file lives in a profile.
pub fn state_path(paths: &XeloxyPaths) -> PathBuf {
    paths.config_dir().join("skills-state.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_survives_a_reload() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("skills-state.json");
        let mut state = SkillState::default();
        state.entry("demo").enabled = false;
        state.entry("demo").used = 3;
        state.save(&path).expect("the state saves");

        let loaded = SkillState::load(&path).expect("the state loads");
        assert!(!loaded.skills["demo"].enabled);
        assert_eq!(loaded.skills["demo"].used, 3);
    }

    #[test]
    fn a_missing_file_is_an_empty_state() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = SkillState::load(&dir.path().join("none.json")).expect("an empty state");
        assert!(state.skills.is_empty());
    }
}

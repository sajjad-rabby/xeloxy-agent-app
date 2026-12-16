//! Workspace and project management.
//!
//! A *project* is a folder on disk that XELOXY has been given permission to
//! work inside. The registry keeps the list of known projects, which one is
//! active, and the per-project context (instructions) that agents read.
//!
//! The registry is persisted as JSON so the workspace survives a restart.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

/// A project folder XELOXY can work in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Stable identifier, e.g. `prj_...`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Absolute path to the project root.
    pub root: PathBuf,
    /// Pinned projects sort first and are never auto-closed.
    #[serde(default)]
    pub pinned: bool,
    /// Epoch milliseconds when the project was added.
    #[serde(default)]
    pub created_at: i64,
    /// Epoch milliseconds of the last time the project was opened.
    #[serde(default)]
    pub last_opened_at: Option<i64>,
    /// Workspace-specific instructions, e.g. the contents of `AGENTS.md`.
    #[serde(default)]
    pub instructions: Option<String>,
    /// Template the project was created from.
    #[serde(default)]
    pub template: Option<String>,
    /// Whether the project is currently open.
    #[serde(default = "default_true")]
    pub open: bool,
}

fn default_true() -> bool {
    true
}

impl Project {
    /// Create a project record for a folder.
    pub fn new(name: impl Into<String>, root: impl Into<PathBuf>) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Self {
            id: format!("prj_{}", uuid::Uuid::new_v4().simple()),
            name: name.into(),
            root: root.into(),
            pinned: false,
            created_at: now,
            last_opened_at: Some(now),
            instructions: None,
            template: None,
            open: true,
        }
    }

    /// The project name, falling back to the folder name.
    pub fn display_name(&self) -> String {
        if self.name.trim().is_empty() {
            self.root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| self.root.to_string_lossy().to_string())
        } else {
            self.name.clone()
        }
    }
}

/// The persisted registry file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RegistryFile {
    #[serde(default)]
    projects: Vec<Project>,
    #[serde(default)]
    active: Option<String>,
}

/// The set of known projects plus the active selection.
#[derive(Debug, Clone)]
pub struct ProjectRegistry {
    file: PathBuf,
    projects: Vec<Project>,
    active: Option<String>,
}

impl ProjectRegistry {
    /// Load a registry from disk, or start an empty one when the file is absent.
    pub fn load(file: impl Into<PathBuf>) -> Result<Self> {
        let file = file.into();
        if !file.exists() {
            return Ok(Self {
                file,
                projects: Vec::new(),
                active: None,
            });
        }
        let raw = std::fs::read_to_string(&file).map_err(|e| XeloxyError::io(&file, e))?;
        let parsed: RegistryFile = serde_json::from_str(&raw)?;
        Ok(Self {
            file,
            projects: parsed.projects,
            active: parsed.active,
        })
    }

    /// Where the registry is stored.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Every known project, pinned first then most recently opened.
    pub fn list(&self) -> Vec<&Project> {
        let mut items: Vec<&Project> = self.projects.iter().collect();
        items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.last_opened_at.cmp(&a.last_opened_at))
                .then_with(|| a.name.cmp(&b.name))
        });
        items
    }

    /// The active project, if any.
    pub fn active(&self) -> Option<&Project> {
        let id = self.active.as_ref()?;
        self.projects.iter().find(|p| &p.id == id)
    }

    /// Look a project up by id.
    pub fn get(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// Projects that are open, pinned first.
    pub fn open_projects(&self) -> Vec<&Project> {
        self.list().into_iter().filter(|p| p.open).collect()
    }

    /// Recently opened projects, newest first.
    pub fn recents(&self, limit: usize) -> Vec<&Project> {
        let mut items: Vec<&Project> = self
            .projects
            .iter()
            .filter(|p| p.last_opened_at.is_some())
            .collect();
        items.sort_by_key(|p| std::cmp::Reverse(p.last_opened_at));
        items.truncate(limit);
        items
    }

    /// Register a new project folder.
    ///
    /// The folder must already exist; use [`ProjectRegistry::create_folder`]
    /// to make a new one.
    pub fn add(&mut self, name: impl Into<String>, root: impl Into<PathBuf>) -> Result<Project> {
        let root = root.into();
        let canonical = root.canonicalize().map_err(|e| XeloxyError::io(&root, e))?;
        if !canonical.is_dir() {
            return Err(XeloxyError::config(format!(
                "{} is not a folder",
                canonical.display()
            )));
        }
        // Re-adding a known folder re-opens it instead of duplicating it.
        if let Some(existing) = self.projects.iter_mut().find(|p| p.root == canonical) {
            existing.open = true;
            existing.last_opened_at = Some(chrono::Utc::now().timestamp_millis());
            let project = existing.clone();
            self.active = Some(project.id.clone());
            self.save()?;
            return Ok(project);
        }
        let mut project = Project::new(name, canonical);
        if project.name.trim().is_empty() {
            project.name = project
                .root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "project".to_string());
        }
        self.projects.push(project.clone());
        self.active = Some(project.id.clone());
        self.save()?;
        Ok(project)
    }

    /// Create a new project folder and register it.
    pub fn create_folder(
        &mut self,
        name: impl Into<String>,
        parent: impl AsRef<Path>,
        folder_name: &str,
    ) -> Result<Project> {
        let parent = parent.as_ref();
        if !parent.is_dir() {
            return Err(XeloxyError::config(format!(
                "parent folder {} does not exist",
                parent.display()
            )));
        }
        // The folder name must be a single normal path component.
        // `parent.join(folder_name)` would otherwise happily follow
        // `..`, a nested `a/b`, or an absolute path and create (and
        // register) a project somewhere other than directly under
        // `parent`. Both separators are rejected on every platform so a
        // name created on one OS cannot become a path on another.
        let mut components = Path::new(folder_name).components();
        let single_normal_component = matches!(
            (components.next(), components.next()),
            (Some(Component::Normal(_)), None)
        );
        if !single_normal_component || folder_name.contains('/') || folder_name.contains('\\') {
            return Err(XeloxyError::config(format!(
                "folder name {folder_name:?} must be a single folder name, not a path"
            )));
        }
        let parent_canonical = parent
            .canonicalize()
            .map_err(|e| XeloxyError::io(parent, e))?;
        let target = parent.join(folder_name);
        // `symlink_metadata`, not `exists()`: a dangling symlink with this
        // name still occupies it and must not be followed.
        if target.symlink_metadata().is_ok() {
            return Err(XeloxyError::config(format!(
                "{} already exists",
                target.display()
            )));
        }
        // `create_dir`, not `create_dir_all`: exactly one new directory,
        // directly under the parent.
        std::fs::create_dir(&target).map_err(|e| XeloxyError::io(&target, e))?;
        let target_canonical = target
            .canonicalize()
            .map_err(|e| XeloxyError::io(&target, e))?;
        if target_canonical.parent() != Some(parent_canonical.as_path()) {
            return Err(XeloxyError::config(format!(
                "{} is not directly under {}",
                target_canonical.display(),
                parent_canonical.display()
            )));
        }
        self.add(name, target)
    }

    /// Rename a project.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<()> {
        let project = self
            .projects
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| XeloxyError::NotFound(format!("project {id}")))?;
        project.name = name.to_string();
        self.save()
    }

    /// Close a project. Pinned projects cannot be closed.
    pub fn close(&mut self, id: &str) -> Result<()> {
        let project = self
            .projects
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| XeloxyError::NotFound(format!("project {id}")))?;
        if project.pinned {
            return Err(XeloxyError::config(
                "a pinned project cannot be closed; unpin it first",
            ));
        }
        project.open = false;
        if self.active.as_deref() == Some(id) {
            self.active = self
                .projects
                .iter()
                .filter(|p| p.open && p.id != id)
                .max_by_key(|p| p.last_opened_at)
                .map(|p| p.id.clone());
        }
        self.save()
    }

    /// Pin or unpin a project.
    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> Result<()> {
        let project = self
            .projects
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| XeloxyError::NotFound(format!("project {id}")))?;
        project.pinned = pinned;
        self.save()
    }

    /// Switch the active project.
    pub fn switch(&mut self, id: &str) -> Result<Project> {
        let project = self
            .projects
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| XeloxyError::NotFound(format!("project {id}")))?;
        project.open = true;
        project.last_opened_at = Some(chrono::Utc::now().timestamp_millis());
        let project = project.clone();
        self.active = Some(project.id.clone());
        self.save()?;
        Ok(project)
    }

    /// Store workspace-specific instructions for a project.
    pub fn set_instructions(&mut self, id: &str, instructions: Option<String>) -> Result<()> {
        let project = self
            .projects
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| XeloxyError::NotFound(format!("project {id}")))?;
        project.instructions = instructions;
        self.save()
    }

    /// Forget a project entirely. The folder on disk is left untouched.
    pub fn remove(&mut self, id: &str) -> Result<()> {
        let before = self.projects.len();
        self.projects.retain(|p| p.id != id);
        if self.projects.len() == before {
            return Err(XeloxyError::NotFound(format!("project {id}")));
        }
        if self.active.as_deref() == Some(id) {
            self.active = None;
        }
        self.save()
    }

    /// Write the registry to disk.
    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let payload = RegistryFile {
            projects: self.projects.clone(),
            active: self.active.clone(),
        };
        let json = serde_json::to_string_pretty(&payload)?;
        std::fs::write(&self.file, json).map_err(|e| XeloxyError::io(&self.file, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> (tempfile::TempDir, ProjectRegistry) {
        let dir = tempfile::tempdir().unwrap();
        let reg = ProjectRegistry::load(dir.path().join("projects.json")).unwrap();
        (dir, reg)
    }

    #[test]
    fn add_registers_and_activates() {
        let (dir, mut reg) = registry();
        let project = reg.add("demo", dir.path()).unwrap();
        assert_eq!(reg.active().unwrap().id, project.id);
        assert_eq!(reg.list().len(), 1);
    }

    #[test]
    fn adding_the_same_folder_twice_reopens_it() {
        let (dir, mut reg) = registry();
        let first = reg.add("demo", dir.path()).unwrap();
        let second = reg.add("demo again", dir.path()).unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(reg.list().len(), 1);
    }

    #[test]
    fn rename_and_pin_are_persisted() {
        let (dir, mut reg) = registry();
        let project = reg.add("demo", dir.path()).unwrap();
        reg.rename(&project.id, "renamed").unwrap();
        reg.set_pinned(&project.id, true).unwrap();

        let reloaded = ProjectRegistry::load(reg.file()).unwrap();
        let found = reloaded.get(&project.id).unwrap();
        assert_eq!(found.name, "renamed");
        assert!(found.pinned);
    }

    #[test]
    fn pinned_projects_cannot_be_closed() {
        let (dir, mut reg) = registry();
        let project = reg.add("demo", dir.path()).unwrap();
        reg.set_pinned(&project.id, true).unwrap();
        assert!(reg.close(&project.id).is_err());
        reg.set_pinned(&project.id, false).unwrap();
        assert!(reg.close(&project.id).is_ok());
    }

    #[test]
    fn closing_the_active_project_selects_another() {
        let (dir, mut reg) = registry();
        let first_root = dir.path().join("first-root");
        let second_root = dir.path().join("second-root");
        std::fs::create_dir_all(&first_root).unwrap();
        std::fs::create_dir_all(&second_root).unwrap();
        let first = reg.add("first", &first_root).unwrap();
        let second = reg.add("second", &second_root).unwrap();
        assert_eq!(reg.active().unwrap().id, second.id);
        reg.close(&second.id).unwrap();
        assert_eq!(reg.active().unwrap().id, first.id);
    }

    #[test]
    fn create_folder_makes_a_new_directory() {
        let (dir, mut reg) = registry();
        let project = reg
            .create_folder("fresh", dir.path(), "fresh-project")
            .unwrap();
        assert!(project.root.is_dir());
        assert!(project.root.ends_with("fresh-project"));
    }

    #[test]
    fn create_folder_refuses_to_overwrite() {
        let (dir, mut reg) = registry();
        reg.create_folder("fresh", dir.path(), "dup").unwrap();
        assert!(reg.create_folder("fresh", dir.path(), "dup").is_err());
    }

    #[test]
    fn create_folder_rejects_path_like_folder_names() {
        let (dir, mut reg) = registry();
        let parent = dir.path().join("parent");
        std::fs::create_dir_all(&parent).unwrap();
        let absolute = dir.path().join("absolute-project");
        for bad in [
            "..",
            ".",
            "",
            "../evil",
            "nested/project",
            "nested\\project",
            absolute.to_str().unwrap(),
        ] {
            assert!(
                reg.create_folder("bad", &parent, bad).is_err(),
                "folder_name {bad:?} must be rejected"
            );
        }
        assert!(!dir.path().join("evil").exists());
        assert!(!parent.join("nested").exists());
        assert!(!absolute.exists());
        assert!(reg.list().is_empty());

        // A plain single-component name still works and lands directly
        // under the parent.
        let project = reg.create_folder("good", &parent, "good-project").unwrap();
        assert_eq!(
            project.root.parent(),
            Some(parent.canonicalize().unwrap().as_path())
        );
    }

    #[test]
    fn recents_are_newest_first() {
        let (dir, mut reg) = registry();
        let a_root = dir.path().join("a-root");
        let b_root = dir.path().join("b-root");
        std::fs::create_dir_all(&a_root).unwrap();
        std::fs::create_dir_all(&b_root).unwrap();
        let a = reg.add("a", &a_root).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let b = reg.add("b", &b_root).unwrap();
        let recents = reg.recents(2);
        assert_eq!(recents[0].id, b.id);
        assert_eq!(recents[1].id, a.id);
    }

    #[test]
    fn remove_forgets_the_project_but_keeps_the_folder() {
        let (dir, mut reg) = registry();
        let project = reg.add("demo", dir.path()).unwrap();
        reg.remove(&project.id).unwrap();
        assert!(reg.get(&project.id).is_none());
        assert!(dir.path().exists());
    }
}

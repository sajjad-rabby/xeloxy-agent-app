//! Chat sessions and the workspaces they belong to.
//!
//! A session is a conversation bound to a workspace folder, the way a
//! coding agent is bound to the project it works on. The transcript is
//! kept on disk, so it survives a restart.
//!
//! The store is one JSON file in the profile. It is small, it is read at
//! boot and written when something changes, and it never holds a secret.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{now_ms, Result, XeloxyError};

/// One message in a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionMessage {
    /// `user` or `assistant`.
    pub role: String,
    pub content: String,
    pub at_ms: u64,
}

/// A conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    /// The folder this session works in.
    pub workspace: String,
    /// The model chosen for this session, when one was chosen.
    #[serde(default)]
    pub model: Option<String>,
    /// The reasoning effort chosen for this session.
    #[serde(default)]
    pub effort: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(default)]
    pub messages: Vec<SessionMessage>,
}

/// The sessions and the workspaces, kept in one file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionStore {
    #[serde(default)]
    pub sessions: Vec<ChatSession>,
    /// The folders a session can be bound to.
    #[serde(default)]
    pub workspaces: Vec<String>,
}

impl SessionStore {
    /// Read the store from disk.
    ///
    /// A file that cannot be read is not an error: the store starts empty
    /// rather than stopping the app.
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Write the store to disk.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string_pretty(self).map_err(|e| {
            XeloxyError::Engine(format!("the session store could not be written: {e}"))
        })?;
        std::fs::write(path, raw).map_err(|e| XeloxyError::io(path, e))
    }

    /// The sessions, newest first.
    pub fn list(&self) -> Vec<&ChatSession> {
        let mut sessions: Vec<&ChatSession> = self.sessions.iter().collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at_ms));
        sessions
    }

    /// One session by id.
    pub fn get(&self, id: &str) -> Option<&ChatSession> {
        self.sessions.iter().find(|session| session.id == id)
    }

    /// Start a new session in a workspace.
    ///
    /// The title is what the user typed; an empty title gets the workspace
    /// name, so a session is never nameless.
    pub fn create(
        &mut self,
        title: &str,
        workspace: &str,
        model: Option<String>,
        effort: Option<String>,
    ) -> ChatSession {
        let now = now_ms();
        let title = if title.trim().is_empty() {
            workspace_name(workspace)
        } else {
            title.trim().to_string()
        };

        let session = ChatSession {
            id: next_id(&self.sessions, now),
            title,
            workspace: workspace.to_string(),
            model,
            effort,
            created_at_ms: now,
            updated_at_ms: now,
            messages: Vec::new(),
        };
        self.sessions.push(session.clone());
        session
    }

    /// Add a message to a session.
    pub fn append_message(&mut self, id: &str, role: &str, content: &str) -> Result<()> {
        let session = self
            .sessions
            .iter_mut()
            .find(|session| session.id == id)
            .ok_or_else(|| XeloxyError::NotFound(format!("session `{id}`")))?;
        session.messages.push(SessionMessage {
            role: role.to_string(),
            content: content.to_string(),
            at_ms: now_ms(),
        });
        session.updated_at_ms = now_ms();
        Ok(())
    }

    /// Remove a session.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|session| session.id != id);
        self.sessions.len() != before
    }

    /// Add a workspace folder.
    ///
    /// The folder has to exist: a session bound to a folder that is not
    /// there would point at nothing.
    pub fn add_workspace(&mut self, path: &str) -> Result<String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(XeloxyError::Engine(
                "the workspace path is empty".to_string(),
            ));
        }

        let folder = PathBuf::from(trimmed);
        if !folder.is_dir() {
            return Err(XeloxyError::Engine(format!(
                "`{trimmed}` is not a folder on this machine."
            )));
        }

        let canonical = folder
            .canonicalize()
            .unwrap_or(folder)
            .to_string_lossy()
            .to_string();
        let canonical = plain_path(&canonical);

        if !self.workspaces.iter().any(|known| known == &canonical) {
            self.workspaces.push(canonical.clone());
        }
        Ok(canonical)
    }

    /// The workspaces, with the profile folder first.
    ///
    /// The profile folder is always offered, so a session can always be
    /// started somewhere.
    pub fn workspace_list(&self, profile: &Path) -> Vec<String> {
        let profile = profile
            .canonicalize()
            .unwrap_or_else(|_| profile.to_path_buf())
            .to_string_lossy()
            .to_string();
        let profile = plain_path(&profile);

        let mut list = vec![profile];
        for workspace in &self.workspaces {
            let workspace = plain_path(workspace);
            if !list.iter().any(|known| known == &workspace) {
                list.push(workspace);
            }
        }
        list
    }
}

/// A path a person can read.
///
/// Windows canonicalises to the extended-length form, which starts with
/// `\\?\`. That prefix is noise in a path shown in a picker.
fn plain_path(path: &str) -> String {
    path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

/// The name of a folder, used as a title when the user gave none.
fn workspace_name(workspace: &str) -> String {
    Path::new(workspace)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "New conversation".to_string())
}

/// An id that is not already taken.
fn next_id(sessions: &[ChatSession], now: u64) -> String {
    let mut id = format!("s-{now}");
    let mut counter = 1;
    while sessions.iter().any(|session| session.id == id) {
        id = format!("s-{now}-{counter}");
        counter += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> SessionStore {
        SessionStore::default()
    }

    #[test]
    fn a_session_is_created_in_its_workspace() {
        let mut store = store();
        let session = store.create("Fix the parser", "C:\\work\\parser", None, None);

        assert_eq!(session.title, "Fix the parser");
        assert_eq!(session.workspace, "C:\\work\\parser");
        assert!(session.messages.is_empty());
        assert_eq!(store.list().len(), 1);
    }

    #[test]
    fn an_empty_title_falls_back_to_the_workspace_name() {
        let mut store = store();
        let session = store.create("  ", "C:\\work\\parser", None, None);

        assert_eq!(session.title, "parser");
    }

    #[test]
    fn messages_are_kept_in_order() {
        let mut store = store();
        let session = store.create("Talk", "C:\\work", None, None);

        store
            .append_message(&session.id, "user", "hello")
            .expect("append");
        store
            .append_message(&session.id, "assistant", "hi")
            .expect("append");

        let stored = store.get(&session.id).expect("session");
        assert_eq!(stored.messages.len(), 2);
        assert_eq!(stored.messages[0].content, "hello");
        assert_eq!(stored.messages[1].role, "assistant");
    }

    #[test]
    fn a_message_for_an_unknown_session_is_refused() {
        let mut store = store();
        assert!(store.append_message("nope", "user", "hello").is_err());
    }

    #[test]
    fn a_session_can_be_removed() {
        let mut store = store();
        let session = store.create("Talk", "C:\\work", None, None);

        assert!(store.remove(&session.id));
        assert!(!store.remove(&session.id));
        assert!(store.get(&session.id).is_none());
    }

    #[test]
    fn a_workspace_must_be_a_folder_that_exists() {
        let mut store = store();
        let missing = store.add_workspace("C:\\definitely\\not\\here");
        assert!(missing.is_err());

        let empty = store.add_workspace("   ");
        assert!(empty.is_err());
    }

    #[test]
    fn the_profile_folder_is_always_offered() {
        let store = store();
        let list = store.workspace_list(Path::new("C:\\profile"));

        assert_eq!(list.len(), 1);
        assert_eq!(list[0], "C:\\profile");
    }

    #[test]
    fn a_workspace_path_has_no_windows_extended_prefix() {
        let mut store = store();
        let temp = std::env::temp_dir();
        let added = store.add_workspace(&temp.to_string_lossy()).expect("add");

        assert!(!added.starts_with(r"\\?\"), "got {added}");
        assert!(Path::new(&added).is_dir(), "got {added}");
    }

    #[test]
    fn an_old_workspace_path_is_shown_without_the_extended_prefix() {
        let mut store = store();
        store.workspaces.push(r"\\?\E:\work\parser".to_string());

        let list = store.workspace_list(Path::new("C:\\profile"));
        assert!(
            list.contains(&r"E:\work\parser".to_string()),
            "got {list:?}"
        );
    }

    #[test]
    fn sessions_are_listed_newest_first() {
        let mut store = store();
        let first = store.create("First", "C:\\work", None, None);
        let second = store.create("Second", "C:\\work", None, None);
        store.sessions[0].updated_at_ms = 1;
        store.sessions[1].updated_at_ms = 2;

        let listed = store.list();
        assert_eq!(listed[0].id, second.id);
        assert_eq!(listed[1].id, first.id);
    }

    #[test]
    fn the_store_survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("xeloxy-sessions-{}", now_ms()));
        let path = dir.join("sessions.json");

        let mut store = store();
        store.create(
            "Talk",
            "C:\\work",
            Some("openai/gpt".to_string()),
            Some("high".to_string()),
        );
        store.save(&path).expect("save");

        let loaded = SessionStore::load(&path);
        assert_eq!(loaded.sessions.len(), 1);
        assert_eq!(loaded.sessions[0].model.as_deref(), Some("openai/gpt"));
        assert_eq!(loaded.sessions[0].effort.as_deref(), Some("high"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

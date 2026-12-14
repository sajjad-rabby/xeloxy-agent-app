//! Chat sessions and the workspaces they belong to.
//!
//! A session is a conversation bound to a workspace folder, the way a
//! coding agent is bound to the project it works on.
//!
//! The conversations live in XELOXY's canonical store, so the Rig engine,
//! the OpenCode path and the UI all write to the same place and a
//! transcript survives a restart. This module is the view the UI uses over
//! that store; it holds no state of its own.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{EngineChoice, Result, XeloxyError};
use xeloxy_tasks::store::TaskStore;
use xeloxy_tasks::{Conversation, ConversationMessage, EngineSession, MessagePart};

/// The most a draft can hold.
///
/// The composer is for a task, not for a file: an attachment is read
/// separately and capped at 256 KB, so a draft that grows past this is a
/// paste that was meant for somewhere else.
const MAX_DRAFT_CHARS: usize = 32_000;

/// One message in a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionMessage {
    /// `user` or `assistant`.
    pub role: String,
    pub content: String,
    pub at_ms: u64,
    /// A reasoning trace the model exposed before this answer, when one was
    /// kept with the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
}

/// A conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    /// The folder this session works in.
    pub workspace: String,
    /// Whether this conversation has no chosen workspace.
    ///
    /// A conversation can run in the profile root before the person chooses
    /// a folder. The root is a useful execution directory, but it is not a
    /// workspace the person selected, so the interface keeps it in a
    /// separate group instead of filing it under a made-up workspace.
    #[serde(default)]
    pub unbound: bool,
    /// The model chosen for this session, when one was chosen.
    #[serde(default)]
    pub model: Option<String>,
    /// The reasoning effort chosen for this session.
    #[serde(default)]
    pub effort: Option<String>,
    /// The engine chosen for this session.
    #[serde(default)]
    pub engine: EngineChoice,
    /// Whether the person pinned this session to the top of the list.
    #[serde(default)]
    pub pinned: bool,
    /// What the person typed but did not send. Only the detail view fills it.
    #[serde(default)]
    pub draft: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    /// How many messages the transcript holds.
    ///
    /// The list view needs the count without reading every transcript.
    #[serde(default)]
    pub message_count: usize,
    /// The transcript. Only the detail view fills this in.
    #[serde(default)]
    pub messages: Vec<SessionMessage>,
}

/// The sessions and the workspaces, seen through the canonical store.
#[derive(Debug, Clone)]
pub struct SessionStore {
    store: TaskStore,
    /// The profile folder. It is the safe execution directory for a
    /// conversation that has no chosen workspace.
    profile: PathBuf,
}

impl SessionStore {
    /// Build the view over the canonical store.
    pub fn new(store: TaskStore, profile: impl Into<PathBuf>) -> Self {
        Self {
            store,
            profile: profile.into(),
        }
    }

    /// The profile root, as a plain path.
    ///
    /// This is the directory an unbound conversation runs in. It is not a
    /// workspace in the registry and no folder is created for it.
    pub fn profile_root(&self) -> String {
        let root = self
            .profile
            .canonicalize()
            .unwrap_or_else(|_| self.profile.clone());
        plain_path(&root.to_string_lossy())
    }

    /// Whether a folder is the profile root.
    pub fn is_profile_root(&self, path: &str) -> bool {
        same_path(path, &self.profile_root())
    }

    /// The path of the synthetic General workspace.
    ///
    /// Reading the path does not create the folder.
    pub fn general_workspace_path(&self) -> String {
        let folder = self.profile.join("workspaces").join("general");
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.clone());
        plain_path(&folder.to_string_lossy())
    }

    /// Whether a folder is the synthetic General workspace.
    pub fn is_general_workspace(&self, path: &str) -> bool {
        same_path(path, &self.general_workspace_path())
    }

    /// The General workspace.
    ///
    /// This folder is made only for the one-time migration of genuine
    /// legacy orphans. A fresh profile has no default workspace.
    pub fn general_workspace(&self) -> Result<String> {
        let folder = PathBuf::from(self.general_workspace_path());
        std::fs::create_dir_all(&folder).map_err(|err| {
            XeloxyError::Config(format!("the General workspace could not be made: {err}"))
        })?;
        let folder = folder
            .canonicalize()
            .unwrap_or_else(|_| folder.clone())
            .to_string_lossy()
            .to_string();
        let folder = plain_path(&folder);
        let _ = self.store.add_workspace(&folder);
        Ok(folder)
    }

    /// Move genuine legacy orphans into General.
    ///
    /// Older records could have an empty workspace. A profile with no such
    /// record must not make a General folder merely because the app
    /// started, so the folder is created only after an orphan is found.
    /// The count is returned so the move can be written down.
    pub fn migrate_to_general(&self) -> Result<usize> {
        let conversations = self.store.list_conversations()?;
        let orphans: Vec<_> = conversations
            .into_iter()
            .filter(|conversation| conversation.workspace.trim().is_empty())
            .collect();
        if orphans.is_empty() {
            return Ok(0);
        }

        let general = self.general_workspace()?;
        let mut moved = 0usize;
        for conversation in orphans {
            self.store
                .update_conversation_meta(&conversation.id, |record| {
                    record.workspace = general.clone();
                })?;
            moved += 1;
        }
        Ok(moved)
    }

    /// Remove an empty, unused synthetic General workspace.
    ///
    /// A previous build could make General during every first start. The
    /// cleanup is deliberately conservative: a conversation still bound to
    /// it, or a file inside it, keeps the folder. Only an empty or missing
    /// synthetic entry is removed.
    pub fn cleanup_empty_general(&self) -> Result<bool> {
        let general = self.general_workspace_path();
        let conversations = self.store.list_conversations()?;
        if conversations
            .iter()
            .any(|conversation| same_path(&conversation.workspace, &general))
        {
            return Ok(false);
        }

        let folder = PathBuf::from(&general);
        let folder_exists = folder.is_dir();
        if folder_exists {
            let mut entries = std::fs::read_dir(&folder).map_err(|err| {
                XeloxyError::Config(format!("the General workspace could not be read: {err}"))
            })?;
            if entries.next().transpose()?.is_some() {
                return Ok(false);
            }
        }

        let registered = self
            .store
            .workspaces()?
            .iter()
            .any(|workspace| same_path(workspace, &general));
        if registered {
            self.store.remove_workspace(&general)?;
        }
        if folder_exists {
            std::fs::remove_dir(&folder).map_err(|err| {
                XeloxyError::Config(format!("the General workspace could not be removed: {err}"))
            })?;
            let parent = folder.parent().unwrap_or(&self.profile);
            if parent.is_dir() {
                let _ = std::fs::remove_dir(parent);
            }
        }
        Ok(registered || folder_exists)
    }

    /// The canonical store behind the view.
    pub fn store(&self) -> &TaskStore {
        &self.store
    }

    /// The sessions, pinned first and then newest first.
    pub fn list(&self) -> Vec<ChatSession> {
        let Ok(conversations) = self.store.list_conversations() else {
            return Vec::new();
        };
        let mut sessions: Vec<ChatSession> = conversations
            .into_iter()
            .map(|conversation| self.view(conversation, false))
            .collect();
        // The rail shows names and times, not what was left in each
        // composer, so the draft stays out of the list payload.
        for session in &mut sessions {
            session.draft.clear();
        }
        // A pin is a display order on top of the store's own recency order.
        sessions.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
                .then_with(|| a.id.cmp(&b.id))
        });
        sessions
    }

    /// One session by id, with its transcript.
    pub fn get(&self, id: &str) -> Option<ChatSession> {
        let conversation = self.store.get_conversation(id).ok().flatten()?;
        Some(self.view(conversation, true))
    }

    /// Start a new session in a workspace.
    ///
    /// The title is what the user typed; an empty title gets the workspace
    /// name, so a session is never nameless.
    pub fn create(
        &self,
        title: &str,
        workspace: &str,
        model: Option<String>,
        effort: Option<String>,
        engine: EngineChoice,
    ) -> Result<ChatSession> {
        let conversation = Conversation::new(title, workspace, model, effort, engine);
        self.store.put_conversation(&conversation)?;
        Ok(self.view(conversation, false))
    }

    /// Add a message to a session.
    pub fn append_message(&self, id: &str, role: &str, content: &str) -> Result<()> {
        self.store.append_message(id, role, content).map(|_| ())
    }

    /// Add a message made of parts to a session.
    pub fn append_parts(
        &self,
        id: &str,
        role: &str,
        content: &str,
        parts: Vec<MessagePart>,
    ) -> Result<()> {
        self.store
            .append_message_parts(id, role, content, parts)
            .map(|_| ())
    }

    /// The transcript a model is given before the next message.
    ///
    /// Only the last `limit` messages are returned: an engine that is sent
    /// the whole transcript on every turn pays for it on every turn. The
    /// canonical record keeps everything; this is the window.
    pub fn recent_messages(&self, id: &str, limit: usize) -> Vec<ConversationMessage> {
        let Ok(mut messages) = self.store.messages(id) else {
            return Vec::new();
        };
        if limit > 0 && messages.len() > limit {
            messages.drain(..messages.len() - limit);
        }
        messages
    }

    /// How many messages the conversation holds.
    ///
    /// The count is the whole transcript, not the window: it is what says
    /// where a conversation has got to.
    pub fn message_count(&self, id: &str) -> usize {
        self.store.message_count(id).unwrap_or(0)
    }

    /// The engine session that serves a conversation.
    pub fn engine_session(&self, id: &str, engine: &str) -> Option<EngineSession> {
        self.store.engine_session(id, engine).ok().flatten()
    }

    /// Record the engine session that serves a conversation.
    pub fn put_engine_session(&self, session: &EngineSession) -> Result<()> {
        self.store.put_engine_session(session)
    }

    /// Resolve the canonical conversation behind an engine session id.
    ///
    /// The lookup is exact and durable. It is used only by trusted server
    /// code that has already authenticated the engine-side caller; model
    /// arguments never carry either id.
    pub fn conversation_for_engine_session(
        &self,
        engine: &str,
        engine_session_id: &str,
    ) -> Option<String> {
        self.store
            .conversation_for_engine_session(engine, engine_session_id)
            .ok()
            .flatten()
    }

    /// Forget an engine session the engine no longer has.
    pub fn clear_engine_session(&self, id: &str, engine: &str) -> Result<bool> {
        self.store.clear_engine_session(id, engine)
    }

    /// Remove a session.
    pub fn remove(&self, id: &str) -> bool {
        self.store.remove_conversation(id).unwrap_or(false)
    }

    /// Rename a session.
    ///
    /// The title is what the person typed. An empty title is refused rather
    /// than stored, because a nameless row in the rail is not a name.
    pub fn rename(&self, id: &str, title: &str) -> Result<ChatSession> {
        let title = title.trim();
        if title.is_empty() {
            return Err(XeloxyError::InvalidInput(
                "a conversation needs a name".to_string(),
            ));
        }
        if title.chars().count() > 120 {
            return Err(XeloxyError::InvalidInput(
                "a name can be at most 120 characters".to_string(),
            ));
        }
        let conversation = self.store.update_conversation_meta(id, |conversation| {
            conversation.title = title.to_string();
        })?;
        Ok(self.view(conversation, false))
    }

    /// Pin a session to the top, or let it fall back into recency order.
    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<ChatSession> {
        let conversation = self.store.update_conversation_meta(id, |conversation| {
            conversation.pinned = pinned;
        })?;
        Ok(self.view(conversation, false))
    }

    /// Keep what the person has typed but not sent.
    ///
    /// A draft is not activity, so it is written without touching the
    /// recency stamp: typing in a conversation must not reorder the rail.
    /// A very long paste is cut rather than refused, because losing the
    /// beginning of a draft would be worse than losing its tail.
    pub fn set_draft(&self, id: &str, draft: &str) -> Result<ChatSession> {
        let draft: String = draft.chars().take(MAX_DRAFT_CHARS).collect();
        let conversation = self.store.update_conversation_meta(id, |conversation| {
            conversation.draft = draft;
        })?;
        Ok(self.view(conversation, false))
    }

    /// Keep the selection a chat ran with.
    ///
    /// The model, the effort and the engine choice belong to the chat, so
    /// reopening it brings the same selection back. The record is written
    /// without touching the recency stamp: the message that carried the
    /// selection is what made the chat recent.
    pub fn set_selection(
        &self,
        id: &str,
        model: Option<String>,
        effort: Option<String>,
        engine: EngineChoice,
    ) -> Result<ChatSession> {
        let conversation = self.store.update_conversation_meta(id, |conversation| {
            conversation.model = model;
            conversation.effort = effort;
            conversation.engine = engine;
        })?;
        Ok(self.view(conversation, false))
    }

    /// Add a workspace folder.
    ///
    /// The folder has to exist: a session bound to a folder that is not
    /// there would point at nothing.
    pub fn add_workspace(&self, path: &str) -> Result<String> {
        self.store.add_workspace(path)
    }

    /// Forget a workspace folder.
    ///
    /// The conversations bound to it are kept.
    pub fn remove_workspace(&self, path: &str) -> Result<bool> {
        self.store.remove_workspace(path)
    }

    /// The workspaces that are bound on this machine.
    ///
    /// There is no default workspace. A folder is a workspace because the
    /// person chose it, and a folder that was never chosen is not offered.
    pub fn workspace_list(&self) -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        for workspace in self.store.workspaces().unwrap_or_default() {
            let workspace = plain_path(&workspace);
            if !list
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&workspace))
            {
                list.push(workspace);
            }
        }
        list
    }

    /// Bind a conversation to a workspace.
    ///
    /// An empty folder unbinds the conversation, which is allowed: a
    /// conversation can be started before the person has chosen where it
    /// works.
    pub fn set_workspace(&self, id: &str, workspace: &str) -> Result<ChatSession> {
        let workspace = workspace.trim();
        if !workspace.is_empty() && !Path::new(workspace).is_dir() {
            return Err(XeloxyError::InvalidInput(
                "that folder is not on this machine".to_string(),
            ));
        }
        let workspace = workspace.to_string();
        let conversation = self.store.update_conversation_meta(id, |conversation| {
            conversation.workspace = workspace.clone();
        })?;
        Ok(self.view(conversation, false))
    }

    /// Bring the conversations from the old JSON file into the canonical
    /// store.
    ///
    /// The old file is read once, when the canonical store has nothing in
    /// it. The file is left where it is: it is the user's data, and this
    /// code does not delete anything.
    ///
    /// Returns how many conversations were brought over.
    pub fn import_legacy(&self, path: &Path) -> Result<usize> {
        if !self.store.list_conversations()?.is_empty() {
            // The canonical store already has conversations, so this is not a
            // first start and nothing is imported.
            return Ok(0);
        }
        let legacy = LegacyStore::load(path);
        if legacy.sessions.is_empty() && legacy.workspaces.is_empty() {
            return Ok(0);
        }

        let mut imported = 0usize;
        for session in &legacy.sessions {
            let conversation = Conversation::new(
                &session.title,
                &session.workspace,
                session.model.clone(),
                session.effort.clone(),
                session.engine,
            );
            self.store.put_conversation(&conversation)?;
            for message in &session.messages {
                self.store
                    .append_message(&conversation.id, &message.role, &message.content)?;
            }
            imported += 1;
        }
        for workspace in &legacy.workspaces {
            // A workspace that is not on this machine any more is skipped
            // rather than added as a broken entry.
            if Path::new(workspace).is_dir() {
                let _ = self.store.add_workspace(workspace);
            }
        }
        Ok(imported)
    }

    /// Turn a stored conversation into the view the UI uses.
    fn view(&self, conversation: Conversation, with_messages: bool) -> ChatSession {
        let messages = if with_messages {
            self.store
                .messages(&conversation.id)
                .unwrap_or_default()
                .into_iter()
                .map(|message| {
                    let reasoning = message.parts().into_iter().find_map(|part| match part {
                        MessagePart::Reasoning { text } => Some(text),
                        _ => None,
                    });
                    SessionMessage {
                        role: message.role,
                        content: message.content,
                        at_ms: message.at_ms,
                        reasoning,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let message_count = self.store.message_count(&conversation.id).unwrap_or(0);
        ChatSession {
            id: conversation.id,
            title: conversation.title,
            unbound: conversation.workspace.trim().is_empty()
                || self.is_profile_root(&conversation.workspace),
            workspace: conversation.workspace,
            model: conversation.model,
            effort: conversation.effort,
            engine: conversation.engine,
            pinned: conversation.pinned,
            draft: conversation.draft,
            created_at_ms: conversation.created_at_ms,
            updated_at_ms: conversation.updated_at_ms,
            message_count,
            messages,
        }
    }
}

/// A path a person can read.
///
/// Windows canonicalises to the extended-length form, which starts with
/// `\\?\`. That prefix is noise in a path shown in a picker.
fn plain_path(path: &str) -> String {
    path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

/// Compare two Windows paths without treating their spelling as different.
///
/// The canonical store removes the extended-length prefix, while a value
/// written by an older build may still carry it. Drive-letter case and a
/// trailing separator do not name another folder.
fn same_path(left: &str, right: &str) -> bool {
    let normalize = |path: &str| {
        let path = plain_path(path.trim());
        let trimmed = path.trim_end_matches(['\\', '/']);
        if trimmed.len() > 2 {
            trimmed.to_string()
        } else {
            path
        }
    };
    if normalize(left).eq_ignore_ascii_case(&normalize(right)) {
        return true;
    }
    /* The same folder can be spelled two ways: an 8.3 short name and the
     * long name, a junction and the folder it points at, a path that
     * walks through `..` and the folder it lands on. When the spellings
     * differ, the filesystem is asked which folder each one names.
     *
     * Without this, a profile folder whose path carries a short name is
     * not recognised as the profile root, and a conversation that has no
     * workspace is reported as bound to one. */
    match (canonical_folder(left), canonical_folder(right)) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(&right),
        _ => false,
    }
}

/// The folder a path names, as the filesystem spells it.
fn canonical_folder(path: &str) -> Option<String> {
    let canonical = std::fs::canonicalize(path.trim()).ok()?;
    let plain = plain_path(&canonical.to_string_lossy());
    let trimmed = plain.trim_end_matches(['\\', '/']);
    if trimmed.len() > 2 {
        Some(trimmed.to_string())
    } else {
        Some(plain)
    }
}

/// The conversations as the old JSON file held them.
///
/// This is only read, never written. It exists so the conversations a user
/// already had are not lost when the canonical store takes over.
#[derive(Debug, Clone, Default, Deserialize)]
struct LegacyStore {
    #[serde(default)]
    sessions: Vec<LegacySession>,
    #[serde(default)]
    workspaces: Vec<String>,
}

/// One conversation as the old JSON file held it.
#[derive(Debug, Clone, Deserialize)]
struct LegacySession {
    #[serde(default)]
    title: String,
    #[serde(default)]
    workspace: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default)]
    engine: EngineChoice,
    #[serde(default)]
    messages: Vec<SessionMessage>,
}

impl LegacyStore {
    /// Read the old file. A file that cannot be read is not an error.
    fn load(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }
}

/// The error a missing conversation produces.
pub fn missing_session(id: &str) -> XeloxyError {
    XeloxyError::NotFound(format!("session `{id}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(dir: &Path) -> SessionStore {
        let tasks = TaskStore::open(dir.join("tasks.redb")).expect("the store opens");
        SessionStore::new(tasks, dir)
    }

    #[test]
    fn a_session_is_created_in_its_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create(
                "Fix the parser",
                "C:\\work\\parser",
                None,
                None,
                EngineChoice::Auto,
            )
            .expect("the session is created");

        assert_eq!(session.title, "Fix the parser");
        assert_eq!(session.workspace, "C:\\work\\parser");
        assert_eq!(session.message_count, 0);
        assert_eq!(store.list().len(), 1);
    }

    /// The window a model is given: the latest messages, in order.
    #[test]
    fn the_history_window_keeps_the_latest_messages() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .unwrap();
        for turn in 0..6 {
            store
                .append_message(&session.id, "user", &format!("message {turn}"))
                .unwrap();
        }

        let window = store.recent_messages(&session.id, 4);
        assert_eq!(window.len(), 4);
        assert_eq!(window[0].content, "message 2");
        assert_eq!(window[3].content, "message 5");
        // The canonical record keeps everything the window left out.
        assert_eq!(store.store.messages(&session.id).unwrap().len(), 6);

        // A conversation shorter than the window comes back whole, and a
        // window of zero means no limit rather than no history.
        assert_eq!(store.recent_messages(&session.id, 50).len(), 6);
        assert_eq!(store.recent_messages(&session.id, 0).len(), 6);
    }

    /// The selection a chat ran with is kept on the chat.
    ///
    /// The record is what a reopened chat reads, so the model, the effort
    /// and the engine choice have to be there after the run.
    #[test]
    fn the_selection_is_kept_on_the_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .unwrap();

        store
            .set_selection(
                &session.id,
                Some("nvidia-nim/nemotron-3.5-lightning-30b-a3b".to_string()),
                Some("high".to_string()),
                EngineChoice::Rig,
            )
            .unwrap();

        let record = store.get(&session.id).expect("the conversation");
        assert_eq!(
            record.model.as_deref(),
            Some("nvidia-nim/nemotron-3.5-lightning-30b-a3b")
        );
        assert_eq!(record.effort.as_deref(), Some("high"));
        assert_eq!(record.engine, EngineChoice::Rig);
    }

    /// A chat that routes on its own keeps no model.
    ///
    /// The record says what the person chose. Under automatic routing the
    /// person chose nothing, so the record must not pretend otherwise.
    #[test]
    fn a_chat_that_routes_on_its_own_keeps_no_model() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .unwrap();

        store
            .set_selection(&session.id, None, None, EngineChoice::Auto)
            .unwrap();

        let record = store.get(&session.id).expect("the conversation");
        assert!(record.model.is_none());
        assert!(record.effort.is_none());
        assert_eq!(record.engine, EngineChoice::Auto);
    }

    #[test]
    fn an_engine_session_is_stored_beside_its_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::OpenCode)
            .unwrap();

        assert!(store.engine_session(&session.id, "opencode").is_none());
        store
            .put_engine_session(&EngineSession {
                conversation_id: session.id.clone(),
                engine: "opencode".to_string(),
                session_id: "ses_xeloxy_1".to_string(),
                synced_messages: 2,
                created_at_ms: 10,
                last_used_ms: 20,
            })
            .unwrap();

        let binding = store
            .engine_session(&session.id, "opencode")
            .expect("the binding");
        assert_eq!(binding.session_id, "ses_xeloxy_1");
    }

    #[test]
    fn an_empty_title_falls_back_to_the_workspace_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("  ", "C:\\work\\parser", None, None, EngineChoice::Auto)
            .expect("the session is created");

        assert_eq!(session.title, "parser");
    }

    #[test]
    fn a_session_can_be_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create(
                "Old name",
                "C:\\work\\parser",
                None,
                None,
                EngineChoice::Auto,
            )
            .expect("the session is created");

        let renamed = store
            .rename(&session.id, "  New name  ")
            .expect("the session is renamed");

        assert_eq!(renamed.title, "New name");
        assert_eq!(store.get(&session.id).unwrap().title, "New name");
        // A rename is about how the list reads, so it does not move the
        // conversation to the top of "newest first".
        assert_eq!(renamed.updated_at_ms, session.updated_at_ms);
    }

    #[test]
    fn a_blank_rename_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Kept", "C:\\work\\parser", None, None, EngineChoice::Auto)
            .expect("the session is created");

        let refused = store.rename(&session.id, "   ");

        assert!(refused.is_err());
        assert_eq!(store.get(&session.id).unwrap().title, "Kept");
    }

    #[test]
    fn a_pinned_session_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let older = store
            .create("Older", "C:\\work\\parser", None, None, EngineChoice::Auto)
            .expect("the first session is created");
        let newer = store
            .create("Newer", "C:\\work\\parser", None, None, EngineChoice::Auto)
            .expect("the second session is created");

        // Newest first, before anyone pins anything.
        assert_eq!(store.list()[0].id, newer.id);

        store
            .set_pinned(&older.id, true)
            .expect("the session is pinned");

        let list = store.list();
        assert_eq!(list[0].id, older.id);
        assert!(list[0].pinned);
        assert!(!list[1].pinned);

        store
            .set_pinned(&older.id, false)
            .expect("the session is unpinned");
        assert_eq!(store.list()[0].id, newer.id);
    }

    #[test]
    fn a_draft_is_kept_and_does_not_reorder_the_rail() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .expect("create");
        let before = store.get(&session.id).unwrap().updated_at_ms;

        store
            .set_draft(&session.id, "half a thought")
            .expect("the draft is saved");

        let opened = store.get(&session.id).expect("session");
        assert_eq!(opened.draft, "half a thought");
        // Typing is not activity: the recency stamp is untouched.
        assert_eq!(opened.updated_at_ms, before);
        // The rail reads the list, and the list does not carry drafts.
        assert!(store.list()[0].draft.is_empty());

        store
            .set_draft(&session.id, "")
            .expect("the draft is cleared");
        assert!(store.get(&session.id).unwrap().draft.is_empty());
    }

    #[test]
    fn a_draft_past_the_cap_is_cut_rather_than_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .expect("create");

        let long = "a".repeat(MAX_DRAFT_CHARS + 500);
        let saved = store
            .set_draft(&session.id, &long)
            .expect("the draft is saved");

        assert_eq!(saved.draft.chars().count(), MAX_DRAFT_CHARS);
        assert!(saved.draft.starts_with('a'));
    }

    #[test]
    fn messages_are_kept_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .expect("create");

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
        assert_eq!(stored.message_count, 2);
    }

    #[test]
    fn a_message_for_an_unknown_session_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        assert!(store.append_message("nope", "user", "hello").is_err());
    }

    #[test]
    fn a_session_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("Talk", "C:\\work", None, None, EngineChoice::Auto)
            .expect("create");

        assert!(store.remove(&session.id));
        assert!(!store.remove(&session.id));
        assert!(store.get(&session.id).is_none());
    }

    #[test]
    fn a_workspace_must_be_a_folder_that_exists() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let missing = store.add_workspace("C:\\definitely\\not\\here");
        assert!(missing.is_err());

        let empty = store.add_workspace("   ");
        assert!(empty.is_err());
    }

    #[test]
    fn there_is_no_default_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let list = store.workspace_list();

        assert!(list.is_empty(), "got {list:?}");
    }

    #[test]
    fn a_profile_without_orphans_does_not_make_a_general_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());

        assert_eq!(store.migrate_to_general().expect("the check works"), 0);
        assert!(!dir.path().join("workspaces").join("general").exists());
        assert!(store.workspace_list().is_empty());
    }

    #[test]
    fn an_empty_synthetic_general_workspace_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let general = store.general_workspace().expect("General is made");
        assert!(Path::new(&general).is_dir());

        assert!(store.cleanup_empty_general().expect("the cleanup works"));
        assert!(!Path::new(&general).exists());
        assert!(store.workspace_list().is_empty());
    }

    #[test]
    fn a_general_workspace_with_a_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let general = store.general_workspace().expect("General is made");
        std::fs::write(Path::new(&general).join("keep.txt"), "mine").expect("the file is written");

        assert!(!store.cleanup_empty_general().expect("the cleanup works"));
        assert!(Path::new(&general).join("keep.txt").is_file());
        assert!(store
            .workspace_list()
            .iter()
            .any(|workspace| same_path(workspace, &general)));
    }

    #[test]
    fn a_general_workspace_with_a_conversation_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let general = store.general_workspace().expect("General is made");
        store
            .create("Kept", &general, None, None, EngineChoice::Auto)
            .expect("the session is created");

        assert!(!store.cleanup_empty_general().expect("the cleanup works"));
        assert!(Path::new(&general).is_dir());
    }

    #[test]
    fn a_profile_root_conversation_is_marked_unbound() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let root = dir.path().to_string_lossy().into_owned();
        let session = store
            .create("Unbound", &root, None, None, EngineChoice::Auto)
            .expect("the session is created");

        assert!(session.unbound);
    }

    #[test]
    fn the_profile_root_is_recognised_however_it_is_spelled() {
        /* The profile root can reach the code spelled two ways: the long
         * name and the 8.3 short name the Windows temporary folder is
         * handed out under on some accounts. A conversation that has no
         * workspace has to stay unbound whichever spelling arrived. */
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let root = dir.path().to_string_lossy().into_owned();

        /* The spelling that walks through the folder itself. It names the
         * same folder as the plain path and is not the same string. */
        let roundabout = format!("{}\\.\\.", dir.path().to_string_lossy());
        assert_ne!(roundabout.to_lowercase(), root.to_lowercase());
        assert!(store.is_profile_root(&roundabout));
        assert!(store.is_profile_root(&root));

        /* A folder that is not the profile root is not the profile root. */
        let other = dir.path().join("somewhere-else");
        std::fs::create_dir_all(&other).unwrap();
        assert!(!store.is_profile_root(&other.to_string_lossy()));
    }

    #[test]
    fn a_bound_folder_is_offered_as_a_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let temp = std::env::temp_dir();
        store.add_workspace(&temp.to_string_lossy()).expect("add");

        let list = store.workspace_list();
        assert_eq!(list.len(), 1);
        assert!(list[0].ends_with("Temp") || list[0].ends_with("temp"));
    }

    #[test]
    fn a_conversation_can_be_bound_to_a_workspace_after_it_is_started() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("", "", None, None, EngineChoice::Auto)
            .expect("the session is created");
        assert_eq!(session.workspace, "");

        let temp = std::env::temp_dir();
        let bound = store
            .set_workspace(&session.id, &temp.to_string_lossy())
            .expect("the conversation is bound");
        assert_eq!(bound.workspace, temp.to_string_lossy());
    }

    #[test]
    fn a_conversation_cannot_be_bound_to_a_folder_that_is_not_there() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let session = store
            .create("", "", None, None, EngineChoice::Auto)
            .expect("the session is created");

        let missing = store.set_workspace(&session.id, "C:\\definitely\\not\\here");
        assert!(missing.is_err());
    }

    #[test]
    fn the_conversations_without_a_workspace_are_moved_into_general() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let orphan = store
            .create("Older talk", "", None, None, EngineChoice::Auto)
            .expect("the session is created");
        let temp = std::env::temp_dir();
        store.add_workspace(&temp.to_string_lossy()).expect("add");
        let kept = store
            .create(
                "Kept talk",
                &temp.to_string_lossy(),
                None,
                None,
                EngineChoice::Auto,
            )
            .expect("the session is created");

        let moved = store.migrate_to_general().expect("the move happens");
        assert_eq!(moved, 1);

        let general = store.general_workspace().expect("General is there");
        assert_eq!(store.get(&orphan.id).unwrap().workspace, general);
        assert_eq!(
            store.get(&kept.id).unwrap().workspace,
            temp.to_string_lossy()
        );
    }

    #[test]
    fn the_move_into_general_happens_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store
            .create("Older talk", "", None, None, EngineChoice::Auto)
            .expect("the session is created");

        assert_eq!(store.migrate_to_general().expect("the move happens"), 1);
        assert_eq!(store.migrate_to_general().expect("the move happens"), 0);
    }

    #[test]
    fn a_workspace_path_has_no_windows_extended_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let temp = std::env::temp_dir();
        let added = store.add_workspace(&temp.to_string_lossy()).expect("add");

        assert!(!added.starts_with(r"\\?\"), "got {added}");
        assert!(Path::new(&added).is_dir(), "got {added}");
    }

    #[test]
    fn an_old_workspace_path_is_shown_without_the_extended_prefix() {
        // The canonical store normalises the path when it is written, and
        // the view normalises it again when it is read, so a path that came
        // from an older version is never shown with the prefix.
        assert_eq!(plain_path(r"\\?\E:\work\parser"), r"E:\work\parser");
    }

    #[test]
    fn the_old_json_file_is_brought_into_the_canonical_store() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_path = dir.path().join("sessions.json");
        let legacy = serde_json::json!({
            "sessions": [{
                "id": "s-1",
                "title": "Old talk",
                "workspace": "C:\\work",
                "model": "openai/gpt",
                "effort": "high",
                "created_at_ms": 1,
                "updated_at_ms": 2,
                "messages": [
                    { "role": "user", "content": "hello", "at_ms": 1 },
                    { "role": "assistant", "content": "hi", "at_ms": 2 }
                ]
            }],
            "workspaces": []
        });
        std::fs::write(&legacy_path, legacy.to_string()).expect("the old file is written");

        let store = store(dir.path());
        let imported = store.import_legacy(&legacy_path).expect("the import works");
        assert_eq!(imported, 1);

        let sessions = store.list();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].title, "Old talk");
        assert_eq!(sessions[0].model.as_deref(), Some("openai/gpt"));
        assert_eq!(sessions[0].effort.as_deref(), Some("high"));
        assert_eq!(sessions[0].message_count, 2);
    }

    #[test]
    fn the_old_json_file_is_not_imported_twice() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_path = dir.path().join("sessions.json");
        let legacy = serde_json::json!({
            "sessions": [{
                "id": "s-1",
                "title": "Old talk",
                "workspace": "C:\\work",
                "created_at_ms": 1,
                "updated_at_ms": 2,
                "messages": []
            }],
            "workspaces": []
        });
        std::fs::write(&legacy_path, legacy.to_string()).expect("the old file is written");

        let store = store(dir.path());
        assert_eq!(store.import_legacy(&legacy_path).expect("first import"), 1);
        assert_eq!(store.import_legacy(&legacy_path).expect("second import"), 0);
        assert_eq!(store.list().len(), 1);
    }

    #[test]
    fn sessions_are_listed_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let first = store
            .create("First", "C:\\work", None, None, EngineChoice::Auto)
            .expect("create");
        let second = store
            .create("Second", "C:\\work", None, None, EngineChoice::Auto)
            .expect("create");

        // The second conversation is newer because it was created later.
        let listed = store.list();
        assert_eq!(listed[0].id, second.id);
        assert_eq!(listed[1].id, first.id);
    }

    #[test]
    fn the_store_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let session_id = {
            let store = store(dir.path());
            let session = store
                .create(
                    "Talk",
                    "C:\\work",
                    Some("openai/gpt".to_string()),
                    Some("high".to_string()),
                    EngineChoice::Auto,
                )
                .expect("create");
            store
                .append_message(&session.id, "user", "hello")
                .expect("append");
            session.id
        };

        // A second view over the same file sees the conversation.
        let store = store(dir.path());
        let session = store.get(&session_id).expect("the session is there");
        assert_eq!(session.model.as_deref(), Some("openai/gpt"));
        assert_eq!(session.effort.as_deref(), Some("high"));
        assert_eq!(session.messages.len(), 1);
    }
}

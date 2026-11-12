//! The canonical conversation record.
//!
//! One store holds the conversations, their transcripts, the tasks and the
//! run bindings. Both engines write here: the OpenCode path and the Rig path
//! record the same conversation, the same task and the same run id, so a
//! transcript is never split across two histories.
//!
//! An engine adapter never owns persistence. It reads the history it needs
//! from this store and writes what it did back into it.

use serde::{Deserialize, Serialize};
use xeloxy_core::{now_ms, EngineChoice};

/// A conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    /// Stable id, e.g. `cnv_...`.
    pub id: String,
    /// What the conversation is called.
    pub title: String,
    /// The folder the conversation works in.
    pub workspace: String,
    /// The model chosen for this conversation, when one was chosen.
    #[serde(default)]
    pub model: Option<String>,
    /// The reasoning effort chosen for this conversation.
    #[serde(default)]
    pub effort: Option<String>,
    /// The engine this conversation runs on.
    #[serde(default)]
    pub engine: EngineChoice,
    /// Whether the person pinned this conversation to the top of the list.
    ///
    /// A pin is a display order, not a fact about the work, so it never
    /// touches `updated_at_ms`.
    #[serde(default)]
    pub pinned: bool,
    /// What the person has typed but not sent.
    ///
    /// A draft belongs to the conversation it was written in, so switching
    /// away and back finds it again. It is not activity: it never touches
    /// `updated_at_ms`.
    #[serde(default)]
    pub draft: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

impl Conversation {
    /// Start a conversation.
    ///
    /// An empty title falls back to the workspace name, so a conversation is
    /// never nameless.
    pub fn new(
        title: &str,
        workspace: &str,
        model: Option<String>,
        effort: Option<String>,
        engine: EngineChoice,
    ) -> Self {
        let now = now_ms();
        let title = if title.trim().is_empty() {
            workspace_name(workspace)
        } else {
            title.trim().to_string()
        };
        Self {
            id: format!("cnv_{}", uuid::Uuid::new_v4().simple()),
            title,
            workspace: workspace.to_string(),
            model,
            effort,
            engine,
            pinned: false,
            draft: String::new(),
            created_at_ms: now,
            updated_at_ms: now,
        }
    }
}

/// One message in a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationMessage {
    /// `user`, `assistant` or `system`.
    pub role: String,
    pub content: String,
    pub at_ms: u64,
}

/// The binding between an engine run and XELOXY's own records.
///
/// The run id is the engine's own identifier. The binding is what lets a
/// transcript, a task and an engine run be found from each other after a
/// restart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunBinding {
    /// The engine's run id.
    pub run_id: String,
    /// The XELOXY task the run belongs to.
    #[serde(default)]
    pub task_id: Option<String>,
    /// The XELOXY conversation the run belongs to.
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// The engine that produced the run.
    pub engine: String,
    /// The provider the run used.
    #[serde(default)]
    pub provider: Option<String>,
    /// The model the run used.
    #[serde(default)]
    pub model: Option<String>,
    /// The reasoning effort the run used.
    #[serde(default)]
    pub effort: Option<String>,
    /// The engine's own session or run id, kept as adapter metadata.
    ///
    /// XELOXY owns the conversation; this field only says which engine
    /// session served it, so a run can be traced back to the engine that
    /// produced it.
    #[serde(default)]
    pub engine_session: Option<String>,
    pub started_at_ms: u64,
}

/// The name of a folder, used as a title when the user gave none.
pub fn workspace_name(workspace: &str) -> String {
    std::path::Path::new(workspace)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "New conversation".to_string())
}

/// A path a person can read.
///
/// Windows canonicalises to the extended-length form, which starts with
/// `\\?\`. That prefix is noise in a path shown in a picker.
pub fn plain_path(path: &str) -> String {
    path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_never_nameless() {
        let conversation =
            Conversation::new("  ", "C:\\work\\parser", None, None, EngineChoice::Auto);
        assert_eq!(conversation.title, "parser");
        assert!(conversation.id.starts_with("cnv_"));
    }

    #[test]
    fn a_conversation_keeps_the_engine_it_was_started_with() {
        let conversation = Conversation::new(
            "Talk",
            "C:\\work",
            Some("nvidia-nim/m".into()),
            Some("high".into()),
            EngineChoice::Rig,
        );
        assert_eq!(conversation.engine, EngineChoice::Rig);
        assert_eq!(conversation.effort.as_deref(), Some("high"));
    }

    #[test]
    fn a_windows_path_is_shown_without_the_extended_prefix() {
        assert_eq!(plain_path(r"\\?\E:\work"), r"E:\work");
        assert_eq!(plain_path(r"E:\work"), r"E:\work");
    }
}

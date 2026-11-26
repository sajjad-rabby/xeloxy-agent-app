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

use crate::automation::RunStatus;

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
    /// Where the message sits in the transcript.
    ///
    /// The sequence is what makes the order a fact rather than a guess: two
    /// messages written in the same millisecond still have an order, and an
    /// older transcript read back from the store is numbered on the way out.
    #[serde(default)]
    pub seq: u64,
    /// `user`, `assistant` or `system`.
    pub role: String,
    /// The message as flat text, for the interface and for older readers.
    pub content: String,
    /// The message as the parts it was made of.
    ///
    /// An empty list is an older message that was stored before parts
    /// existed; [`ConversationMessage::parts`] treats its `content` as one
    /// text part, so a reader never has to special-case it.
    #[serde(default)]
    pub parts: Vec<MessagePart>,
    pub at_ms: u64,
}

impl ConversationMessage {
    /// The message as parts, with a legacy message read as one text part.
    pub fn parts(&self) -> Vec<MessagePart> {
        if self.parts.is_empty() {
            vec![MessagePart::Text {
                text: self.content.clone(),
            }]
        } else {
            self.parts.clone()
        }
    }

    /// The text a model reads for this message.
    ///
    /// Tool calls and results are execution detail, not conversation: they
    /// are kept in the record but they are not replayed as prose.
    pub fn model_text(&self) -> String {
        let mut text = String::new();
        for part in self.parts() {
            match part {
                MessagePart::Text { text: body } | MessagePart::Notice { text: body } => {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&body);
                }
                MessagePart::Attachment { name, .. } => {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&format!("[attached: {name}]"));
                }
                MessagePart::ToolCall { .. }
                | MessagePart::ToolResult { .. }
                | MessagePart::Reasoning { .. } => {}
            }
        }
        text
    }
}

/// A message waiting to be delivered to a conversation.
///
/// Queue items live in the task store rather than in the interface so a
/// queued or steering message survives a restart. The delivery and status
/// values are stored as stable strings because they are part of the durable
/// on-disk contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedMessage {
    /// Stable queue-item id, e.g. `qmsg_...`.
    pub id: String,
    /// The XELOXY conversation the message belongs to.
    pub conversation_id: String,
    /// The message text.
    pub text: String,
    /// How the message is delivered: `send`, `queue`, or `steer`.
    pub delivery: String,
    /// The run that owns this delivery.
    pub run_id: String,
    /// The model selected for the queued delivery.
    #[serde(default)]
    pub model: Option<String>,
    /// The reasoning effort selected for the queued delivery.
    #[serde(default)]
    pub effort: Option<String>,
    /// The engine selected for the queued delivery.
    #[serde(default)]
    pub engine: Option<String>,
    /// The workspace selected for the queued delivery.
    #[serde(default)]
    pub workspace: Option<String>,
    /// The run that owns a steer request, when the request belongs to one.
    #[serde(default)]
    pub owner_run_id: Option<String>,
    /// Monotonic priority among steer items in the same conversation.
    #[serde(default)]
    pub steer_order: Option<u64>,
    /// When the item was created.
    pub created_at_ms: u64,
    /// Delivery state: `queued`, `sending`, `admitted`, `running`, `unknown`,
    /// `completed`, `failed`, or `cancelled`.
    pub status: String,
    /// Why the item failed or was cancelled.
    #[serde(default)]
    pub reason: Option<String>,
    /// The engine message id observed for the admission.
    #[serde(default)]
    pub admission_message_id: Option<String>,
    /// How many delivery attempts have been made.
    #[serde(default)]
    pub attempts: u64,
    /// When the item was last changed.
    pub updated_at_ms: u64,
}

impl QueuedMessage {
    /// Start a queued message with a stable id and initial delivery state.
    pub fn new(conversation_id: &str, text: &str, delivery: &str, run_id: &str) -> Self {
        let now = now_ms();
        Self {
            id: format!("qmsg_{}", uuid::Uuid::new_v4().simple()),
            conversation_id: conversation_id.to_string(),
            text: text.to_string(),
            delivery: delivery.to_string(),
            run_id: run_id.to_string(),
            model: None,
            effort: None,
            engine: None,
            workspace: None,
            owner_run_id: None,
            steer_order: None,
            created_at_ms: now,
            status: "queued".to_string(),
            reason: None,
            admission_message_id: None,
            attempts: 0,
            updated_at_ms: now,
        }
    }
}

/// One part of a message.
///
/// A transcript holds more than prose: a tool call, its result and an
/// attachment are all things that happened in the conversation. They are
/// kept as parts so the record survives an engine switch without being
/// flattened into text the model would misread as something a person said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MessagePart {
    /// Words.
    Text { text: String },
    /// A tool the engine asked to run.
    ToolCall {
        id: String,
        name: String,
        #[serde(default)]
        arguments: serde_json::Value,
    },
    /// What the tool answered.
    ToolResult {
        id: String,
        output: String,
        #[serde(default)]
        is_error: bool,
    },
    /// A file or a frame that travelled with the message.
    Attachment {
        name: String,
        #[serde(default)]
        mime: String,
        #[serde(default)]
        path: Option<String>,
    },
    /// Something XELOXY said about the conversation itself.
    Notice { text: String },
    /// A reasoning trace the model exposed before its answer.
    ///
    /// Kept as a part so it survives an engine switch, but never replayed to
    /// a model: it is the model's own thinking, not something a person said.
    Reasoning { text: String },
}

/// The engine session that serves a conversation.
///
/// XELOXY owns the conversation; an engine session is how one engine keeps
/// its own context for it. The binding is stored beside the conversation so
/// a follow-up lands in the same engine session, and a session that is gone
/// can be recreated and re-seeded instead of silently starting over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineSession {
    /// The XELOXY conversation.
    pub conversation_id: String,
    /// The engine that owns the session, e.g. `opencode` or `rig`.
    pub engine: String,
    /// The engine's own session id.
    pub session_id: String,
    /// How many of the conversation's messages this session has been given.
    ///
    /// The transcript is append-only, so the messages an engine session has
    /// seen are always a prefix of it. The count says where that prefix
    /// ends: the messages after it are the ones the session has not seen,
    /// which is what happens when another engine served a turn in between.
    #[serde(default)]
    pub synced_messages: u64,
    pub created_at_ms: u64,
    pub last_used_ms: u64,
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
    /// How the run ended.
    ///
    /// Older records were only written after a successful answer, so they
    /// read as succeeded when this field is absent.
    #[serde(default = "legacy_run_status")]
    pub status: RunStatus,
    /// Why a failed run stopped, when it stopped because of an error.
    #[serde(default)]
    pub error: Option<String>,
    /// When the run stopped, when it is no longer running.
    #[serde(default)]
    pub finished_at_ms: Option<u64>,
}

/// The status assumed for a run record written before statuses existed.
fn legacy_run_status() -> RunStatus {
    RunStatus::Succeeded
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

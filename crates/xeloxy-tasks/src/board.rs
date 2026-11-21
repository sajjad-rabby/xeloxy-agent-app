//! The board: a Kanban view over durable cards.
//!
//! A board is a set of columns and a set of cards. A card lives in exactly
//! one column, carries a title, a body, a priority and a list of labels,
//! and remembers when it was created and last touched.
//!
//! Everything is stored in the same embedded transactional database the
//! task store uses, so a card survives a restart and a move is one atomic
//! write rather than two.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

const CARDS: TableDefinition<&str, &[u8]> = TableDefinition::new("board_cards");
const COLUMNS: TableDefinition<&str, &[u8]> = TableDefinition::new("board_columns");
const EVENTS: TableDefinition<&str, &[u8]> = TableDefinition::new("board_events");
const COMMENTS: TableDefinition<&str, &[u8]> = TableDefinition::new("board_comments");

/// The columns a new board starts with.
pub const DEFAULT_COLUMNS: &[(&str, &str)] = &[
    ("backlog", "Backlog"),
    ("progress", "In progress"),
    ("review", "Review"),
    ("done", "Done"),
];

/// How urgent a card is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
    Urgent,
}

impl Priority {
    pub fn as_str(&self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::Normal => "normal",
            Priority::High => "high",
            Priority::Urgent => "urgent",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "low" => Priority::Low,
            "normal" => Priority::Normal,
            "high" => Priority::High,
            "urgent" => Priority::Urgent,
            _ => return None,
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Priority::Low => "Low",
            Priority::Normal => "Normal",
            Priority::High => "High",
            Priority::Urgent => "Urgent",
        }
    }
}

/// One column on the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardColumn {
    /// Stable id, e.g. `backlog`.
    pub id: String,
    /// The name shown on the board.
    pub title: String,
    /// Where the column sits, left to right.
    pub order: u32,
    /// Whether the column accepts new cards.
    #[serde(default = "default_true")]
    pub accepts_cards: bool,
    /// Whether the column holds finished work.
    ///
    /// A card whose dependency is not finished cannot be moved into a
    /// finished column, so the board says what is in the way instead of
    /// letting the order of the columns lie about it.
    #[serde(default)]
    pub finished: bool,
}

fn default_true() -> bool {
    true
}

/// One item on a card's checklist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChecklistItem {
    /// What the item says.
    #[serde(default)]
    pub text: String,
    /// Whether the item is done.
    #[serde(default)]
    pub done: bool,
}

/// One card on the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardCard {
    /// Stable id, e.g. `crd_...`.
    pub id: String,
    /// The headline.
    pub title: String,
    /// The longer description.
    #[serde(default)]
    pub body: String,
    /// The column the card sits in.
    pub column: String,
    /// How urgent it is.
    #[serde(default)]
    pub priority: Priority,
    /// Free-form labels, e.g. `backend`, `urgent`.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Who or what owns the card.
    #[serde(default)]
    pub assignee: Option<String>,
    /// When the card was created, in epoch milliseconds.
    pub created_at: i64,
    /// When the card was last touched, in epoch milliseconds.
    pub updated_at: i64,
    /// When the card is due, in epoch milliseconds.
    #[serde(default)]
    pub due_at: Option<i64>,
    /// Where the card sits among its column, top to bottom.
    #[serde(default)]
    pub order: u32,
    /// The cards this card waits for.
    ///
    /// The ids are card ids. A dependency that is not finished keeps this
    /// card out of a finished column.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// The task this card stands for, when it stands for one.
    ///
    /// The task lives in the task store, so the card can show the state of
    /// the work the engines are actually doing.
    #[serde(default)]
    pub task_id: Option<String>,
    /// The checklist on the card.
    ///
    /// The items are kept with the card, so they come back when the card is
    /// opened.
    #[serde(default)]
    pub checklist: Vec<ChecklistItem>,
}

impl BoardCard {
    /// A new card in the given column.
    pub fn new(title: impl Into<String>, column: impl Into<String>) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Self {
            id: format!("crd_{}", uuid::Uuid::new_v4().simple()),
            title: title.into(),
            body: String::new(),
            column: column.into(),
            priority: Priority::Normal,
            labels: Vec::new(),
            assignee: None,
            created_at: now,
            updated_at: now,
            due_at: None,
            order: 0,
            depends_on: Vec::new(),
            task_id: None,
            checklist: Vec::new(),
        }
    }
}

/// A comment on a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardComment {
    /// Stable id, e.g. `cmt_...`.
    pub id: String,
    /// The card the comment belongs to.
    pub card_id: String,
    /// Who wrote it.
    #[serde(default)]
    pub author: String,
    /// What it says.
    pub body: String,
    /// When it was written, in epoch milliseconds.
    pub at: i64,
}

impl BoardComment {
    /// A new comment on a card.
    pub fn new(
        card_id: impl Into<String>,
        author: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            id: format!("cmt_{}", uuid::Uuid::new_v4().simple()),
            card_id: card_id.into(),
            author: author.into(),
            body: body.into(),
            at: chrono::Utc::now().timestamp_millis(),
        }
    }
}

/// Something that happened to a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardEvent {
    pub card_id: String,
    /// What happened, e.g. `created`, `moved`, `edited`.
    pub action: String,
    /// The column it was in before, when it moved.
    #[serde(default)]
    pub from_column: Option<String>,
    /// The column it is in now.
    #[serde(default)]
    pub to_column: Option<String>,
    pub at: i64,
    #[serde(default)]
    pub detail: Option<String>,
}

/// The durable board.
#[derive(Clone)]
pub struct BoardStore {
    db: Arc<Database>,
    path: PathBuf,
}

impl std::fmt::Debug for BoardStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoardStore")
            .field("path", &self.path)
            .finish()
    }
}

impl BoardStore {
    /// Open (or create) the board at `path`.
    ///
    /// A board that has never been used starts with the default columns,
    /// so the board is usable the moment it is opened.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::Io {
                path: parent.to_path_buf(),
                source: e,
            })?;
        }
        let db = Database::create(&path).map_err(|e| {
            XeloxyError::Config(format!(
                "could not open the board at {}: {e}",
                path.display()
            ))
        })?;

        let write = db.begin_write().map_err(db_error)?;
        {
            write.open_table(CARDS).map_err(db_error)?;
            write.open_table(COLUMNS).map_err(db_error)?;
            write.open_table(EVENTS).map_err(db_error)?;
            write.open_table(COMMENTS).map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;

        let store = Self {
            db: Arc::new(db),
            path,
        };
        store.ensure_default_columns()?;
        Ok(store)
    }

    /// Where the board lives.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Add the default columns when the board has none.
    fn ensure_default_columns(&self) -> Result<()> {
        if !self.columns()?.is_empty() {
            return Ok(());
        }
        for (order, (id, title)) in DEFAULT_COLUMNS.iter().enumerate() {
            self.add_column(BoardColumn {
                id: (*id).to_string(),
                title: (*title).to_string(),
                order: order as u32,
                accepts_cards: true,
                finished: *id == "done",
            })?;
        }
        Ok(())
    }

    // -- columns ---------------------------------------------------------

    /// Every column, left to right.
    pub fn columns(&self) -> Result<Vec<BoardColumn>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(COLUMNS).map_err(db_error)?;
        let mut columns = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let column: BoardColumn = serde_json::from_slice(value.value()).map_err(serde_error)?;
            columns.push(column);
        }
        columns.sort_by_key(|column| column.order);
        Ok(columns)
    }

    /// Insert or replace a column.
    pub fn add_column(&self, column: BoardColumn) -> Result<()> {
        let bytes = serde_json::to_vec(&column).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(COLUMNS)
                .map_err(db_error)?
                .insert(column.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)
    }

    /// Remove a column. The cards in it move to the first remaining column.
    pub fn remove_column(&self, id: &str) -> Result<bool> {
        let remaining: Vec<BoardColumn> = self
            .columns()?
            .into_iter()
            .filter(|column| column.id != id)
            .collect();
        if remaining.len() == self.columns()?.len() {
            return Ok(false);
        }

        let fallback = remaining
            .first()
            .map(|column| column.id.clone())
            .unwrap_or_else(|| "backlog".to_string());

        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(COLUMNS)
                .map_err(db_error)?
                .remove(id)
                .map_err(db_error)?;
            let mut cards = write.open_table(CARDS).map_err(db_error)?;
            let mut moved = Vec::new();
            for entry in cards.iter().map_err(db_error)? {
                let (key, value) = entry.map_err(db_error)?;
                let mut card: BoardCard =
                    serde_json::from_slice(value.value()).map_err(serde_error)?;
                if card.column == id {
                    card.column = fallback.clone();
                    card.updated_at = chrono::Utc::now().timestamp_millis();
                    moved.push((key.value().to_string(), card));
                }
            }
            for (key, card) in moved {
                let bytes = serde_json::to_vec(&card).map_err(serde_error)?;
                cards
                    .insert(key.as_str(), bytes.as_slice())
                    .map_err(db_error)?;
            }
        }
        write.commit().map_err(db_error)?;
        Ok(true)
    }

    // -- cards -----------------------------------------------------------

    /// Every card, in column order and then in card order.
    pub fn cards(&self) -> Result<Vec<BoardCard>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(CARDS).map_err(db_error)?;
        let mut cards = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let card: BoardCard = serde_json::from_slice(value.value()).map_err(serde_error)?;
            cards.push(card);
        }
        cards.sort_by(|a, b| a.order.cmp(&b.order).then(a.created_at.cmp(&b.created_at)));
        Ok(cards)
    }

    /// One card by id.
    pub fn card(&self, id: &str) -> Result<Option<BoardCard>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(CARDS).map_err(db_error)?;
        let Some(value) = table.get(id).map_err(db_error)? else {
            return Ok(None);
        };
        Ok(Some(
            serde_json::from_slice(value.value()).map_err(serde_error)?,
        ))
    }

    /// Insert or replace a card.
    pub fn put_card(&self, card: &BoardCard) -> Result<()> {
        let bytes = serde_json::to_vec(card).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(CARDS)
                .map_err(db_error)?
                .insert(card.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)
    }

    /// Remove a card.
    pub fn remove_card(&self, id: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut table = write.open_table(CARDS).map_err(db_error)?;
            let outcome = table.remove(id).map_err(db_error)?.is_some();
            outcome
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }

    /// The next free position at the bottom of a column.
    pub fn next_order(&self, column: &str) -> Result<u32> {
        let cards = self.cards()?;
        let highest = cards
            .iter()
            .filter(|card| card.column == column)
            .map(|card| card.order)
            .max();
        Ok(highest.map(|value| value + 1).unwrap_or(0))
    }

    // -- events ----------------------------------------------------------

    /// Record something that happened.
    pub fn record(&self, event: BoardEvent) -> Result<()> {
        let bytes = serde_json::to_vec(&event).map_err(serde_error)?;
        // The key sorts by time so the history reads in order.
        let key = format!("{}#{:020}", event.card_id, event.at);
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(EVENTS)
                .map_err(db_error)?
                .insert(key.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)
    }

    /// The history of one card, oldest first.
    pub fn history(&self, card_id: &str) -> Result<Vec<BoardEvent>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(EVENTS).map_err(db_error)?;
        let mut events = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (key, value) = entry.map_err(db_error)?;
            if !key.value().starts_with(&format!("{card_id}#")) {
                continue;
            }
            let event: BoardEvent = serde_json::from_slice(value.value()).map_err(serde_error)?;
            events.push(event);
        }
        events.sort_by_key(|event| event.at);
        Ok(events)
    }

    // -- dependencies ----------------------------------------------------

    /// Whether a column holds finished work.
    ///
    /// A column that is not on the board is not finished, so a card in an
    /// unknown column is never treated as done.
    pub fn column_is_finished(&self, column_id: &str) -> Result<bool> {
        Ok(self
            .columns()?
            .into_iter()
            .find(|column| column.id == column_id)
            .map(|column| column.finished)
            .unwrap_or(false))
    }

    /// The dependencies of a card that are not finished yet.
    ///
    /// The titles are returned, because the person reads the title and not
    /// the id. A dependency that no longer exists is not a blocker.
    pub fn blocking_dependencies(&self, card: &BoardCard) -> Result<Vec<String>> {
        let mut blocking = Vec::new();
        for dependency in &card.depends_on {
            let Some(other) = self.card(dependency)? else {
                continue;
            };
            if !self.column_is_finished(&other.column)? {
                blocking.push(other.title);
            }
        }
        Ok(blocking)
    }

    // -- comments --------------------------------------------------------

    /// The comments on one card, oldest first.
    pub fn comments(&self, card_id: &str) -> Result<Vec<BoardComment>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(COMMENTS).map_err(db_error)?;
        let mut comments = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let comment: BoardComment =
                serde_json::from_slice(value.value()).map_err(serde_error)?;
            if comment.card_id == card_id {
                comments.push(comment);
            }
        }
        comments.sort_by_key(|comment| comment.at);
        Ok(comments)
    }

    /// Add a comment to a card.
    pub fn add_comment(&self, comment: &BoardComment) -> Result<()> {
        let bytes = serde_json::to_vec(comment).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(COMMENTS)
                .map_err(db_error)?
                .insert(comment.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)
    }

    /// Remove a comment.
    pub fn remove_comment(&self, id: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut table = write.open_table(COMMENTS).map_err(db_error)?;
            let outcome = table.remove(id).map_err(db_error)?.is_some();
            outcome
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }
}

fn db_error<E: std::fmt::Display>(error: E) -> XeloxyError {
    XeloxyError::Config(format!("board store error: {error}"))
}

fn serde_error(error: serde_json::Error) -> XeloxyError {
    XeloxyError::Json(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, BoardStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = BoardStore::open(dir.path().join("board.redb")).unwrap();
        (dir, store)
    }

    #[test]
    fn a_new_board_has_the_default_columns() {
        let (_dir, store) = store();
        let columns = store.columns().unwrap();
        assert_eq!(columns.len(), DEFAULT_COLUMNS.len());
        assert_eq!(columns[0].id, "backlog");
        assert_eq!(columns[0].title, "Backlog");
        assert_eq!(columns[3].id, "done");
    }

    #[test]
    fn a_card_is_stored_and_read_back() {
        let (_dir, store) = store();
        let mut card = BoardCard::new("Ship the installer", "progress");
        card.priority = Priority::High;
        card.labels = vec!["release".to_string()];
        store.put_card(&card).unwrap();

        let read = store.card(&card.id).unwrap().unwrap();
        assert_eq!(read.title, "Ship the installer");
        assert_eq!(read.column, "progress");
        assert_eq!(read.priority, Priority::High);
        assert_eq!(read.labels, vec!["release".to_string()]);
    }

    #[test]
    fn cards_survive_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("board.redb");
        {
            let store = BoardStore::open(&path).unwrap();
            store
                .put_card(&BoardCard::new("Durable", "backlog"))
                .unwrap();
        }
        let reopened = BoardStore::open(&path).unwrap();
        assert_eq!(reopened.cards().unwrap().len(), 1);
        assert_eq!(reopened.cards().unwrap()[0].title, "Durable");
    }

    #[test]
    fn a_card_keeps_its_checklist() {
        let (_dir, store) = store();
        let mut card = BoardCard::new("Ship the installer", "progress");
        card.checklist = vec![
            ChecklistItem {
                text: "Hash".to_string(),
                done: true,
            },
            ChecklistItem {
                text: "Throttle".to_string(),
                done: false,
            },
        ];
        store.put_card(&card).unwrap();

        let read = store.card(&card.id).unwrap().unwrap();
        assert_eq!(read.checklist.len(), 2);
        assert_eq!(read.checklist[0].text, "Hash");
        assert!(read.checklist[0].done);
        assert_eq!(read.checklist[1].text, "Throttle");
        assert!(!read.checklist[1].done);
    }

    #[test]
    fn a_card_written_before_the_checklist_still_reads() {
        let mut card = BoardCard::new("Older card", "backlog");
        /* A card written before the checklist existed has no field in its
        stored form. It still reads, with an empty checklist. */
        let mut stored = serde_json::to_value(&card).unwrap();
        stored.as_object_mut().unwrap().remove("checklist");
        card.checklist.clear();
        let read: BoardCard = serde_json::from_value(stored).unwrap();
        assert!(read.checklist.is_empty());
    }

    #[test]
    fn removing_a_column_moves_its_cards_somewhere_valid() {
        let (_dir, store) = store();
        let card = BoardCard::new("Orphan", "review");
        store.put_card(&card).unwrap();

        assert!(store.remove_column("review").unwrap());
        let moved = store.card(&card.id).unwrap().unwrap();
        assert_ne!(moved.column, "review");
        assert!(store
            .columns()
            .unwrap()
            .iter()
            .any(|column| column.id == moved.column));
    }

    #[test]
    fn removing_a_column_that_is_not_there_changes_nothing() {
        let (_dir, store) = store();
        assert!(!store.remove_column("nope").unwrap());
    }

    #[test]
    fn the_next_order_sits_at_the_bottom_of_the_column() {
        let (_dir, store) = store();
        assert_eq!(store.next_order("backlog").unwrap(), 0);
        let mut first = BoardCard::new("First", "backlog");
        first.order = 0;
        store.put_card(&first).unwrap();
        assert_eq!(store.next_order("backlog").unwrap(), 1);
        assert_eq!(store.next_order("done").unwrap(), 0);
    }

    #[test]
    fn the_history_reads_in_order() {
        let (_dir, store) = store();
        let card = BoardCard::new("Tracked", "backlog");
        store.put_card(&card).unwrap();
        for step in 0..3 {
            store
                .record(BoardEvent {
                    card_id: card.id.clone(),
                    action: "edited".to_string(),
                    from_column: None,
                    to_column: None,
                    at: 1_000 + step,
                    detail: Some(format!("step {step}")),
                })
                .unwrap();
        }
        let history = store.history(&card.id).unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].at, 1_000);
        assert_eq!(history[2].at, 1_002);
    }

    #[test]
    fn priorities_round_trip_through_strings() {
        for priority in [
            Priority::Low,
            Priority::Normal,
            Priority::High,
            Priority::Urgent,
        ] {
            assert_eq!(Priority::parse(priority.as_str()), Some(priority));
        }
        assert_eq!(Priority::parse("nonsense"), None);
    }

    #[test]
    fn the_done_column_holds_finished_work() {
        let (_dir, store) = store();
        assert!(store.column_is_finished("done").unwrap());
        assert!(!store.column_is_finished("backlog").unwrap());
        assert!(!store.column_is_finished("nowhere").unwrap());
    }

    #[test]
    fn a_dependency_that_is_not_finished_blocks_the_card() {
        let (_dir, store) = store();
        let first = BoardCard::new("Write the spec", "backlog");
        store.put_card(&first).unwrap();
        let mut second = BoardCard::new("Build it", "progress");
        second.depends_on = vec![first.id.clone()];
        store.put_card(&second).unwrap();

        let blocking = store.blocking_dependencies(&second).unwrap();
        assert_eq!(blocking, vec!["Write the spec".to_string()]);

        let mut finished = first.clone();
        finished.column = "done".to_string();
        store.put_card(&finished).unwrap();
        assert!(store.blocking_dependencies(&second).unwrap().is_empty());
    }

    #[test]
    fn a_dependency_that_is_gone_is_not_a_blocker() {
        let (_dir, store) = store();
        let mut card = BoardCard::new("Build it", "progress");
        card.depends_on = vec!["crd_gone".to_string()];
        store.put_card(&card).unwrap();
        assert!(store.blocking_dependencies(&card).unwrap().is_empty());
    }

    #[test]
    fn a_comment_is_stored_with_its_card_and_reads_in_order() {
        let (_dir, store) = store();
        let card = BoardCard::new("Discussed", "backlog");
        store.put_card(&card).unwrap();

        let mut first = BoardComment::new(&card.id, "Sajjad", "First note");
        first.at = 1_000;
        let mut second = BoardComment::new(&card.id, "XELOXY", "Second note");
        second.at = 2_000;
        store.add_comment(&first).unwrap();
        store.add_comment(&second).unwrap();

        let comments = store.comments(&card.id).unwrap();
        assert_eq!(comments.len(), 2);
        assert_eq!(comments[0].body, "First note");
        assert_eq!(comments[1].author, "XELOXY");
        assert!(store.comments("crd_other").unwrap().is_empty());
    }

    #[test]
    fn a_comment_can_be_removed() {
        let (_dir, store) = store();
        let card = BoardCard::new("Discussed", "backlog");
        store.put_card(&card).unwrap();
        let comment = BoardComment::new(&card.id, "Sajjad", "A note");
        store.add_comment(&comment).unwrap();
        assert!(store.remove_comment(&comment.id).unwrap());
        assert!(!store.remove_comment(&comment.id).unwrap());
        assert!(store.comments(&card.id).unwrap().is_empty());
    }

    #[test]
    fn a_card_carries_the_task_it_stands_for() {
        let (_dir, store) = store();
        let mut card = BoardCard::new("Ship the installer", "progress");
        card.task_id = Some("tsk_123".to_string());
        store.put_card(&card).unwrap();
        let read = store.card(&card.id).unwrap().unwrap();
        assert_eq!(read.task_id.as_deref(), Some("tsk_123"));
    }
}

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
}

fn default_true() -> bool {
    true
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
}

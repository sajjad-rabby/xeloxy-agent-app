//! Error type shared by all XELOXY crates.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum XeloxyError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("io error: {0}")]
    PlainIo(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("provider `{0}` is not connected")]
    ProviderNotConnected(String),

    #[error("no model satisfies task {0:?}")]
    NoModelForTask(crate::types::TaskClass),

    #[error("engine error: {0}")]
    Engine(String),

    #[error("voice error: {0}")]
    Voice(String),

    #[error("memory error: {0}")]
    Memory(String),

    #[error("mcp error: {0}")]
    Mcp(String),

    #[error("migration error: {0}")]
    Migration(String),

    #[error("not found: {0}")]
    NotFound(String),

    /// Something the person typed cannot be accepted as it is.
    ///
    /// The message is written for the person, so it is shown as it is.
    #[error("{0}")]
    InvalidInput(String),

    #[error("unsupported: {0}")]
    Unsupported(String),
}

pub type Result<T> = std::result::Result<T, XeloxyError>;

impl XeloxyError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        XeloxyError::Io {
            path: path.into(),
            source,
        }
    }

    pub fn config(msg: impl Into<String>) -> Self {
        XeloxyError::Config(msg.into())
    }
}

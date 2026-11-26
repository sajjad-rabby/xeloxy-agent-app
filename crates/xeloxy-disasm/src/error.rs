//! Errors raised by the read-only disassembler.

use xeloxy_core::XeloxyError;

/// A disassembly failure that can be shown without exposing internals.
#[derive(Debug, thiserror::Error)]
pub enum DisasmError {
    /// The input was empty.
    #[error("the file is empty")]
    Empty,
    /// The input exceeded the in-memory file limit.
    #[error("the file is too large to disassemble")]
    TooLarge {
        /// The size of the file.
        size: u64,
        /// The largest accepted size.
        limit: u64,
    },
    /// The file is not a PE image.
    #[error("only PE/COFF files can be disassembled")]
    UnsupportedFormat,
    /// The PE image targets an architecture this release does not decode.
    #[error("the PE architecture is not supported")]
    UnsupportedArchitecture,
    /// The PE image is malformed or truncated.
    #[error("the PE file is malformed: {0}")]
    Malformed(String),
}

impl From<DisasmError> for XeloxyError {
    fn from(value: DisasmError) -> Self {
        match &value {
            DisasmError::UnsupportedFormat | DisasmError::UnsupportedArchitecture => {
                XeloxyError::Unsupported(value.to_string())
            }
            _ => XeloxyError::InvalidInput(value.to_string()),
        }
    }
}

//! Read-only PE/COFF disassembly core.
//!
//! The crate inspects bytes that have already been read under XELOXY's
//! workspace permissions. It never writes a file, starts a process, opens a
//! network connection, or executes the binary it is inspecting.

mod decode;
mod error;
mod limits;
mod model;
mod pe;

pub use error::DisasmError;
pub use limits::{MAX_DECODE_BYTES, MAX_DECODE_TIME, MAX_FILE_BYTES, MAX_INSTRUCTIONS};
pub use model::{DisassembleResult, Format, HeaderInfo, Instruction, SectionInfo};

use sha2::{Digest, Sha256};

/// Inspect and decode a PE/COFF image.
///
/// Every response is bounded. When a limit is reached, the valid prefix is
/// returned with `truncated` set and a plain-language reason.
pub fn disassemble(bytes: &[u8]) -> Result<DisassembleResult, DisasmError> {
    if bytes.is_empty() {
        return Err(DisasmError::Empty);
    }
    let size = bytes.len() as u64;
    if size > MAX_FILE_BYTES {
        return Err(DisasmError::TooLarge {
            size,
            limit: MAX_FILE_BYTES,
        });
    }

    let digest = Sha256::digest(bytes);
    let sha256 = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mut budget = limits::DecodeBudget::new();
    let parsed = pe::parse(bytes, &mut budget)?;
    let returned_instructions = parsed.instructions.len();

    Ok(DisassembleResult {
        format: Format::Pe,
        architecture: parsed.architecture,
        file_size: size,
        sha256,
        header: Some(parsed.header),
        instructions: parsed.instructions,
        truncated: parsed.truncated,
        reason: parsed.reason,
        total_instructions: returned_instructions,
        returned_instructions,
    })
}

#[cfg(test)]
mod tests;

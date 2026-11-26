//! The bounded result returned by the local disassembler.

use serde::{Deserialize, Serialize};

/// The object-file format that was recognised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// A Windows PE/COFF image.
    Pe,
    /// A file whose format is not supported by this release.
    Unknown,
}

/// One section from the PE header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionInfo {
    /// The eight-byte PE section name, without its trailing NUL bytes.
    pub name: String,
    /// The section's virtual address, including the image base.
    pub virtual_address: u64,
    /// The size of the section in memory.
    pub virtual_size: u64,
    /// The offset of the section's raw bytes in the file.
    pub raw_offset: u64,
    /// The number of raw bytes available for the section.
    pub raw_size: u64,
    /// Whether the section is marked executable.
    pub executable: bool,
}

/// The useful parts of the PE header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderInfo {
    /// The machine name: `x86` or `x64`.
    pub machine: String,
    /// The entry-point relative virtual address.
    pub entry_point_rva: Option<u64>,
    /// The image base used by the loader.
    pub image_base: Option<u64>,
    /// The section table.
    pub sections: Vec<SectionInfo>,
}

/// One decoded machine instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instruction {
    /// The virtual address of the instruction.
    pub address: u64,
    /// The file offset of the instruction bytes.
    pub offset: u64,
    /// The raw instruction bytes.
    pub bytes: Vec<u8>,
    /// The Intel-syntax mnemonic.
    pub mnemonic: String,
    /// The Intel-syntax operands.
    pub operands: String,
    /// The instruction length in bytes.
    pub size: u16,
}

/// The complete bounded disassembly result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisassembleResult {
    /// The recognised file format.
    pub format: Format,
    /// The decoded architecture.
    pub architecture: String,
    /// The size of the inspected file.
    pub file_size: u64,
    /// The SHA-256 digest of the inspected file.
    pub sha256: String,
    /// The PE header, when the file was a PE image.
    pub header: Option<HeaderInfo>,
    /// The decoded instructions.
    pub instructions: Vec<Instruction>,
    /// Whether a limit or an invalid byte stopped the decode early.
    pub truncated: bool,
    /// A plain-language reason for an early stop.
    pub reason: Option<String>,
    /// The number of instructions known to have been decoded.
    pub total_instructions: usize,
    /// The number of instructions returned in this response.
    pub returned_instructions: usize,
}

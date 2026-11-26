//! Bounded PE/COFF parsing.

use object::endian::LittleEndian as LE;
use object::read::pe::{PeFile32, PeFile64};
use object::read::{FileKind, Object, ObjectSection, SectionFlags};
use object::Architecture;

use crate::decode::decode_region;
use crate::error::DisasmError;
use crate::limits::DecodeBudget;
use crate::model::{HeaderInfo, Instruction, SectionInfo};

/// The parsed PE header and the bounded instruction stream.
pub struct ParsedPe {
    /// The decoded architecture.
    pub architecture: String,
    /// The PE header.
    pub header: HeaderInfo,
    /// The decoded instructions.
    pub instructions: Vec<Instruction>,
    /// Whether decoding stopped early.
    pub truncated: bool,
    /// The reason decoding stopped early.
    pub reason: Option<String>,
}

/// Parse and decode a PE image.
pub fn parse(bytes: &[u8], budget: &mut DecodeBudget) -> Result<ParsedPe, DisasmError> {
    let kind = FileKind::parse(bytes).map_err(|err| {
        if bytes.starts_with(b"MZ") {
            DisasmError::Malformed(err.to_string())
        } else {
            DisasmError::UnsupportedFormat
        }
    })?;

    match kind {
        FileKind::Pe32 => {
            let file =
                PeFile32::parse(bytes).map_err(|err| DisasmError::Malformed(err.to_string()))?;
            parse_pe32(&file, bytes, budget)
        }
        FileKind::Pe64 => {
            let file =
                PeFile64::parse(bytes).map_err(|err| DisasmError::Malformed(err.to_string()))?;
            parse_pe64(&file, bytes, budget)
        }
        _ => Err(DisasmError::UnsupportedFormat),
    }
}

/// Read the common PE fields and decode every executable section.
///
/// PE32 and PE32+ expose the same section model, so the small amount of
/// format-specific parsing is kept in the two call sites above.
macro_rules! parse_object_impl {
    ($file:expr, $bytes:expr, $budget:expr) => {{
        let file = $file;
        let bytes: &[u8] = $bytes;
        let budget: &mut DecodeBudget = $budget;
        let (architecture, bitness) = match file.architecture() {
            Architecture::I386 => ("x86", 32),
            Architecture::X86_64 => ("x64", 64),
            _ => return Err(DisasmError::UnsupportedArchitecture),
        };

        let image_base = file.relative_address_base();
        let entry = file.entry();
        let entry_point_rva = entry.wrapping_sub(image_base);
        let mut sections = Vec::new();
        let mut instructions = Vec::new();
        let mut truncated = false;
        let mut reason = None;

        for section in file.sections() {
            let name = section
                .name()
                .unwrap_or("<unnamed>")
                .trim_end_matches('\0')
                .to_string();
            let section_header = section.pe_section();
            let raw_offset = section_header.pointer_to_raw_data.get(LE) as u64;
            let raw_size = section_header.size_of_raw_data.get(LE) as u64;
            let executable = match section.flags() {
                SectionFlags::Coff { characteristics } => {
                    characteristics.contains(object::pe::IMAGE_SCN_MEM_EXECUTE)
                }
                _ => false,
            };
            let virtual_address = section.address();
            let virtual_size = section.size();

            if raw_size == 0 {
                return Err(DisasmError::Malformed(format!(
                    "section {name} has no raw bytes"
                )));
            }
            if raw_offset
                .checked_add(raw_size)
                .is_none_or(|end| end > bytes.len() as u64)
            {
                return Err(DisasmError::Malformed(format!(
                    "section {name} points beyond the end of the file"
                )));
            }
            let section_bytes = section
                .data()
                .map_err(|err| DisasmError::Malformed(err.to_string()))?;

            sections.push(SectionInfo {
                name,
                virtual_address,
                virtual_size,
                raw_offset,
                raw_size,
                executable,
            });

            if !executable || section_bytes.is_empty() {
                continue;
            }
            let (decoded, stop_reason) =
                decode_region(bitness, section_bytes, virtual_address, raw_offset, budget);
            instructions.extend(decoded);
            if let Some(stop_reason) = stop_reason {
                truncated = true;
                reason = Some(stop_reason);
                break;
            }
        }

        Ok(ParsedPe {
            architecture: architecture.to_string(),
            header: HeaderInfo {
                machine: architecture.to_string(),
                entry_point_rva: Some(entry_point_rva),
                image_base: Some(image_base),
                sections,
            },
            instructions,
            truncated,
            reason,
        })
    }};
}

/// Parse a PE32 image.
fn parse_pe32(
    file: &PeFile32<'_>,
    bytes: &[u8],
    budget: &mut DecodeBudget,
) -> Result<ParsedPe, DisasmError> {
    parse_object_impl!(file, bytes, budget)
}

/// Parse a PE32+ image.
fn parse_pe64(
    file: &PeFile64<'_>,
    bytes: &[u8],
    budget: &mut DecodeBudget,
) -> Result<ParsedPe, DisasmError> {
    parse_object_impl!(file, bytes, budget)
}

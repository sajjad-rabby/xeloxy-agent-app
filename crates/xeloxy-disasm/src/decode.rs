//! x86 and x64 instruction decoding.

use iced_x86::{Decoder, DecoderOptions, Formatter, IntelFormatter};

use crate::limits::{DecodeBudget, MAX_INSTRUCTION_BYTES};
use crate::model::Instruction;

/// Decode one executable region.
///
/// The decoder is iterative and bounded by the shared budget. An invalid
/// instruction stops the region without discarding the valid prefix.
pub fn decode_region(
    bitness: u32,
    bytes: &[u8],
    base_address: u64,
    file_offset: u64,
    budget: &mut DecodeBudget,
) -> (Vec<Instruction>, Option<String>) {
    let mut instructions = Vec::new();
    let mut decoder = Decoder::with_ip(bitness, bytes, base_address, DecoderOptions::NONE);
    let mut formatter = IntelFormatter::new();
    formatter
        .options_mut()
        .set_space_after_operand_separator(true);

    while decoder.position() < bytes.len() {
        if budget.instruction_limit_reached() {
            return (
                instructions,
                Some("the instruction limit was reached".to_string()),
            );
        }
        if budget.byte_limit_reached() {
            return (
                instructions,
                Some("the decode byte limit was reached".to_string()),
            );
        }
        if budget.time_limit_reached() {
            return (
                instructions,
                Some("the decode time limit was reached".to_string()),
            );
        }

        let position = decoder.position();
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            return (
                instructions,
                Some(format!(
                    "an invalid instruction was found at file offset {position}"
                )),
            );
        }
        let length = instruction.len();
        if length == 0 || length > MAX_INSTRUCTION_BYTES {
            return (
                instructions,
                Some(format!(
                    "an instruction longer than {MAX_INSTRUCTION_BYTES} bytes was found at file offset {position}"
                )),
            );
        }
        let end = position.saturating_add(length);
        if end > bytes.len() {
            return (
                instructions,
                Some(format!(
                    "an instruction was truncated at file offset {position}"
                )),
            );
        }

        let mut mnemonic = String::new();
        formatter.format_mnemonic(&instruction, &mut mnemonic);
        let mut operands = String::new();
        formatter.format_all_operands(&instruction, &mut operands);

        instructions.push(Instruction {
            address: instruction.ip(),
            offset: file_offset.saturating_add(position as u64),
            bytes: bytes[position..end].to_vec(),
            mnemonic: mnemonic.trim().to_string(),
            operands: operands.trim().to_string(),
            size: length as u16,
        });
        budget.record(length);
    }

    (instructions, None)
}

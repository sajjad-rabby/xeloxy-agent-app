//! Disassembler unit tests.

use super::*;

const X86: &[u8] = include_bytes!("../fixtures/minimal-x86.exe");
const X64: &[u8] = include_bytes!("../fixtures/minimal-x64.exe");

#[test]
fn a_pe32_image_is_parsed_and_decoded() {
    let result = disassemble(X86).expect("the fixture is a valid PE32 image");
    assert_eq!(result.format, Format::Pe);
    assert_eq!(result.architecture, "x86");
    assert_eq!(result.file_size, X86.len() as u64);
    assert_eq!(result.sha256.len(), 64);
    let header = result.header.expect("the PE header is present");
    assert_eq!(header.machine, "x86");
    assert_eq!(header.entry_point_rva, Some(0x1000));
    assert_eq!(header.image_base, Some(0x0040_0000));
    assert_eq!(header.sections.len(), 1);
    assert_eq!(header.sections[0].name, ".text");
    assert!(header.sections[0].executable);
    assert_eq!(result.instructions[0].mnemonic, "mov");
    assert_eq!(result.instructions[0].operands, "eax, 2Ah");
    assert_eq!(result.instructions[1].mnemonic, "ret");
}

#[test]
fn a_pe32plus_image_is_parsed_and_decoded() {
    let result = disassemble(X64).expect("the fixture is a valid PE32+ image");
    assert_eq!(result.format, Format::Pe);
    assert_eq!(result.architecture, "x64");
    let header = result.header.expect("the PE header is present");
    assert_eq!(header.machine, "x64");
    assert_eq!(header.entry_point_rva, Some(0x1000));
    assert_eq!(header.image_base, Some(0x0000_0001_4000_0000));
    assert_eq!(result.instructions[0].mnemonic, "mov");
    assert_eq!(result.instructions[0].operands, "rax, 2Ah");
    assert_eq!(result.instructions[1].mnemonic, "ret");
}

#[test]
fn malformed_and_unsupported_files_are_rejected_without_panicking() {
    assert!(matches!(disassemble(&[]), Err(DisasmError::Empty)));
    assert!(matches!(disassemble(b"MZ"), Err(DisasmError::Malformed(_))));
    assert!(matches!(
        disassemble(b"not a portable executable"),
        Err(DisasmError::UnsupportedFormat)
    ));
}

#[test]
fn a_section_that_points_past_the_file_is_rejected() {
    let mut bytes = X86.to_vec();
    let section_header = 0x178usize;
    bytes[section_header + 16..section_header + 20].copy_from_slice(&0x0010_0000u32.to_le_bytes());
    assert!(matches!(
        disassemble(&bytes),
        Err(DisasmError::Malformed(_))
    ));
}

#[test]
fn a_zero_sized_section_is_rejected() {
    let mut bytes = X86.to_vec();
    let section_header = 0x178usize;
    bytes[section_header + 16..section_header + 20].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(
        disassemble(&bytes),
        Err(DisasmError::Malformed(_))
    ));
}

#[test]
fn an_invalid_instruction_keeps_the_valid_prefix() {
    let mut budget = limits::DecodeBudget::new();
    let (instructions, reason) =
        decode::decode_region(64, &[0x90, 0x06], 0x1000, 0x200, &mut budget);
    assert_eq!(instructions.len(), 1);
    assert_eq!(instructions[0].mnemonic, "nop");
    assert!(reason.unwrap().contains("invalid instruction"));
}

#[test]
fn the_instruction_limit_returns_a_partial_result() {
    let bytes = vec![0x90; MAX_INSTRUCTIONS + 32];
    let mut budget = limits::DecodeBudget::new();
    let (instructions, reason) = decode::decode_region(64, &bytes, 0x1000, 0, &mut budget);
    assert_eq!(instructions.len(), MAX_INSTRUCTIONS);
    assert!(reason.unwrap().contains("instruction limit"));
}

#[test]
fn a_file_above_the_memory_limit_is_rejected() {
    let bytes = vec![0u8; MAX_FILE_BYTES as usize + 1];
    assert!(matches!(
        disassemble(&bytes),
        Err(DisasmError::TooLarge { .. })
    ));
}

#[test]
fn arbitrary_bytes_never_panic() {
    let mut seed = 0x4d59_5df4_d0f3_3173u64;
    for length in 0..4096 {
        let mut bytes = Vec::with_capacity(length);
        for _ in 0..length {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            bytes.push(seed as u8);
        }
        let _ = disassemble(&bytes);
    }
}

//! The hard limits applied to every local disassembly request.

use std::time::{Duration, Instant};

/// The largest file that may be read into memory for disassembly.
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// The largest number of instructions returned in one response.
pub const MAX_INSTRUCTIONS: usize = 50_000;

/// The largest number of bytes decoded in one response.
pub const MAX_DECODE_BYTES: u64 = 16 * 1024 * 1024;

/// The largest number of raw bytes retained for one instruction.
pub const MAX_INSTRUCTION_BYTES: usize = 16;

/// The longest a decode may run before a partial result is returned.
pub const MAX_DECODE_TIME: Duration = Duration::from_secs(5);

/// The shared counters and deadline used by the decode loop.
#[derive(Debug)]
pub struct DecodeBudget {
    started: Instant,
    decoded_bytes: u64,
    instructions: usize,
}

impl DecodeBudget {
    /// Start a new bounded decode.
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            decoded_bytes: 0,
            instructions: 0,
        }
    }

    /// Whether the instruction-count limit has been reached.
    pub fn instruction_limit_reached(&self) -> bool {
        self.instructions >= MAX_INSTRUCTIONS
    }

    /// Whether the decoded-byte limit has been reached.
    pub fn byte_limit_reached(&self) -> bool {
        self.decoded_bytes >= MAX_DECODE_BYTES
    }

    /// Whether the wall-clock limit has been reached.
    pub fn time_limit_reached(&self) -> bool {
        self.started.elapsed() >= MAX_DECODE_TIME
    }

    /// Record one decoded instruction and its bytes.
    pub fn record(&mut self, bytes: usize) {
        self.instructions += 1;
        self.decoded_bytes = self.decoded_bytes.saturating_add(bytes as u64);
    }
}

impl Default for DecodeBudget {
    fn default() -> Self {
        Self::new()
    }
}

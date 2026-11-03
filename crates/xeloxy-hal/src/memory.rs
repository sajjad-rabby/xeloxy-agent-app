//! Physical memory discovery through `sysinfo`.

use serde::{Deserialize, Serialize};
use sysinfo::System;

/// Amount of RAM installed in the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryInfo {
    /// Installed RAM in bytes.
    pub total_bytes: u64,
    /// RAM that is currently available to applications, in bytes.
    pub available_bytes: u64,
}

/// Inspect the memory of the host.
pub fn detect_memory() -> MemoryInfo {
    let mut system = System::new();
    system.refresh_memory();

    MemoryInfo {
        total_bytes: system.total_memory(),
        available_bytes: system.available_memory(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_never_reports_more_available_than_installed() {
        let memory = detect_memory();
        assert!(memory.available_bytes <= memory.total_bytes);
    }
}

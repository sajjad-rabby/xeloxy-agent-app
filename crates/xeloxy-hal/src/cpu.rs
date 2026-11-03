//! CPU discovery through `sysinfo`.

use serde::{Deserialize, Serialize};
use sysinfo::System;

/// Description of the host processor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuInfo {
    /// Marketing name of the processor.
    pub brand: String,
    /// Number of physical cores.
    pub physical_cores: usize,
    /// Number of logical processors (threads).
    pub logical_cores: usize,
    /// Highest observed clock speed in MHz.
    pub max_clock_mhz: u32,
}

/// Inspect the host processor.
///
/// `sysinfo` is the single source of truth; when it cannot describe the CPU the
/// function degrades to the values that can still be derived reliably.
pub fn detect_cpu() -> CpuInfo {
    let mut system = System::new();
    system.refresh_cpu_all();

    let logical_cores = {
        let detected = system.cpus().len();
        if detected > 0 {
            detected
        } else {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
        }
    };

    let brand = system
        .cpus()
        .first()
        .map(|cpu| {
            let brand = cpu.brand().trim();
            if brand.is_empty() {
                cpu.name().trim().to_string()
            } else {
                brand.to_string()
            }
        })
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let physical_cores = system
        .physical_core_count()
        .filter(|count| *count > 0)
        .unwrap_or(logical_cores);

    let max_clock_mhz = system
        .cpus()
        .iter()
        .map(|cpu| cpu.frequency())
        .max()
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;

    CpuInfo {
        brand,
        physical_cores,
        logical_cores,
        max_clock_mhz,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_never_reports_zero_cores() {
        let cpu = detect_cpu();
        assert!(
            cpu.logical_cores >= 1,
            "logical core count must be at least one"
        );
        assert!(
            cpu.physical_cores >= 1,
            "physical core count must be at least one"
        );
        assert!(!cpu.brand.is_empty());
    }
}

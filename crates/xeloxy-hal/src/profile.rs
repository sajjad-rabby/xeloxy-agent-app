//! Hardware profile assembly and budget selection.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use xeloxy_core::GpuBackend;

use crate::cpu::{detect_cpu, CpuInfo};
use crate::gpu::{
    detect_gpus_detailed, is_arc_a380, is_discrete_accelerator, vulkan_available, GpuInfo,
    GpuVendor,
};
use crate::memory::{detect_memory, MemoryInfo};

/// VRAM reserved for the avatar renderer, in megabytes.
pub const AVATAR_VRAM_MB: u32 = 950;

/// Smallest VRAM reservation, in megabytes.
pub const MIN_RESERVED_MB: u32 = 256;

/// Largest VRAM budget that local models may claim, in megabytes.
pub const MAX_LOCAL_MODEL_VRAM_MB: u32 = 16_384;

/// NVIDIA cards need at least 8 GiB before local models are worth loading.
const MIN_NVIDIA_VRAM_MB: u32 = 8_192;

/// VRAM the NVIDIA rule keeps free for the driver and the OS.
const NVIDIA_HEADROOM_MB: u32 = 1_200;

/// Safety margin kept free on every other accelerator.
const GENERIC_HEADROOM_MB: u32 = 200;

/// A complete description of the machine XELOXY runs on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareProfile {
    /// Operating system identifier, e.g. `windows`.
    pub os: String,
    /// Processor description.
    pub cpu: CpuInfo,
    /// Memory description.
    pub memory: MemoryInfo,
    /// Every display adapter that was detected.
    pub gpus: Vec<GpuInfo>,
    /// The adapter that will carry the compute work.
    pub primary_gpu: Option<GpuInfo>,
    /// Compute backend selected for the primary adapter.
    pub backend: GpuBackend,
    /// Total VRAM the runtime may use, in megabytes.
    pub vram_budget_mb: u32,
    /// VRAM reserved for the avatar renderer, in megabytes.
    pub avatar_vram_budget_mb: u32,
    /// VRAM reserved for local language models, in megabytes.
    pub local_model_vram_budget_mb: u32,
    /// Worker threads the runtime may use.
    pub worker_threads: usize,
    /// Human readable remarks about the detection and the decisions taken.
    pub notes: Vec<String>,
}

/// Inspect the machine and build a profile from it.
pub fn detect() -> HardwareProfile {
    let cpu = detect_cpu();
    let memory = detect_memory();
    let (gpus, mut notes) = detect_gpus_detailed();
    notes.push(vulkan_note());
    HardwareProfile::from_parts_with_notes(cpu, memory, gpus, notes)
}

/// The profile of this machine, detected once and then reused.
///
/// Detection spawns a PowerShell process, so callers that need the profile
/// repeatedly should use this accessor instead of [`detect`].
pub fn cached_profile() -> &'static HardwareProfile {
    static PROFILE: Lazy<HardwareProfile> = Lazy::new(detect);
    &PROFILE
}

/// Note about the Vulkan runtime of the host.
fn vulkan_note() -> String {
    if cfg!(target_os = "windows") {
        if vulkan_available() {
            "Vulkan runtime detected: vulkan-1.dll is present in System32.".to_string()
        } else {
            "Vulkan runtime not detected: vulkan-1.dll is missing from System32, DX12 may be required."
                .to_string()
        }
    } else {
        "Vulkan runtime probing is implemented for Windows only.".to_string()
    }
}

/// The budgets that were selected for a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Budgets {
    vram_mb: u32,
    avatar_mb: u32,
    local_mb: u32,
    worker_threads: usize,
}

impl HardwareProfile {
    /// Build a profile from already known hardware facts.
    ///
    /// The budgets, the primary adapter and the backend are derived from the
    /// supplied parts, which makes this the entry point for tests and for
    /// callers that already know their hardware.
    pub fn from_parts(cpu: CpuInfo, memory: MemoryInfo, gpus: Vec<GpuInfo>) -> Self {
        Self::from_parts_with_notes(cpu, memory, gpus, Vec::new())
    }

    /// Build a profile from already known hardware facts and extra notes.
    pub fn from_parts_with_notes(
        cpu: CpuInfo,
        memory: MemoryInfo,
        gpus: Vec<GpuInfo>,
        notes: Vec<String>,
    ) -> Self {
        let primary_gpu = select_primary_gpu(&gpus);
        let backend = primary_gpu
            .as_ref()
            .map(|gpu| gpu.backend)
            .unwrap_or(GpuBackend::Cpu);
        let budgets = select_budgets(&cpu, primary_gpu.as_ref());

        let mut notes = notes;
        match primary_gpu.as_ref() {
            Some(gpu) => {
                notes.push(format!(
                    "Primary GPU: {} ({} MiB VRAM, {} backend).",
                    gpu.name,
                    gpu.vram_mb(),
                    gpu.backend.as_str()
                ));
                if gpu.backend == GpuBackend::Vulkan {
                    notes.push(format!(
                        "Vulkan drives {}; DX12 stays available as the fallback backend.",
                        gpu.name
                    ));
                }
                if !is_discrete_accelerator(&gpu.name, gpu.vendor) {
                    notes.push(
                        "Only an integrated GPU was found; local models will run on the CPU."
                            .to_string(),
                    );
                }
            }
            None => notes.push("No GPU detected; local models will run on the CPU.".to_string()),
        }

        HardwareProfile {
            os: std::env::consts::OS.to_string(),
            cpu,
            memory,
            gpus,
            primary_gpu,
            backend,
            vram_budget_mb: budgets.vram_mb,
            avatar_vram_budget_mb: budgets.avatar_mb,
            local_model_vram_budget_mb: budgets.local_mb,
            worker_threads: budgets.worker_threads,
            notes,
        }
    }
}

/// Choose the adapter that carries the compute work.
///
/// Discrete accelerators win over integrated graphics; among equals the card
/// with the most VRAM is preferred.
fn select_primary_gpu(gpus: &[GpuInfo]) -> Option<GpuInfo> {
    let mut best: Option<&GpuInfo> = None;

    for gpu in gpus {
        if !is_discrete_accelerator(&gpu.name, gpu.vendor) {
            continue;
        }
        if best.is_none_or(|current| gpu.vram_bytes > current.vram_bytes) {
            best = Some(gpu);
        }
    }

    if best.is_none() {
        for gpu in gpus {
            if best.is_none_or(|current| gpu.vram_bytes > current.vram_bytes) {
                best = Some(gpu);
            }
        }
    }

    best.cloned()
}

/// Derive the VRAM and thread budgets from the primary adapter.
fn select_budgets(cpu: &CpuInfo, primary: Option<&GpuInfo>) -> Budgets {
    let logical = cpu.logical_cores.max(1);

    let Some(gpu) = primary else {
        return cpu_only_budget(logical);
    };

    if !is_discrete_accelerator(&gpu.name, gpu.vendor) {
        return cpu_only_budget(logical);
    }

    let detected_mb = gpu.vram_mb().max(1);
    let detected_mb = u32::try_from(detected_mb).unwrap_or(u32::MAX);
    let reserved = (detected_mb / 10).max(MIN_RESERVED_MB);

    let budgets = match gpu.vendor {
        GpuVendor::Nvidia if detected_mb >= MIN_NVIDIA_VRAM_MB => Budgets {
            vram_mb: detected_mb,
            avatar_mb: AVATAR_VRAM_MB,
            local_mb: detected_mb
                .saturating_sub(NVIDIA_HEADROOM_MB)
                .min(MAX_LOCAL_MODEL_VRAM_MB),
            worker_threads: logical.min(8),
        },
        GpuVendor::Nvidia => {
            let avatar_mb = AVATAR_VRAM_MB.min(detected_mb / 4);
            Budgets {
                vram_mb: detected_mb,
                avatar_mb,
                local_mb: detected_mb
                    .saturating_sub(reserved)
                    .saturating_sub(avatar_mb)
                    .saturating_sub(GENERIC_HEADROOM_MB),
                worker_threads: logical.min(4),
            }
        }
        GpuVendor::Intel if is_arc_a380(&gpu.name) => Budgets {
            vram_mb: 6_144,
            avatar_mb: 950,
            local_mb: 4_400,
            worker_threads: 4,
        },
        _ => Budgets {
            vram_mb: detected_mb,
            avatar_mb: AVATAR_VRAM_MB,
            local_mb: detected_mb
                .saturating_sub(reserved)
                .saturating_sub(AVATAR_VRAM_MB)
                .saturating_sub(GENERIC_HEADROOM_MB)
                .min(MAX_LOCAL_MODEL_VRAM_MB),
            worker_threads: logical.min(cpu.physical_cores.max(1)),
        },
    };

    Budgets {
        worker_threads: budgets.worker_threads.min(logical).max(1),
        ..budgets
    }
}

/// Budgets used when no usable accelerator is present.
fn cpu_only_budget(logical_cores: usize) -> Budgets {
    Budgets {
        vram_mb: 0,
        avatar_mb: 0,
        local_mb: 0,
        worker_threads: (logical_cores / 2).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu(logical: usize, physical: usize) -> CpuInfo {
        CpuInfo {
            brand: "Test CPU".to_string(),
            physical_cores: physical,
            logical_cores: logical,
            max_clock_mhz: 3600,
        }
    }

    fn memory() -> MemoryInfo {
        MemoryInfo {
            total_bytes: 16 * 1024 * 1024 * 1024,
            available_bytes: 8 * 1024 * 1024 * 1024,
        }
    }

    fn arc_a380() -> GpuInfo {
        GpuInfo {
            name: "Intel(R) Arc(TM) A380 Graphics".to_string(),
            vendor: GpuVendor::Intel,
            vram_bytes: 6 * 1024 * 1024 * 1024,
            backend: GpuBackend::Vulkan,
            driver_version: Some("31.0.101.5186".to_string()),
        }
    }

    fn rtx_4090() -> GpuInfo {
        GpuInfo {
            name: "NVIDIA GeForce RTX 4090".to_string(),
            vendor: GpuVendor::Nvidia,
            vram_bytes: 24 * 1024 * 1024 * 1024,
            backend: GpuBackend::Cuda,
            driver_version: Some("551.23".to_string()),
        }
    }

    #[test]
    fn arc_a380_profile_uses_the_tuned_budgets() {
        let profile = HardwareProfile::from_parts(cpu(12, 6), memory(), vec![arc_a380()]);

        assert_eq!(profile.vram_budget_mb, 6_144);
        assert_eq!(profile.avatar_vram_budget_mb, 950);
        assert_eq!(profile.local_model_vram_budget_mb, 4_400);
        assert_eq!(profile.worker_threads, 4);
        assert_eq!(profile.backend, GpuBackend::Vulkan);
        assert_eq!(
            profile.primary_gpu.as_ref().map(|g| g.name.as_str()),
            Some("Intel(R) Arc(TM) A380 Graphics")
        );
    }

    #[test]
    fn nvidia_24gb_profile_claims_more_for_local_models() {
        let profile = HardwareProfile::from_parts(cpu(16, 8), memory(), vec![rtx_4090()]);

        assert_eq!(profile.vram_budget_mb, 24 * 1024);
        assert_eq!(profile.avatar_vram_budget_mb, 950);
        assert_eq!(profile.local_model_vram_budget_mb, 16_384);
        assert_eq!(profile.worker_threads, 8);
        assert_eq!(profile.backend, GpuBackend::Cuda);
    }

    #[test]
    fn cpu_only_profile_has_no_vram_budget() {
        let profile = HardwareProfile::from_parts(cpu(12, 6), memory(), Vec::new());

        assert_eq!(profile.vram_budget_mb, 0);
        assert_eq!(profile.avatar_vram_budget_mb, 0);
        assert_eq!(profile.local_model_vram_budget_mb, 0);
        assert_eq!(profile.worker_threads, 6);
        assert_eq!(profile.backend, GpuBackend::Cpu);
        assert!(profile.primary_gpu.is_none());
    }

    #[test]
    fn worker_threads_are_clamped_to_the_core_count() {
        let profile = HardwareProfile::from_parts(cpu(2, 1), memory(), vec![arc_a380()]);
        assert_eq!(profile.worker_threads, 2);
        assert!(profile.worker_threads <= profile.cpu.logical_cores);

        let profile = HardwareProfile::from_parts(cpu(0, 0), memory(), vec![arc_a380()]);
        assert_eq!(profile.worker_threads, 1);
        assert!(profile.worker_threads >= 1);
    }

    #[test]
    fn discrete_gpu_wins_over_integrated_graphics() {
        let integrated = GpuInfo {
            name: "AMD Radeon(TM) Graphics".to_string(),
            vendor: GpuVendor::Amd,
            vram_bytes: 512 * 1024 * 1024,
            backend: GpuBackend::Vulkan,
            driver_version: None,
        };
        let profile =
            HardwareProfile::from_parts(cpu(12, 6), memory(), vec![integrated, arc_a380()]);

        assert_eq!(
            profile.primary_gpu.as_ref().map(|g| g.vendor),
            Some(GpuVendor::Intel)
        );
        assert_eq!(profile.vram_budget_mb, 6_144);
    }
}

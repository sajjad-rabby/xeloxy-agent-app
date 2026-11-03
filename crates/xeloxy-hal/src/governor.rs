//! Resource governor.
//!
//! The governor turns a [`HardwareProfile`] into concrete runtime decisions:
//! the environment variables the inference engines need, and the way the VRAM
//! of the primary adapter is split between the avatar renderer, the local
//! models and the safety reserve.

use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use xeloxy_core::GpuBackend;

use crate::gpu::GpuVendor;
use crate::profile::{HardwareProfile, MIN_RESERVED_MB};

/// Serialises the environment mutations, `std::env::set_var` is not reentrant.
static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Lock the environment, recovering from a poisoned lock.
fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// How the VRAM of the primary adapter is divided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VramAllocation {
    /// VRAM claimed by the avatar renderer, in megabytes.
    pub avatar_mb: u32,
    /// VRAM claimed by the local language models, in megabytes.
    pub local_models_mb: u32,
    /// VRAM kept free for the driver and the operating system, in megabytes.
    pub reserved_mb: u32,
    /// Total VRAM the runtime may use, in megabytes.
    pub total_mb: u32,
}

impl VramAllocation {
    /// Sum of every claim, in megabytes.
    pub fn used_mb(&self) -> u64 {
        u64::from(self.avatar_mb) + u64::from(self.local_models_mb) + u64::from(self.reserved_mb)
    }

    /// True when every claim fits into the total budget.
    pub fn fits(&self) -> bool {
        self.used_mb() <= u64::from(self.total_mb)
    }
}

/// Applies the decisions taken for a [`HardwareProfile`].
#[derive(Debug, Clone)]
pub struct Governor {
    profile: HardwareProfile,
}

impl Governor {
    /// Create a governor for the given profile.
    pub fn new(profile: HardwareProfile) -> Self {
        Self { profile }
    }

    /// The profile this governor was built from.
    pub fn profile(&self) -> &HardwareProfile {
        &self.profile
    }

    /// Set the environment variables the local inference engines read.
    ///
    /// The variables are applied to the current process and returned so that
    /// the caller can log them, forward them to a child process, or show them
    /// in the UI.
    pub fn apply_environment(&self) -> Vec<(String, String)> {
        let mut applied = Vec::new();

        match self.profile.backend {
            GpuBackend::Cuda => {
                set_env("CUDA_VISIBLE_DEVICES", "0", &mut applied);
                set_env("NVIDIA_VISIBLE_DEVICES", "all", &mut applied);
            }
            GpuBackend::Vulkan => {
                let vendor = self
                    .profile
                    .primary_gpu
                    .as_ref()
                    .map(|gpu| gpu.vendor)
                    .unwrap_or(GpuVendor::Other);
                if matches!(vendor, GpuVendor::Intel | GpuVendor::Amd) {
                    set_env("OLLAMA_VULKAN", "1", &mut applied);
                    set_env("GGML_VULKAN_DEVICE", "0", &mut applied);
                    set_env("VULKAN_DEVICE_INDEX", "0", &mut applied);
                }
            }
            GpuBackend::DirectX12 | GpuBackend::Cpu => {}
        }

        let threads = self.profile.worker_threads.max(1).to_string();
        set_env("RAYON_NUM_THREADS", &threads, &mut applied);
        set_env("OMP_NUM_THREADS", &threads, &mut applied);
        set_env("MKL_NUM_THREADS", &threads, &mut applied);

        applied
    }

    /// Split the VRAM budget of the primary adapter between its consumers.
    pub fn vram_allocation(&self) -> VramAllocation {
        let total_mb = self.profile.vram_budget_mb;
        let reserved_mb = if total_mb == 0 {
            0
        } else {
            (total_mb / 10).max(MIN_RESERVED_MB)
        };

        VramAllocation {
            avatar_mb: self.profile.avatar_vram_budget_mb,
            local_models_mb: self.profile.local_model_vram_budget_mb,
            reserved_mb,
            total_mb,
        }
    }
}

/// Set an environment variable and record it.
fn set_env(key: &str, value: &str, applied: &mut Vec<(String, String)>) {
    let _guard = env_lock();
    std::env::set_var(key, value);
    applied.push((key.to_string(), value.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::CpuInfo;
    use crate::gpu::{GpuInfo, GpuVendor};
    use crate::memory::MemoryInfo;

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
            driver_version: None,
        }
    }

    fn rtx_4090() -> GpuInfo {
        GpuInfo {
            name: "NVIDIA GeForce RTX 4090".to_string(),
            vendor: GpuVendor::Nvidia,
            vram_bytes: 24 * 1024 * 1024 * 1024,
            backend: GpuBackend::Cuda,
            driver_version: None,
        }
    }

    #[test]
    fn intel_profile_enables_the_vulkan_path() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
        ));
        let applied = governor.apply_environment();

        assert!(applied
            .iter()
            .any(|(key, value)| key == "OLLAMA_VULKAN" && value == "1"));
        assert!(applied
            .iter()
            .any(|(key, value)| key == "GGML_VULKAN_DEVICE" && value == "0"));
        assert!(applied
            .iter()
            .any(|(key, value)| key == "VULKAN_DEVICE_INDEX" && value == "0"));
        assert!(!applied.iter().any(|(key, _)| key == "CUDA_VISIBLE_DEVICES"));
    }

    #[test]
    fn nvidia_profile_enables_the_cuda_path() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(16, 8),
            memory(),
            vec![rtx_4090()],
        ));
        let applied = governor.apply_environment();

        assert!(applied
            .iter()
            .any(|(key, value)| key == "CUDA_VISIBLE_DEVICES" && value == "0"));
        assert!(applied
            .iter()
            .any(|(key, value)| key == "NVIDIA_VISIBLE_DEVICES" && value == "all"));
        assert!(!applied.iter().any(|(key, _)| key == "OLLAMA_VULKAN"));
    }

    #[test]
    fn thread_count_is_exported_to_every_engine() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
        ));
        let applied = governor.apply_environment();

        for key in ["RAYON_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS"] {
            let value = applied
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone());
            assert_eq!(
                value.as_deref(),
                Some("4"),
                "{key} must carry the worker thread count"
            );
        }
    }

    #[test]
    fn arc_a380_allocation_fits_into_the_budget() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
        ));
        let allocation = governor.vram_allocation();

        assert_eq!(allocation.total_mb, 6_144);
        assert_eq!(allocation.avatar_mb, 950);
        assert_eq!(allocation.local_models_mb, 4_400);
        assert_eq!(allocation.reserved_mb, 614);
        assert!(allocation.fits());
    }

    #[test]
    fn allocation_that_exceeds_the_budget_does_not_fit() {
        let allocation = VramAllocation {
            avatar_mb: 950,
            local_models_mb: 4_400,
            reserved_mb: 1_000,
            total_mb: 6_000,
        };

        assert!(!allocation.fits());
        assert_eq!(allocation.used_mb(), 6_350);
    }

    #[test]
    fn allocation_that_matches_the_budget_fits() {
        let allocation = VramAllocation {
            avatar_mb: 950,
            local_models_mb: 4_400,
            reserved_mb: 614,
            total_mb: 6_144,
        };

        assert!(allocation.fits());
    }

    #[test]
    fn cpu_only_profile_reserves_nothing() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            Vec::new(),
        ));
        let allocation = governor.vram_allocation();

        assert_eq!(allocation.total_mb, 0);
        assert_eq!(allocation.reserved_mb, 0);
        assert!(allocation.fits());
    }
}

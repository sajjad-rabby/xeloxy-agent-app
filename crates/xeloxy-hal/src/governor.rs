//! Resource governor.
//!
//! The governor turns a [`HardwareProfile`] into concrete runtime decisions:
//! the environment variables the inference engines need, and the way the VRAM
//! of the primary adapter is split between the avatar renderer, the local
//! models and the safety reserve.
//!
//! The environment variables are the ones the current runtimes read. Ollama
//! selects its Vulkan device with `GGML_VK_VISIBLE_DEVICES` and turns Vulkan
//! off with `OLLAMA_VULKAN=0`; it enables Vulkan by itself when the loader is
//! installed. Variables that no runtime reads are not set, because a stale
//! name is worse than no name at all.

use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use xeloxy_core::GpuBackend;

use crate::backend::InferenceBackend;
use crate::gpu::GpuVendor;
use crate::ollama::vulkan_device_index;
use crate::profile::{HardwareProfile, PerformanceTier};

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

    /// The environment variables the runtime should run with.
    ///
    /// The plan is computed without touching the process, so the interface
    /// can show what would happen before anything is applied.
    pub fn environment_plan(&self) -> Vec<(String, String)> {
        let mut planned = Vec::new();

        match self.profile.backend {
            GpuBackend::Cuda => {
                planned.push(("CUDA_VISIBLE_DEVICES".to_string(), "0".to_string()));
                planned.push(("NVIDIA_VISIBLE_DEVICES".to_string(), "all".to_string()));
            }
            GpuBackend::Vulkan => {
                if self.vulkan_is_usable() {
                    // Ollama enables Vulkan by itself when the loader is
                    // installed, so the variable is only set to turn it off.
                    if let Some(index) = self.vulkan_device_index() {
                        planned.push(("GGML_VK_VISIBLE_DEVICES".to_string(), index.to_string()));
                    }
                } else {
                    planned.push(("OLLAMA_VULKAN".to_string(), "0".to_string()));
                }
            }
            GpuBackend::DirectX12 | GpuBackend::Cpu => {
                if self.profile.tier == PerformanceTier::CpuOnly {
                    planned.push(("OLLAMA_VULKAN".to_string(), "0".to_string()));
                }
            }
        }

        if self.profile.backend == GpuBackend::Cpu
            && self.profile.primary_gpu.is_none()
            && self.profile.tier == PerformanceTier::CpuOnly
        {
            planned.push(("OLLAMA_VULKAN".to_string(), "0".to_string()));
        }

        let pools = self.profile.thread_pools;
        let inference = pools.inference.max(1).to_string();
        planned.push(("RAYON_NUM_THREADS".to_string(), inference.clone()));
        planned.push(("OMP_NUM_THREADS".to_string(), inference.clone()));
        planned.push(("MKL_NUM_THREADS".to_string(), inference));
        planned.push((
            "XELOXY_INTERACTIVE_THREADS".to_string(),
            pools.interactive.max(1).to_string(),
        ));
        planned.push((
            "XELOXY_BACKGROUND_THREADS".to_string(),
            pools.background.max(1).to_string(),
        ));

        planned
    }

    /// Set the environment variables the local inference engines read.
    ///
    /// The variables are applied to the current process and returned so that
    /// the caller can log them, forward them to a child process, or show them
    /// in the UI.
    pub fn apply_environment(&self) -> Vec<(String, String)> {
        let planned = self.environment_plan();
        let mut applied = Vec::with_capacity(planned.len());

        for (key, value) in planned {
            set_env(&key, &value, &mut applied);
        }

        applied
    }

    /// Split the VRAM budget of the primary adapter between its consumers.
    pub fn vram_allocation(&self) -> VramAllocation {
        VramAllocation {
            avatar_mb: self.profile.avatar_vram_budget_mb,
            local_models_mb: self.profile.local_model_vram_budget_mb,
            reserved_mb: self.profile.reserved_vram_mb,
            total_mb: self.profile.vram_budget_mb,
        }
    }

    /// True when the Vulkan path may be used.
    ///
    /// The loader has to be installed and the runtime has to be able to
    /// reach a discrete adapter through it.
    fn vulkan_is_usable(&self) -> bool {
        if self.profile.tier == PerformanceTier::CpuOnly {
            return false;
        }
        if !self
            .profile
            .backend_report
            .graphics_apis
            .contains(&crate::backend::GraphicsApi::Vulkan)
        {
            return false;
        }
        match self.profile.primary_gpu.as_ref().map(|gpu| gpu.vendor) {
            Some(GpuVendor::Intel) | Some(GpuVendor::Amd) => true,
            Some(GpuVendor::Nvidia) => false,
            _ => false,
        }
    }

    /// The Vulkan device index that belongs to the adapter, when it is known.
    ///
    /// The index is read from the device the runtime named when it was
    /// observed. It is never guessed, because the wrong index silently
    /// moves the work to another adapter.
    fn vulkan_device_index(&self) -> Option<u32> {
        let exercised = self.profile.backend_report.exercised_backend.as_ref()?;
        if exercised.backend != InferenceBackend::LlamaCppVulkan {
            return None;
        }
        vulkan_device_index(exercised)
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
    use crate::backend::ExercisedBackend;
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

    fn value_of(applied: &[(String, String)], key: &str) -> Option<String> {
        applied
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    }

    #[test]
    fn the_vulkan_device_is_selected_with_the_variable_ollama_reads() {
        let mut report = crate::backend::detect_backend_report(&[arc_a380()]);
        report.exercised_backend = Some(ExercisedBackend {
            backend: InferenceBackend::LlamaCppVulkan,
            evidence: "test".to_string(),
            reported_total_vram_mb: Some(6_042),
            reported_available_vram_mb: Some(5_325),
            device_name: Some("Vulkan0".to_string()),
        });

        let governor = Governor::new(HardwareProfile::from_parts_with_report(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
            report,
            Vec::new(),
        ));
        let applied = governor.apply_environment();

        assert_eq!(
            value_of(&applied, "GGML_VK_VISIBLE_DEVICES").as_deref(),
            Some("0")
        );
        // Ollama enables Vulkan by itself, so the variable is not forced on.
        assert_eq!(value_of(&applied, "OLLAMA_VULKAN"), None);
        // Variables that no runtime reads are not set.
        assert_eq!(value_of(&applied, "GGML_VULKAN_DEVICE"), None);
        assert_eq!(value_of(&applied, "VULKAN_DEVICE_INDEX"), None);
        assert_eq!(value_of(&applied, "CUDA_VISIBLE_DEVICES"), None);
    }

    #[test]
    fn an_unknown_vulkan_index_is_not_guessed() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
        ));
        let applied = governor.apply_environment();

        assert_eq!(value_of(&applied, "GGML_VK_VISIBLE_DEVICES"), None);
    }

    #[test]
    fn the_cpu_fallback_turns_vulkan_off() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            Vec::new(),
        ));
        let applied = governor.apply_environment();

        assert_eq!(value_of(&applied, "OLLAMA_VULKAN").as_deref(), Some("0"));
    }

    #[test]
    fn nvidia_profile_enables_the_cuda_path() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(16, 8),
            memory(),
            vec![rtx_4090()],
        ));
        let applied = governor.apply_environment();

        assert_eq!(
            value_of(&applied, "CUDA_VISIBLE_DEVICES").as_deref(),
            Some("0")
        );
        assert_eq!(
            value_of(&applied, "NVIDIA_VISIBLE_DEVICES").as_deref(),
            Some("all")
        );
        assert_eq!(value_of(&applied, "OLLAMA_VULKAN"), None);
    }

    #[test]
    fn the_thread_pools_are_exported_separately() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
        ));
        let applied = governor.apply_environment();

        assert_eq!(
            value_of(&applied, "RAYON_NUM_THREADS").as_deref(),
            Some("6")
        );
        assert_eq!(value_of(&applied, "OMP_NUM_THREADS").as_deref(), Some("6"));
        assert_eq!(value_of(&applied, "MKL_NUM_THREADS").as_deref(), Some("6"));
        assert_eq!(
            value_of(&applied, "XELOXY_INTERACTIVE_THREADS").as_deref(),
            Some("2")
        );
        assert_eq!(
            value_of(&applied, "XELOXY_BACKGROUND_THREADS").as_deref(),
            Some("2")
        );
    }

    #[test]
    fn the_allocation_uses_the_measured_headroom() {
        let mut report = crate::backend::detect_backend_report(&[arc_a380()]);
        report.exercised_backend = Some(ExercisedBackend {
            backend: InferenceBackend::LlamaCppVulkan,
            evidence: "test".to_string(),
            reported_total_vram_mb: Some(6_042),
            reported_available_vram_mb: Some(5_325),
            device_name: Some("Vulkan0".to_string()),
        });

        let governor = Governor::new(HardwareProfile::from_parts_with_report(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
            report,
            Vec::new(),
        ));
        let allocation = governor.vram_allocation();

        assert_eq!(allocation.total_mb, 6_042);
        assert_eq!(allocation.avatar_mb, 950);
        assert_eq!(allocation.local_models_mb, 3_771);
        assert_eq!(allocation.reserved_mb, 604);
        assert!(allocation.fits());
        assert!(allocation.used_mb() <= 5_325);
    }

    #[test]
    fn an_allocation_that_exceeds_the_budget_does_not_fit() {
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
    fn an_allocation_that_matches_the_budget_fits() {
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

    #[test]
    fn the_plan_does_not_change_the_process() {
        let governor = Governor::new(HardwareProfile::from_parts(
            cpu(12, 6),
            memory(),
            vec![arc_a380()],
        ));
        let before = std::env::var("XELOXY_BACKGROUND_THREADS").ok();
        let _plan = governor.environment_plan();
        let after = std::env::var("XELOXY_BACKGROUND_THREADS").ok();

        assert_eq!(before, after);
    }
}

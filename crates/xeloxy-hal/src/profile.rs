//! Hardware profile assembly and budget selection.
//!
//! The profile is the honest answer to "what can this machine do". It keeps
//! four things apart that are usually merged into one number:
//!
//! * the adapter that was detected,
//! * the graphics API the driver offers,
//! * the inference backend a runtime would take,
//! * the backend that was actually observed running a model.
//!
//! The budgets are derived from what the driver reported, not from the
//! nominal size of the card. A 6 GB card does not hand 6 GB to an
//! application, and the profile says how much is really there.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use xeloxy_core::GpuBackend;

use crate::backend::{detect_backend_report, BackendReport, GraphicsApi, InferenceBackend};
use crate::cpu::{detect_cpu, CpuInfo};
use crate::gpu::{
    detect_gpus_detailed, is_arc_a380, is_discrete_accelerator, vulkan_available, GpuInfo,
    GpuVendor,
};
use crate::memory::{detect_memory, MemoryInfo};
use crate::ollama::detect_exercised_backend;

/// VRAM requested for the avatar renderer, in megabytes.
///
/// This is the figure the directive asks for. It is a request, not a
/// measurement, and the profile records it as such.
pub const AVATAR_VRAM_MB: u32 = 950;

/// Smallest VRAM reservation, in megabytes.
pub const MIN_RESERVED_MB: u32 = 256;

/// Largest VRAM budget that local models may claim, in megabytes.
pub const MAX_LOCAL_MODEL_VRAM_MB: u32 = 16_384;

/// NVIDIA cards need at least 8 GiB before local models are worth loading.
const MIN_NVIDIA_VRAM_MB: u32 = 8_192;

/// Headroom that is always kept free, whatever the card is.
const MIN_HEADROOM_MB: u32 = 512;

/// Below this much usable VRAM the runtime drops to the reduced tier.
const REDUCED_TIER_VRAM_MB: u32 = 4_096;

/// Cubes the avatar may draw in the full tier.
pub const AVATAR_CUBES_FULL: u32 = 110_000;

/// Cubes the avatar may draw in the reduced tier.
pub const AVATAR_CUBES_REDUCED: u32 = 45_000;

/// How much of the machine the runtime may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceTier {
    /// The adapter can carry the avatar and the local models.
    Full,
    /// The adapter is small or shared; the avatar and the models get less.
    Reduced,
    /// No usable accelerator; everything runs on the CPU.
    CpuOnly,
}

impl PerformanceTier {
    /// Lowercase identifier for the UI and for logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            PerformanceTier::Full => "full",
            PerformanceTier::Reduced => "reduced",
            PerformanceTier::CpuOnly => "cpu-only",
        }
    }

    /// Cubes the avatar may draw in this tier.
    pub fn avatar_cubes(&self) -> u32 {
        match self {
            PerformanceTier::Full => AVATAR_CUBES_FULL,
            PerformanceTier::Reduced => AVATAR_CUBES_REDUCED,
            PerformanceTier::CpuOnly => 0,
        }
    }
}

/// Separate bounded thread pools.
///
/// The interactive pool keeps the interface and the audio path responsive,
/// the inference pool carries the models, and the background pool carries
/// indexing and compilation. They are separate so that a long background job
/// cannot take the interface down with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadPools {
    /// Threads reserved for the interface and the audio path.
    pub interactive: usize,
    /// Threads the inference engines may use.
    pub inference: usize,
    /// Threads for background indexing, compilation and maintenance.
    pub background: usize,
}

impl ThreadPools {
    /// Total number of threads the pools may use together.
    pub fn total(&self) -> usize {
        self.interactive + self.inference + self.background
    }
}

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
    /// Adapter, graphics API, inference backend and exercised backend.
    pub backend_report: BackendReport,
    /// Total VRAM the runtime may use, in megabytes.
    pub vram_budget_mb: u32,
    /// VRAM the driver reported as free, in megabytes.
    pub available_vram_mb: Option<u32>,
    /// VRAM kept free for the driver and the operating system, in megabytes.
    pub reserved_vram_mb: u32,
    /// VRAM reserved for the avatar renderer, in megabytes.
    pub avatar_vram_budget_mb: u32,
    /// VRAM reserved for local language models, in megabytes.
    pub local_model_vram_budget_mb: u32,
    /// Worker threads the runtime may use.
    pub worker_threads: usize,
    /// The separate bounded thread pools.
    pub thread_pools: ThreadPools,
    /// How much of the machine the runtime may take.
    pub tier: PerformanceTier,
    /// Cubes the avatar may draw.
    pub avatar_cube_budget: u32,
    /// Human readable remarks about the detection and the decisions taken.
    pub notes: Vec<String>,
}

/// Inspect the machine and build a profile from it.
pub fn detect() -> HardwareProfile {
    let cpu = detect_cpu();
    let memory = detect_memory();
    let (gpus, mut notes) = detect_gpus_detailed();
    notes.push(vulkan_note());

    let mut backend_report = detect_backend_report(&gpus);
    if let Some(exercised) = detect_exercised_backend() {
        notes.push(format!(
            "Observed backend: {} ({}).",
            exercised.backend.as_str(),
            exercised.evidence
        ));
        backend_report.exercised_backend = Some(exercised);
    } else {
        notes.push(
            "No local runtime was observed doing work, so no backend is reported as exercised."
                .to_string(),
        );
    }

    HardwareProfile::from_parts_with_report(cpu, memory, gpus, backend_report, notes)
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
    total_mb: u32,
    available_mb: Option<u32>,
    reserved_mb: u32,
    avatar_mb: u32,
    local_mb: u32,
    worker_threads: usize,
    thread_pools: ThreadPools,
    tier: PerformanceTier,
}

impl HardwareProfile {
    /// Build a profile from already known hardware facts.
    ///
    /// The budgets, the primary adapter and the backend are derived from the
    /// supplied parts, which makes this the entry point for tests and for
    /// callers that already know their hardware.
    pub fn from_parts(cpu: CpuInfo, memory: MemoryInfo, gpus: Vec<GpuInfo>) -> Self {
        let report = detect_backend_report(&gpus);
        Self::from_parts_with_report(cpu, memory, gpus, report, Vec::new())
    }

    /// Build a profile from already known hardware facts and extra notes.
    pub fn from_parts_with_notes(
        cpu: CpuInfo,
        memory: MemoryInfo,
        gpus: Vec<GpuInfo>,
        notes: Vec<String>,
    ) -> Self {
        let report = detect_backend_report(&gpus);
        Self::from_parts_with_report(cpu, memory, gpus, report, notes)
    }

    /// Build a profile from known hardware facts and a backend report.
    ///
    /// The report carries the measured VRAM figures, so a profile built this
    /// way uses the real numbers instead of the nominal size of the card.
    pub fn from_parts_with_report(
        cpu: CpuInfo,
        memory: MemoryInfo,
        gpus: Vec<GpuInfo>,
        backend_report: BackendReport,
        notes: Vec<String>,
    ) -> Self {
        let primary_gpu = select_primary_gpu(&gpus);
        let backend = primary_gpu
            .as_ref()
            .map(|gpu| gpu.backend)
            .unwrap_or(GpuBackend::Cpu);
        let budgets = select_budgets(&cpu, primary_gpu.as_ref(), &backend_report);

        let mut notes = notes;
        notes.extend(backend_report.notes.clone());
        match primary_gpu.as_ref() {
            Some(gpu) => {
                notes.push(format!(
                    "Primary GPU: {} ({} MiB VRAM, {} backend).",
                    gpu.name,
                    gpu.vram_mb(),
                    gpu.backend.as_str()
                ));
                if !is_discrete_accelerator(&gpu.name, gpu.vendor) {
                    notes.push(
                        "Only an integrated GPU was found; local models will run on the CPU."
                            .to_string(),
                    );
                }
                if is_arc_a380(&gpu.name) {
                    notes.push(
                        "Intel Arc A380 detected: the Vulkan path is the one to use, and the card \
                         reports less VRAM than its nominal size."
                            .to_string(),
                    );
                }
            }
            None => notes.push("No GPU detected; local models will run on the CPU.".to_string()),
        }
        notes.push(format!(
            "Thread pools: {} interactive, {} inference, {} background.",
            budgets.thread_pools.interactive,
            budgets.thread_pools.inference,
            budgets.thread_pools.background
        ));
        notes.push(format!("Performance tier: {}.", budgets.tier.as_str()));

        HardwareProfile {
            os: std::env::consts::OS.to_string(),
            cpu,
            memory,
            gpus,
            primary_gpu,
            backend,
            backend_report,
            vram_budget_mb: budgets.total_mb,
            available_vram_mb: budgets.available_mb,
            reserved_vram_mb: budgets.reserved_mb,
            avatar_vram_budget_mb: budgets.avatar_mb,
            local_model_vram_budget_mb: budgets.local_mb,
            worker_threads: budgets.worker_threads,
            thread_pools: budgets.thread_pools,
            tier: budgets.tier,
            avatar_cube_budget: budgets.tier.avatar_cubes(),
            notes,
        }
    }

    /// The backend that may be reported as the one in use.
    ///
    /// This is the exercised backend when a runtime was observed doing the
    /// work, and the selected backend otherwise.
    pub fn effective_backend(&self) -> InferenceBackend {
        self.backend_report.effective_backend()
    }

    /// True when a model was observed running on the graphics adapter.
    pub fn gpu_was_exercised(&self) -> bool {
        self.backend_report.gpu_was_exercised()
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
///
/// The measured figures win over the nominal ones. When the runtime
/// reported how much VRAM was free, the local models may only claim what
/// was free minus the headroom; the rest is left to the driver, the
/// compositor and the other applications on the machine.
fn select_budgets(cpu: &CpuInfo, primary: Option<&GpuInfo>, report: &BackendReport) -> Budgets {
    let logical = cpu.logical_cores.max(1);
    let physical = cpu.physical_cores.max(1);

    let Some(gpu) = primary else {
        return cpu_only_budget(logical, physical);
    };

    if !is_discrete_accelerator(&gpu.name, gpu.vendor) {
        return cpu_only_budget(logical, physical);
    }

    let nominal_mb = u32::try_from(gpu.vram_mb().max(1)).unwrap_or(u32::MAX);
    let measured = report.exercised_backend.as_ref();
    let total_mb = measured
        .and_then(|exercised| exercised.reported_total_vram_mb)
        .unwrap_or(nominal_mb);
    let available_mb = measured
        .and_then(|exercised| exercised.reported_available_vram_mb)
        .or(Some(total_mb));

    let headroom_mb = match gpu.vendor {
        GpuVendor::Nvidia if total_mb >= MIN_NVIDIA_VRAM_MB => {
            // A large NVIDIA card reserves more for the driver and the
            // display engine than a small one does.
            (total_mb / 8).max(MIN_HEADROOM_MB)
        }
        _ => (total_mb / 10).max(MIN_HEADROOM_MB),
    };

    let usable_mb = available_mb
        .unwrap_or(total_mb)
        .saturating_sub(headroom_mb)
        .min(total_mb);

    let avatar_mb = AVATAR_VRAM_MB.min(usable_mb / 4);
    let local_mb = usable_mb
        .saturating_sub(avatar_mb)
        .min(MAX_LOCAL_MODEL_VRAM_MB);

    let tier = if usable_mb < REDUCED_TIER_VRAM_MB {
        PerformanceTier::Reduced
    } else {
        PerformanceTier::Full
    };

    let thread_pools = split_threads(logical, physical, tier);
    let worker_threads = thread_pools.inference;

    Budgets {
        total_mb,
        available_mb,
        reserved_mb: headroom_mb,
        avatar_mb,
        local_mb,
        worker_threads,
        thread_pools,
        tier,
    }
}

/// Budgets used when no usable accelerator is present.
fn cpu_only_budget(logical_cores: usize, physical_cores: usize) -> Budgets {
    let thread_pools = split_threads(logical_cores, physical_cores, PerformanceTier::CpuOnly);
    Budgets {
        total_mb: 0,
        available_mb: None,
        reserved_mb: 0,
        avatar_mb: 0,
        local_mb: 0,
        worker_threads: thread_pools.inference,
        thread_pools,
        tier: PerformanceTier::CpuOnly,
    }
}

/// Split the machine's threads into three bounded pools.
///
/// The interface and the audio path keep a small pool of their own so that
/// a long inference or a background index cannot make the window stutter.
/// The rest goes to inference, capped at the physical core count when an
/// accelerator is present, because the extra threads of a hyper-threaded
/// core add little to a GPU-bound run.
///
/// The pools never promise more threads together than the machine has. On a
/// machine with fewer threads than pools the background pool gives its
/// thread away first, because its work is the work that can wait.
fn split_threads(logical: usize, physical: usize, tier: PerformanceTier) -> ThreadPools {
    let logical = logical.max(1);

    let mut interactive = 2.min(logical);
    let mut background = (logical / 6).max(1);
    let mut inference = logical.saturating_sub(interactive + background).max(1);

    while interactive + background + inference > logical {
        if background > 0 {
            background -= 1;
        } else if inference > 1 {
            inference -= 1;
        } else if interactive > 1 {
            interactive -= 1;
        } else {
            break;
        }
    }

    if tier != PerformanceTier::CpuOnly {
        inference = inference.min(physical.max(1));
    }

    ThreadPools {
        interactive: interactive.max(1),
        inference: inference.max(1),
        background,
    }
}

/// The graphics API the profile expects to use.
pub fn expected_graphics_api(report: &BackendReport) -> Option<GraphicsApi> {
    match report.effective_backend() {
        InferenceBackend::LlamaCppVulkan => Some(GraphicsApi::Vulkan),
        InferenceBackend::LlamaCppCuda => Some(GraphicsApi::Cuda),
        InferenceBackend::LlamaCppRocm => Some(GraphicsApi::Rocm),
        InferenceBackend::DirectMl => Some(GraphicsApi::DirectX12),
        InferenceBackend::WebGpu => Some(GraphicsApi::DirectX12),
        InferenceBackend::LlamaCpu | InferenceBackend::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::ExercisedBackend;
    use crate::gpu::is_arc_a380;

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

    fn report_with_measurement(
        gpus: &[GpuInfo],
        total_mb: u32,
        available_mb: u32,
    ) -> BackendReport {
        let mut report = detect_backend_report(gpus);
        report.exercised_backend = Some(ExercisedBackend {
            backend: InferenceBackend::LlamaCppVulkan,
            evidence: "test".to_string(),
            reported_total_vram_mb: Some(total_mb),
            reported_available_vram_mb: Some(available_mb),
            device_name: Some("Vulkan0".to_string()),
        });
        report
    }

    #[test]
    fn the_measured_vram_wins_over_the_nominal_size() {
        let gpus = vec![arc_a380()];
        let report = report_with_measurement(&gpus, 6_042, 5_325);
        let profile =
            HardwareProfile::from_parts_with_report(cpu(12, 6), memory(), gpus, report, Vec::new());

        assert_eq!(profile.vram_budget_mb, 6_042);
        assert_eq!(profile.available_vram_mb, Some(5_325));
        assert_eq!(profile.reserved_vram_mb, 604);
        assert_eq!(profile.avatar_vram_budget_mb, 950);
        // 5325 available - 604 headroom - 950 avatar
        assert_eq!(profile.local_model_vram_budget_mb, 3_771);
    }

    #[test]
    fn the_allocation_never_exceeds_the_available_vram() {
        let gpus = vec![arc_a380()];
        let report = report_with_measurement(&gpus, 6_042, 5_325);
        let profile =
            HardwareProfile::from_parts_with_report(cpu(12, 6), memory(), gpus, report, Vec::new());

        let claimed = profile.avatar_vram_budget_mb
            + profile.local_model_vram_budget_mb
            + profile.reserved_vram_mb;
        assert!(claimed <= profile.available_vram_mb.unwrap());
        assert!(claimed <= profile.vram_budget_mb);
    }

    #[test]
    fn without_a_measurement_the_nominal_size_is_used_with_headroom() {
        let profile = HardwareProfile::from_parts(cpu(12, 6), memory(), vec![arc_a380()]);

        assert_eq!(profile.vram_budget_mb, 6_144);
        assert_eq!(profile.reserved_vram_mb, 614);
        assert_eq!(profile.avatar_vram_budget_mb, 950);
        assert_eq!(profile.local_model_vram_budget_mb, 4_580);
    }

    #[test]
    fn a_small_card_drops_to_the_reduced_tier() {
        let mut small = arc_a380();
        small.vram_bytes = 2 * 1024 * 1024 * 1024;
        let profile = HardwareProfile::from_parts(cpu(12, 6), memory(), vec![small]);

        assert_eq!(profile.tier, PerformanceTier::Reduced);
        assert_eq!(profile.avatar_cube_budget, AVATAR_CUBES_REDUCED);
    }

    #[test]
    fn nvidia_24gb_profile_claims_more_for_local_models() {
        let profile = HardwareProfile::from_parts(cpu(16, 8), memory(), vec![rtx_4090()]);

        assert_eq!(profile.vram_budget_mb, 24 * 1024);
        assert_eq!(profile.avatar_vram_budget_mb, 950);
        assert_eq!(profile.local_model_vram_budget_mb, 16_384);
        assert_eq!(profile.backend, GpuBackend::Cuda);
    }

    #[test]
    fn cpu_only_profile_has_no_vram_budget() {
        let profile = HardwareProfile::from_parts(cpu(12, 6), memory(), Vec::new());

        assert_eq!(profile.vram_budget_mb, 0);
        assert_eq!(profile.avatar_vram_budget_mb, 0);
        assert_eq!(profile.local_model_vram_budget_mb, 0);
        assert_eq!(profile.backend, GpuBackend::Cpu);
        assert_eq!(profile.tier, PerformanceTier::CpuOnly);
        assert_eq!(profile.avatar_cube_budget, 0);
        assert!(profile.primary_gpu.is_none());
    }

    #[test]
    fn the_thread_pools_are_separate_and_bounded() {
        let profile = HardwareProfile::from_parts(cpu(12, 6), memory(), vec![arc_a380()]);
        let pools = profile.thread_pools;

        assert_eq!(pools.interactive, 2);
        assert_eq!(pools.background, 2);
        assert_eq!(pools.inference, 6);
        assert!(pools.total() <= 12);
        assert_eq!(profile.worker_threads, pools.inference);
    }

    #[test]
    fn a_small_machine_never_oversubscribes_its_threads() {
        let profile = HardwareProfile::from_parts(cpu(2, 1), memory(), vec![arc_a380()]);
        let pools = profile.thread_pools;

        assert!(pools.interactive >= 1);
        assert!(pools.inference >= 1);
        assert!(pools.total() <= 2);
    }

    #[test]
    fn worker_threads_are_clamped_to_the_core_count() {
        let profile = HardwareProfile::from_parts(cpu(0, 0), memory(), vec![arc_a380()]);
        assert!(profile.worker_threads >= 1);
        assert!(profile.worker_threads <= profile.cpu.logical_cores.max(1));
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

    #[test]
    fn the_arc_a380_is_recognised() {
        assert!(is_arc_a380("Intel(R) Arc(TM) A380 Graphics"));
        assert!(!is_arc_a380("Intel(R) UHD Graphics"));
    }
}

//! Adapter, graphics API, inference backend and exercised backend.
//!
//! These four things are often written down as one, and then reported as
//! one. They are not the same:
//!
//! * the **adapter** is the piece of hardware the driver exposes,
//! * the **graphics API** is the interface the driver offers to programs,
//! * the **inference backend** is the compute path a runtime would take,
//! * the **exercised backend** is the path that was actually observed
//!   running a model.
//!
//! A machine can have an Intel Arc card and still run its models on the CPU
//! because the Vulkan loader is missing. It can have Vulkan and still run on
//! the CPU because the runtime was told to. Only the fourth value is proof,
//! and it is the only one that may be called "GPU accelerated".

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::gpu::{is_discrete_accelerator, GpuInfo, GpuVendor};

/// A graphics interface the machine can offer to a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraphicsApi {
    /// Vulkan, the path Intel Arc and AMD cards use with llama.cpp.
    Vulkan,
    /// Direct3D 12, the Windows fallback for the avatar renderer.
    DirectX12,
    /// CUDA, only present when an NVIDIA driver is installed.
    Cuda,
    /// ROCm / HIP, only present when an AMD ROCm stack is installed.
    Rocm,
    /// OpenGL, present on every Windows desktop.
    OpenGl,
}

impl GraphicsApi {
    /// Lowercase identifier for the UI and for logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            GraphicsApi::Vulkan => "vulkan",
            GraphicsApi::DirectX12 => "dx12",
            GraphicsApi::Cuda => "cuda",
            GraphicsApi::Rocm => "rocm",
            GraphicsApi::OpenGl => "opengl",
        }
    }
}

/// The compute path a local runtime would take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InferenceBackend {
    /// llama.cpp with the Vulkan backend.
    LlamaCppVulkan,
    /// llama.cpp with the CUDA backend.
    LlamaCppCuda,
    /// llama.cpp with the ROCm backend.
    LlamaCppRocm,
    /// llama.cpp on the CPU.
    LlamaCpu,
    /// DirectML, the Windows path for ONNX runtimes.
    DirectMl,
    /// WebGPU inside the browser, used by the avatar renderer.
    WebGpu,
    /// Nothing could be determined.
    Unknown,
}

impl InferenceBackend {
    /// Lowercase identifier for the UI and for logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            InferenceBackend::LlamaCppVulkan => "llamacpp-vulkan",
            InferenceBackend::LlamaCppCuda => "llamacpp-cuda",
            InferenceBackend::LlamaCppRocm => "llamacpp-rocm",
            InferenceBackend::LlamaCpu => "llamacpp-cpu",
            InferenceBackend::DirectMl => "directml",
            InferenceBackend::WebGpu => "webgpu",
            InferenceBackend::Unknown => "unknown",
        }
    }

    /// True when the backend runs on the graphics adapter.
    pub fn is_gpu(&self) -> bool {
        matches!(
            self,
            InferenceBackend::LlamaCppVulkan
                | InferenceBackend::LlamaCppCuda
                | InferenceBackend::LlamaCppRocm
                | InferenceBackend::DirectMl
                | InferenceBackend::WebGpu
        )
    }
}

/// The adapter that was detected on the machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectedAdapter {
    /// Marketing name as reported by the driver.
    pub name: String,
    /// Vendor parsed from the name.
    pub vendor: GpuVendor,
    /// Dedicated video memory in bytes.
    pub vram_bytes: u64,
    /// Driver version, when the driver exposes one.
    pub driver_version: Option<String>,
    /// True for a discrete card, false for integrated graphics.
    pub discrete: bool,
}

/// A backend that was observed running a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExercisedBackend {
    /// The backend that carried the work.
    pub backend: InferenceBackend,
    /// Where the evidence came from, quoted for the report.
    pub evidence: String,
    /// VRAM the runtime reported as the total of the device, in megabytes.
    pub reported_total_vram_mb: Option<u32>,
    /// VRAM the runtime reported as free at the time, in megabytes.
    pub reported_available_vram_mb: Option<u32>,
    /// The device name the runtime used, e.g. `Vulkan0`.
    pub device_name: Option<String>,
}

/// The full picture of what the machine can do and what it really did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackendReport {
    /// The adapter that carries the compute work.
    pub adapter: Option<DetectedAdapter>,
    /// Every graphics interface that was found on the machine.
    pub graphics_apis: Vec<GraphicsApi>,
    /// The compute path a local runtime would take.
    pub inference_backend: InferenceBackend,
    /// The compute path that was actually observed running.
    pub exercised_backend: Option<ExercisedBackend>,
    /// Remarks about the detection and the decisions taken.
    pub notes: Vec<String>,
}

impl BackendReport {
    /// True when a model was observed running on the graphics adapter.
    pub fn gpu_was_exercised(&self) -> bool {
        self.exercised_backend
            .as_ref()
            .map(|exercised| exercised.backend.is_gpu())
            .unwrap_or(false)
    }

    /// The backend that may be reported as the one in use.
    ///
    /// The exercised backend wins. When nothing was observed, the selected
    /// backend is reported as a plan, not as a fact.
    pub fn effective_backend(&self) -> InferenceBackend {
        self.exercised_backend
            .as_ref()
            .map(|exercised| exercised.backend)
            .unwrap_or(self.inference_backend)
    }
}

/// Detect the graphics interfaces the machine offers.
///
/// Every check looks for the runtime library the interface needs, so an
/// interface is only reported when a program could actually load it.
pub fn detect_graphics_apis() -> Vec<GraphicsApi> {
    let mut apis = Vec::new();

    if library_present("vulkan-1.dll") {
        apis.push(GraphicsApi::Vulkan);
    }
    if library_present("d3d12.dll") {
        apis.push(GraphicsApi::DirectX12);
    }
    // The CUDA runtime library only exists when an NVIDIA driver is
    // installed, so an Intel-only machine never reports CUDA.
    if library_present("nvcuda.dll") {
        apis.push(GraphicsApi::Cuda);
    }
    if library_present("amdhip64.dll") {
        apis.push(GraphicsApi::Rocm);
    }
    if library_present("opengl32.dll") {
        apis.push(GraphicsApi::OpenGl);
    }

    apis
}

/// True when a runtime library sits in the Windows system directory.
fn library_present(name: &str) -> bool {
    system32_dir()
        .map(|dir| dir.join(name).is_file())
        .unwrap_or(false)
}

/// The Windows system directory.
fn system32_dir() -> Option<PathBuf> {
    if let Ok(root) = std::env::var("SystemRoot") {
        if !root.trim().is_empty() {
            let candidate = PathBuf::from(root).join("System32");
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    let candidate = PathBuf::from(r"C:\Windows\System32");
    if candidate.is_dir() {
        Some(candidate)
    } else {
        None
    }
}

/// Build the backend report for the detected adapters.
///
/// The exercised backend is left empty on purpose: only a runtime that was
/// seen doing the work may fill it in.
pub fn detect_backend_report(gpus: &[GpuInfo]) -> BackendReport {
    let graphics_apis = detect_graphics_apis();
    let mut notes = Vec::new();

    let adapter = gpus
        .iter()
        .find(|gpu| is_discrete_accelerator(&gpu.name, gpu.vendor))
        .or_else(|| gpus.first())
        .map(|gpu| DetectedAdapter {
            name: gpu.name.clone(),
            vendor: gpu.vendor,
            vram_bytes: gpu.vram_bytes,
            driver_version: gpu.driver_version.clone(),
            discrete: is_discrete_accelerator(&gpu.name, gpu.vendor),
        });

    let inference_backend = match adapter.as_ref() {
        Some(adapter) if !adapter.discrete => {
            notes.push(
                "Only integrated graphics were found; local models will run on the CPU."
                    .to_string(),
            );
            InferenceBackend::LlamaCpu
        }
        Some(adapter) => {
            let backend = select_backend(adapter.vendor, &graphics_apis);
            match backend {
                InferenceBackend::LlamaCppVulkan => notes.push(format!(
                    "Vulkan is available, so {} can run llama.cpp on the Vulkan backend.",
                    adapter.name
                )),
                InferenceBackend::LlamaCppCuda => notes.push(format!(
                    "CUDA is available, so {} can run llama.cpp on the CUDA backend.",
                    adapter.name
                )),
                InferenceBackend::LlamaCppRocm => notes.push(format!(
                    "ROCm is available, so {} can run llama.cpp on the ROCm backend.",
                    adapter.name
                )),
                InferenceBackend::LlamaCpu => notes.push(format!(
                    "No compute backend for {} was found; local models will run on the CPU.",
                    adapter.name
                )),
                other => notes.push(format!("Selected backend: {}.", other.as_str())),
            }
            backend
        }
        None => {
            notes.push(
                "No display adapter was detected; local models will run on the CPU.".to_string(),
            );
            InferenceBackend::LlamaCpu
        }
    };

    if !graphics_apis.contains(&GraphicsApi::Vulkan) {
        notes.push(
            "The Vulkan loader is not installed, so the Vulkan path cannot be used.".to_string(),
        );
    }

    BackendReport {
        adapter,
        graphics_apis,
        inference_backend,
        exercised_backend: None,
        notes,
    }
}

/// Pick the compute backend for a vendor from the interfaces that exist.
fn select_backend(vendor: GpuVendor, apis: &[GraphicsApi]) -> InferenceBackend {
    match vendor {
        GpuVendor::Nvidia if apis.contains(&GraphicsApi::Cuda) => InferenceBackend::LlamaCppCuda,
        GpuVendor::Amd if apis.contains(&GraphicsApi::Rocm) => InferenceBackend::LlamaCppRocm,
        GpuVendor::Intel | GpuVendor::Amd if apis.contains(&GraphicsApi::Vulkan) => {
            InferenceBackend::LlamaCppVulkan
        }
        GpuVendor::Nvidia => InferenceBackend::LlamaCpu,
        _ => InferenceBackend::LlamaCpu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xeloxy_core::GpuBackend;

    fn arc() -> GpuInfo {
        GpuInfo {
            name: "Intel(R) Arc(TM) A380 Graphics".to_string(),
            vendor: GpuVendor::Intel,
            vram_bytes: 6 * 1024 * 1024 * 1024,
            backend: GpuBackend::Vulkan,
            driver_version: Some("32.0.101.9150".to_string()),
        }
    }

    fn integrated() -> GpuInfo {
        GpuInfo {
            name: "AMD Radeon(TM) Graphics".to_string(),
            vendor: GpuVendor::Amd,
            vram_bytes: 512 * 1024 * 1024,
            backend: GpuBackend::Vulkan,
            driver_version: None,
        }
    }

    #[test]
    fn a_discrete_adapter_is_reported_as_discrete() {
        let report = detect_backend_report(&[arc()]);
        let adapter = report.adapter.expect("adapter");

        assert_eq!(adapter.vendor, GpuVendor::Intel);
        assert!(adapter.discrete);
        assert_eq!(adapter.vram_bytes, 6 * 1024 * 1024 * 1024);
    }

    #[test]
    fn integrated_graphics_fall_back_to_the_cpu() {
        let report = detect_backend_report(&[integrated()]);

        assert_eq!(report.inference_backend, InferenceBackend::LlamaCpu);
        assert!(report.notes.iter().any(|note| note.contains("integrated")));
    }

    #[test]
    fn no_adapter_means_cpu_inference() {
        let report = detect_backend_report(&[]);

        assert!(report.adapter.is_none());
        assert_eq!(report.inference_backend, InferenceBackend::LlamaCpu);
    }

    #[test]
    fn the_exercised_backend_is_empty_until_something_is_observed() {
        let report = detect_backend_report(&[arc()]);

        assert!(report.exercised_backend.is_none());
        assert!(!report.gpu_was_exercised());
    }

    #[test]
    fn an_observed_gpu_backend_wins_over_the_selected_one() {
        let mut report = detect_backend_report(&[arc()]);
        report.exercised_backend = Some(ExercisedBackend {
            backend: InferenceBackend::LlamaCppVulkan,
            evidence: "inference compute library=Vulkan".to_string(),
            reported_total_vram_mb: Some(6_047),
            reported_available_vram_mb: Some(5_324),
            device_name: Some("Vulkan0".to_string()),
        });

        assert!(report.gpu_was_exercised());
        assert_eq!(report.effective_backend(), InferenceBackend::LlamaCppVulkan);
    }

    #[test]
    fn an_observed_cpu_backend_overrides_a_gpu_plan() {
        let mut report = detect_backend_report(&[arc()]);
        report.exercised_backend = Some(ExercisedBackend {
            backend: InferenceBackend::LlamaCpu,
            evidence: "ollama ps reported 100% CPU".to_string(),
            reported_total_vram_mb: None,
            reported_available_vram_mb: None,
            device_name: None,
        });

        assert!(!report.gpu_was_exercised());
        assert_eq!(report.effective_backend(), InferenceBackend::LlamaCpu);
    }

    #[test]
    fn cuda_is_only_reported_when_the_library_is_present() {
        let apis = detect_graphics_apis();

        // The check is a file lookup, so the result follows the machine.
        // On an Intel-only machine CUDA must not appear.
        if !library_present("nvcuda.dll") {
            assert!(!apis.contains(&GraphicsApi::Cuda));
        }
    }
}

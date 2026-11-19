//! Hardware abstraction layer for XELOXY.
//!
//! The HAL answers four questions for the rest of the platform:
//!
//! * what hardware is this machine made of ([`detect`]),
//! * which graphics API, inference backend and exercised backend are real
//!   here ([`BackendReport`]),
//! * how should the local inference engines be launched on it
//!   ([`Governor::apply_environment`]),
//! * how may the VRAM of the primary adapter be divided
//!   ([`Governor::vram_allocation`]).
//!
//! The primary optimisation target is an AMD Ryzen 5 5600 with an Intel Arc
//! A380 (6 GiB) and Vulkan support; the same binary also handles NVIDIA cards
//! through CUDA and falls back to CPU inference when no accelerator is usable.
//!
//! The budgets come from what the driver reported, not from the nominal size
//! of the card, and a backend is only called "exercised" when a runtime was
//! observed doing the work.
//!
//! ```
//! use xeloxy_hal::{detect, Governor};
//!
//! let profile = detect();
//! let governor = Governor::new(profile);
//! let allocation = governor.vram_allocation();
//! assert!(allocation.fits());
//! ```

mod backend;
mod cpu;
mod desktop;
mod governor;
mod gpu;
mod memory;
mod ollama;
mod proc;
mod profile;

pub use backend::{
    detect_backend_report, detect_graphics_apis, BackendReport, DetectedAdapter, ExercisedBackend,
    GraphicsApi, InferenceBackend,
};
pub use cpu::{detect_cpu, CpuInfo};
pub use desktop::{
    detect_webview2, parse_reg_query, WebView2Runtime, WEBVIEW2_EVERGREEN_KEY, WEBVIEW2_INSTALL_URL,
};
pub use governor::{Governor, VramAllocation};
pub use gpu::{backend_for, detect_gpus, vendor_from_name, vulkan_available, GpuInfo, GpuVendor};
pub use memory::{detect_memory, MemoryInfo};
pub use ollama::{
    detect_exercised_backend, newest_server_log, parse_inference_compute, parse_ps_output,
    read_loaded_models, InferenceCompute, LoadedModel,
};
pub use profile::{
    cached_profile, detect, expected_graphics_api, HardwareProfile, PerformanceTier, ThreadPools,
    AVATAR_CUBES_FULL, AVATAR_CUBES_REDUCED, AVATAR_VRAM_MB, MAX_LOCAL_MODEL_VRAM_MB,
    MIN_RESERVED_MB,
};

//! Hardware abstraction layer for XELOXY.
//!
//! The HAL answers three questions for the rest of the platform:
//!
//! * what hardware is this machine made of ([`detect`]),
//! * how should the local inference engines be launched on it
//!   ([`Governor::apply_environment`]),
//! * how may the VRAM of the primary adapter be divided
//!   ([`Governor::vram_allocation`]).
//!
//! The primary optimisation target is an AMD Ryzen 5 5600 with an Intel Arc
//! A380 (6 GiB) and Vulkan support; the same binary also handles NVIDIA cards
//! through CUDA and falls back to CPU inference when no accelerator is usable.
//!
//! ```
//! use xeloxy_hal::{detect, Governor};
//!
//! let profile = detect();
//! let governor = Governor::new(profile);
//! let allocation = governor.vram_allocation();
//! assert!(allocation.fits());
//! ```

mod cpu;
mod governor;
mod gpu;
mod memory;
mod profile;

pub use cpu::{detect_cpu, CpuInfo};
pub use governor::{Governor, VramAllocation};
pub use gpu::{backend_for, detect_gpus, vendor_from_name, vulkan_available, GpuInfo, GpuVendor};
pub use memory::{detect_memory, MemoryInfo};
pub use profile::{
    cached_profile, detect, HardwareProfile, AVATAR_VRAM_MB, MAX_LOCAL_MODEL_VRAM_MB,
    MIN_RESERVED_MB,
};

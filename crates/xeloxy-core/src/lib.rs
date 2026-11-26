//! Shared vocabulary, configuration and event plumbing for XELOXY.
//!
//! `xeloxy-core` deliberately has no heavyweight dependencies: every other
//! crate depends on it, so it stays cheap to compile and free of native
//! dependencies.

pub mod clock;
pub mod config;
pub mod error;
pub mod events;
pub mod hardware_gate;
pub mod paths;
pub mod process;
pub mod types;
pub mod util;

pub use clock::{Clock, FixedClock, SystemClock};
pub use config::{AppConfig, EngineChoice, EngineUpdateMode, RoutingMode, VoiceMode};
pub use error::{Result, XeloxyError};
pub use events::{AppEvent, AvatarState, EventBus, QueuedOutcome};
pub use hardware_gate::HardwareGate;
pub use paths::{
    default_profile_root, installed_profile_path, profile_pointer_path, profile_source,
    XeloxyPaths, PROFILE_POINTER,
};
pub use process::HideConsole;
pub use types::{
    api_provider_id, ApiStyle, AudioChunk, ChatMessage, ConnectedProvider, CostTier, Delivery,
    GpuBackend, HealthReport, HealthState, ImagePart, ModelDefinition, ProviderDefinition,
    ProviderKind, RouteDecision, TaskClass, Viseme, VisemeFrame, VoiceProfile, VoiceSelection,
};
pub use util::{clamp01, env_var, format_ms, has_env, mask_key, now_ms, slugify, truncate};

/// Name of the platform, used in banners and the UI header.
pub const PRODUCT_NAME: &str = "XELOXY";

/// Tagline shown under the logo.
pub const PRODUCT_TAGLINE: &str = "Dream • Plan • Execute";

/// Version of the workspace, kept in sync with `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

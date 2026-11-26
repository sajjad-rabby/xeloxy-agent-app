//! Errors raised by the Rig adapter.

use xeloxy_core::XeloxyError;

/// Something went wrong while preparing or running a Rig task.
#[derive(Debug, thiserror::Error)]
pub enum RigError {
    /// The provider cannot be reached through Rig yet.
    #[error("provider `{provider}` uses the `{style}` wire protocol, which the Rig adapter does not support yet")]
    UnsupportedApiStyle { provider: String, style: String },
    /// The provider needs a key and none was found in the vault.
    #[error("provider `{provider}` needs an API key, but the vault holds none")]
    MissingApiKey { provider: String },
    /// The provider definition or model definition is not in the registry.
    #[error("{0}")]
    NotFound(String),
    /// Rig itself reported a failure.
    #[error("rig run failed: {0}")]
    Run(String),
    /// The provider rejected the small readiness request.
    #[error("provider probe failed: {reason}")]
    ProbeFailed { reason: String },
    /// The provider did not answer the small readiness request in time.
    #[error("provider probe timed out after {seconds} seconds")]
    ProbeTimedOut { seconds: u64 },
    /// A tool call was refused by the permission model.
    #[error("tool `{tool}` was refused: {reason}")]
    PermissionDenied { tool: String, reason: String },
    /// The underlying XELOXY service failed.
    #[error(transparent)]
    Xeloxy(#[from] XeloxyError),
}

impl RigError {
    /// Whether the failure was a permission refusal rather than a fault.
    pub fn is_permission_denial(&self) -> bool {
        matches!(self, RigError::PermissionDenied { .. })
    }
}

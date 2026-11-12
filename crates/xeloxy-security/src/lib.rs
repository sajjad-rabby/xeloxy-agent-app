//! Security layer for XELOXY.
//!
//! Everything in this crate is enforced in backend code. The UI can request a
//! capability, but only these modules decide whether the request is granted.
//!
//! * [`vault`] — Windows Credential Manager backed secret store.
//! * [`redact`] — secret redaction for logs, errors and support bundles.
//! * [`permissions`] — least-privilege capability model.
//! * [`fsguard`] — workspace-root filesystem boundary enforcement.
//! * [`exec`] — policy-checked process execution.
//! * [`audit`] — secret-free append-only audit log.
//! * [`injection`] — prompt-injection defenses for untrusted content.

pub mod approval;
pub mod audit;
pub mod exec;
pub mod fsguard;
pub mod injection;
pub mod permissions;
pub mod redact;
pub mod vault;

#[cfg(feature = "test-support")]
pub mod test_support;

pub use approval::{
    AnswerOutcome, ApprovalFuture, ApprovalGate, ApprovalHub, ApprovalPrompt, ApprovalState,
    PendingApproval,
};
pub use audit::{AuditEntry, AuditKind, AuditLog};
pub use exec::{ApprovedCommand, CommandOutcome, CommandPolicy, PolicyViolation};
pub use fsguard::{PathViolation, WorkspaceGuard};
pub use injection::{
    contains_injection, sanitize_markers, scan_injection_patterns, wrap_untrusted,
    InjectionFinding, InjectionKind, UNTRUSTED_CONTENT_SYSTEM,
};
pub use permissions::{
    ApprovalAnswer, ApprovalRequest, Capability, Decision, DecisionReason, PermissionSet,
};
pub use redact::{RedactionRule, Redactor, REDACTED};
pub use vault::{CredentialInfo, CredentialKind, CredentialVault, Secret, VaultError};

/// The security services shared by the rest of XELOXY.
#[derive(Debug, Clone)]
pub struct SecurityContext {
    pub vault: CredentialVault,
    pub redactor: Redactor,
    pub audit: AuditLog,
    pub permissions: PermissionSet,
}

impl SecurityContext {
    /// Build a security context rooted at `data_dir`.
    ///
    /// The credential *names* are indexed next to the audit log, so the
    /// index follows the profile rather than landing on the system drive.
    pub fn new(data_dir: &std::path::Path) -> Self {
        let redactor = Redactor::new();
        let audit = AuditLog::new(data_dir.join("audit").join("audit.jsonl"), redactor.clone());
        Self {
            vault: CredentialVault::with_index_dir(data_dir),
            redactor,
            audit,
            permissions: PermissionSet::default_agent(),
        }
    }

    /// Store a secret in the vault and remember its name.
    pub fn store_secret(
        &self,
        name: &str,
        value: &str,
        kind: CredentialKind,
    ) -> Result<CredentialInfo, VaultError> {
        let info = self.vault.store(name, value, kind)?;
        self.vault.remember_name(name);
        self.redactor.register_labeled(name, value);
        self.audit.record(
            AuditKind::Credential,
            format!("stored credential {name}"),
            None,
            None,
            Some("allow"),
            serde_json::json!({"name": name, "kind": kind.as_str()}),
        );
        Ok(info)
    }

    /// Read a secret from the vault.
    pub fn load_secret(&self, name: &str) -> Result<Secret, VaultError> {
        self.vault.load(name)
    }

    /// Delete a secret from the vault.
    pub fn delete_secret(&self, name: &str) -> Result<bool, VaultError> {
        let removed = self.vault.delete(name)?;
        self.vault.forget_name(name);
        self.audit.record(
            AuditKind::Credential,
            format!("deleted credential {name}"),
            None,
            None,
            Some("allow"),
            serde_json::json!({"name": name, "removed": removed}),
        );
        Ok(removed)
    }

    /// Redact a string for display.
    pub fn redact(&self, text: &str) -> String {
        self.redactor.redact(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_context_redacts_and_audits() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = SecurityContext::new(dir.path());
        ctx.redactor.register_labeled("test", "supersecretvalue123");
        let out = ctx.redact("value=supersecretvalue123");
        assert!(!out.contains("supersecretvalue123"));

        ctx.audit.record(
            AuditKind::Session,
            "context created",
            None,
            None,
            None,
            serde_json::json!({}),
        );
        assert!(ctx.audit.path().exists());
        assert_eq!(ctx.audit.read_all().len(), 1);
    }
}

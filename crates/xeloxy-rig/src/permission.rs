//! Every Rig tool call goes through XELOXY's own permission model.
//!
//! Rig dispatches a tool call through a hook before the tool runs. That hook
//! is the one place where the adapter asks XELOXY whether the call may
//! happen, and it writes the same audit entry the OpenCode path writes. A
//! capability that needs approval and has no approval gate is refused, not
//! allowed: the adapter fails closed.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use rig::agent::hook::{AgentHook, DispatchAction, DispatchEvent, HookContext, StepEventKind};
use rig::effect::EffectKind;
use rig::error::{ErrorKind, ErrorReport};

use xeloxy_security::{
    ApprovalAnswer, ApprovalGate, ApprovalPrompt, ApprovalRequest, AuditKind, AuditLog, Capability,
    Decision, PermissionSet,
};

/// Which XELOXY capability a tool needs.
///
/// A tool that is not in the map needs [`Capability::Connector`], so an
/// unknown tool is never treated as harmless.
#[derive(Debug, Clone, Default)]
pub struct ToolCapabilities {
    map: BTreeMap<String, Capability>,
}

impl ToolCapabilities {
    /// An empty map: every tool is treated as a connector call.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the capability a tool needs.
    pub fn set(&mut self, tool: &str, capability: Capability) {
        self.map.insert(tool.to_string(), capability);
    }

    /// The capability a tool needs.
    pub fn capability_for(&self, tool: &str) -> Capability {
        self.map.get(tool).copied().unwrap_or(Capability::Connector)
    }

    /// Whether a tool is known to the map.
    pub fn knows(&self, tool: &str) -> bool {
        self.map.contains_key(tool)
    }
}

/// The hook that gates every Rig tool call.
pub struct RigPermissionHook {
    permissions: PermissionSet,
    audit: AuditLog,
    actor: Option<String>,
    task_id: Option<String>,
    /// The project the calls belong to.
    ///
    /// An "always" answer is scoped to this project, so the same grant does
    /// not carry over to another folder.
    project: Option<String>,
    capabilities: Arc<ToolCapabilities>,
    gate: Option<Arc<dyn ApprovalGate>>,
    /// The Rig run id, captured the first time the hook sees the run.
    run_id: Arc<Mutex<Option<String>>>,
}

impl RigPermissionHook {
    /// Build the hook.
    pub fn new(
        permissions: PermissionSet,
        audit: AuditLog,
        capabilities: Arc<ToolCapabilities>,
    ) -> Self {
        Self {
            permissions,
            audit,
            actor: None,
            task_id: None,
            project: None,
            capabilities,
            gate: None,
            run_id: Arc::new(Mutex::new(None)),
        }
    }

    /// Name the agent or task the calls belong to.
    pub fn with_actor(mut self, actor: impl Into<String>) -> Self {
        self.actor = Some(actor.into());
        self
    }

    /// Name the XELOXY task the calls belong to.
    pub fn with_task_id(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    /// Name the project the calls belong to.
    pub fn with_project(mut self, project: impl Into<String>) -> Self {
        self.project = Some(project.into());
        self
    }

    /// Supply the approval gate. Without one, a capability that needs
    /// approval is refused.
    pub fn with_gate(mut self, gate: Arc<dyn ApprovalGate>) -> Self {
        self.gate = Some(gate);
        self
    }

    /// The handle the engine reads the Rig run id from.
    pub fn run_id_handle(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.run_id)
    }

    /// The Rig run id, once the hook has seen the run.
    pub fn run_id(&self) -> Option<String> {
        self.run_id.lock().ok().and_then(|id| id.clone())
    }

    /// Decide one tool call.
    ///
    /// Split out from the hook so the decision can be tested without a
    /// provider.
    pub async fn decide(&self, tool: &str, args: &str) -> Result<Capability, (Capability, String)> {
        let capability = self.capabilities.capability_for(tool);
        let reason = self.permissions.decide(capability);
        match reason.decision {
            Decision::Allow => Ok(capability),
            Decision::Deny => Err((capability, reason.detail)),
            Decision::NeedsApproval => {
                let Some(gate) = self.gate.as_ref() else {
                    return Err((
                        capability,
                        format!(
                            "{} needs approval and no approval gate is connected",
                            capability.as_str()
                        ),
                    ));
                };
                let prompt = ApprovalPrompt {
                    request: ApprovalRequest {
                        id: format!("rig-{}", rig::id::generate()),
                        capability,
                        summary: format!("rig tool `{tool}`"),
                        detail: Some(args.to_string()),
                        created: chrono::Utc::now(),
                        task_id: self.task_id.clone(),
                    },
                    project: self.project.clone().unwrap_or_default(),
                    engine: "rig".to_string(),
                };
                match gate.request(prompt).await {
                    ApprovalAnswer::Once | ApprovalAnswer::Always => Ok(capability),
                    ApprovalAnswer::Reject => {
                        Err((capability, "the user refused the request".into()))
                    }
                }
            }
        }
    }
}

impl AgentHook for RigPermissionHook {
    fn name(&self) -> Option<String> {
        Some("xeloxy-permissions".to_string())
    }

    fn observes(&self, kind: StepEventKind) -> bool {
        // The hook exists to gate tool dispatches. It says so explicitly
        // rather than relying on the default.
        matches!(
            kind,
            StepEventKind::ToolDispatch | StepEventKind::CompletionDispatch
        )
    }

    async fn on_dispatch(&self, ctx: &HookContext, event: DispatchEvent<'_>) -> DispatchAction {
        if let Ok(mut slot) = self.run_id.lock() {
            if slot.is_none() {
                *slot = Some(ctx.run_id().to_string());
            }
        }

        let EffectKind::ToolCall { name, args } = event.kind else {
            return DispatchAction::Proceed;
        };

        match self.decide(name, args).await {
            Ok(capability) => {
                self.audit.record(
                    AuditKind::ToolCall,
                    format!("rig tool `{name}`"),
                    self.actor.as_deref(),
                    Some(capability.as_str()),
                    Some("allow"),
                    serde_json::json!({
                        "engine": "rig",
                        "tool": name,
                        "arguments": args,
                    }),
                );
                DispatchAction::Proceed
            }
            Err((capability, reason)) => {
                self.audit.record(
                    AuditKind::Permission,
                    format!("rig tool `{name}`"),
                    self.actor.as_deref(),
                    Some(capability.as_str()),
                    Some("deny"),
                    serde_json::json!({
                        "engine": "rig",
                        "tool": name,
                        "reason": reason,
                    }),
                );
                DispatchAction::Deny(ErrorReport::new(ErrorKind::Denied, reason))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xeloxy_security::Redactor;

    fn hook(permissions: PermissionSet) -> (RigPermissionHook, AuditLog) {
        let dir = tempfile::tempdir().unwrap();
        let audit = AuditLog::new(dir.path().join("audit.jsonl"), Redactor::new());
        let mut capabilities = ToolCapabilities::new();
        capabilities.set("read_file", Capability::FsRead);
        capabilities.set("run_shell", Capability::Shell);
        let hook = RigPermissionHook::new(permissions, audit.clone(), Arc::new(capabilities));
        (hook, audit)
    }

    #[tokio::test]
    async fn an_allowed_tool_is_permitted() {
        let (hook, _audit) = hook(PermissionSet::default_agent());
        let outcome = hook.decide("read_file", "{}").await;
        assert_eq!(outcome, Ok(Capability::FsRead));
    }

    #[tokio::test]
    async fn a_denied_tool_is_refused() {
        let (hook, _audit) = hook(PermissionSet::read_only());
        let outcome = hook.decide("run_shell", "{}").await;
        assert!(matches!(outcome, Err((Capability::Shell, _))));
    }

    #[tokio::test]
    async fn a_capability_that_needs_approval_is_refused_without_a_gate() {
        let (hook, _audit) = hook(PermissionSet::default_agent());
        // `shell` is in the ask bucket of the default agent set.
        let outcome = hook.decide("run_shell", "{}").await;
        let (capability, reason) = outcome.expect_err("shell must not be allowed without a gate");
        assert_eq!(capability, Capability::Shell);
        assert!(reason.contains("approval"));
    }

    #[tokio::test]
    async fn an_unknown_tool_is_treated_as_a_connector_call() {
        let (hook, _audit) = hook(PermissionSet::default_agent());
        let outcome = hook.decide("mystery_tool", "{}").await;
        assert!(matches!(outcome, Err((Capability::Connector, _))));
    }

    #[test]
    fn the_hook_observes_tool_dispatches() {
        let (hook, _audit) = hook(PermissionSet::default_agent());
        assert!(hook.observes(StepEventKind::ToolDispatch));
        assert!(!hook.observes(StepEventKind::EmbedDispatch));
    }
}

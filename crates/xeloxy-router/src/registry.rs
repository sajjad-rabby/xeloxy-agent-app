//! Runtime provider registry: catalog + connection state + health.

use std::collections::HashMap;

use xeloxy_core::{
    mask_key, now_ms, ConnectedProvider, HealthReport, HealthState, ModelDefinition,
    ProviderDefinition, Result, XeloxyError,
};

use crate::catalog::{
    default_catalog, default_models, is_placeholder_base_url, placeholder_base_url_error,
};

/// The vault entry a provider's API key is stored under.
///
/// The convention is `provider/{ENV_KEY}`, the same one the migration engine
/// uses when it imports a provider key, so a key written by the migration and
/// a key written by the UI land on the same entry.
pub fn credential_name(env_key: &str) -> String {
    format!("provider/{env_key}")
}

/// Holds the default catalog, per-provider connection state, API keys and
/// the latest health reports.
#[derive(Debug, Default)]
pub struct ProviderRegistry {
    catalog: Vec<ProviderDefinition>,
    models: Vec<ModelDefinition>,
    state: HashMap<String, ProviderState>,
}

#[derive(Debug, Default, Clone)]
struct ProviderState {
    connected: bool,
    api_key: Option<String>,
    health: Option<HealthReport>,
}

impl ProviderRegistry {
    /// Registry preloaded with the default 75+ provider catalog.
    pub fn new() -> Self {
        Self::with_catalog(default_catalog(), default_models())
    }

    pub fn with_catalog(catalog: Vec<ProviderDefinition>, models: Vec<ModelDefinition>) -> Self {
        let mut state = HashMap::with_capacity(catalog.len());
        for def in &catalog {
            // A placeholder template never auto-connects from the
            // environment: that would send a real key to a template host.
            let connected = !is_placeholder_base_url(&def.base_url)
                && def
                    .env_key
                    .as_deref()
                    .map(xeloxy_core::has_env)
                    .unwrap_or(false);
            state.insert(
                def.id.clone(),
                ProviderState {
                    connected,
                    api_key: None,
                    health: None,
                },
            );
        }
        Self {
            catalog,
            models,
            state,
        }
    }

    pub fn catalog(&self) -> &[ProviderDefinition] {
        &self.catalog
    }

    pub fn models(&self) -> &[ModelDefinition] {
        &self.models
    }

    /// Every provider with its runtime state (connection, masked key, health).
    pub fn providers(&self) -> Vec<ConnectedProvider> {
        self.catalog
            .iter()
            .map(|def| self.connected_view(def))
            .collect()
    }

    /// Alias of [`ProviderRegistry::providers`] returning only connected ones.
    pub fn connected(&self) -> Vec<ConnectedProvider> {
        self.catalog
            .iter()
            .filter(|def| self.is_connected(&def.id))
            .map(|def| self.connected_view(def))
            .collect()
    }

    pub fn provider(&self, id: &str) -> Option<&ProviderDefinition> {
        self.catalog.iter().find(|def| def.id == id)
    }

    pub fn model(&self, id: &str) -> Option<&ModelDefinition> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Add or replace a provider definition (used by tests and migration).
    pub fn register_provider(&mut self, def: ProviderDefinition) {
        let connected = !is_placeholder_base_url(&def.base_url)
            && def
                .env_key
                .as_deref()
                .map(xeloxy_core::has_env)
                .unwrap_or(false);
        self.state.insert(
            def.id.clone(),
            ProviderState {
                connected,
                api_key: None,
                health: None,
            },
        );
        self.catalog.retain(|d| d.id != def.id);
        self.catalog.push(def);
        self.catalog.sort_by_key(|d| d.priority);
    }

    /// Add or replace a model definition.
    pub fn register_model(&mut self, model: ModelDefinition) {
        self.models.retain(|m| m.id != model.id);
        self.models.push(model);
    }

    /// Drop every model of a provider and report how many were removed.
    ///
    /// A local runtime is the authority for its own models, so a discovery
    /// run replaces the catalogue entries of that provider instead of
    /// adding to them.
    pub fn clear_models_for_provider(&mut self, provider_id: &str) -> usize {
        let before = self.models.len();
        self.models.retain(|m| m.provider_id != provider_id);
        before - self.models.len()
    }

    pub fn set_connected(&mut self, provider_id: &str, connected: bool) {
        // A placeholder template cannot be marked connected either; that
        // flag is what lets a credential be sent to its host.
        let connected = connected
            && !self
                .provider(provider_id)
                .is_some_and(|def| is_placeholder_base_url(&def.base_url));
        self.state
            .entry(provider_id.to_string())
            .or_default()
            .connected = connected;
    }

    pub fn is_connected(&self, provider_id: &str) -> bool {
        self.state
            .get(provider_id)
            .map(|s| s.connected)
            .unwrap_or(false)
    }

    /// Mark a provider connected, optionally storing its API key.
    pub fn connect(&mut self, provider_id: &str, key: Option<String>) -> Result<ConnectedProvider> {
        let def = self
            .provider(provider_id)
            .cloned()
            .ok_or_else(|| XeloxyError::NotFound(format!("provider `{provider_id}`")))?;
        if is_placeholder_base_url(&def.base_url) {
            return Err(XeloxyError::Config(placeholder_base_url_error(
                provider_id,
                &def.base_url,
            )));
        }
        let entry = self.state.entry(provider_id.to_string()).or_default();
        entry.connected = true;
        if let Some(k) = key {
            entry.api_key = Some(k);
        }
        Ok(self.connected_view(&def))
    }

    /// The catalogue providers that share one credential.
    ///
    /// A credential is named by its environment key, not by the provider
    /// id. NVIDIA NIM and NVIDIA Riva therefore share one vault entry and
    /// one connection family. A provider without a key is its own family.
    pub fn credential_family(&self, provider_id: &str) -> Vec<String> {
        let Some(definition) = self.provider(provider_id) else {
            return Vec::new();
        };
        let Some(env_key) = definition.env_key.as_deref() else {
            return vec![provider_id.to_string()];
        };
        self.catalog
            .iter()
            .filter(|candidate| candidate.env_key.as_deref() == Some(env_key))
            .map(|candidate| candidate.id.clone())
            .collect()
    }

    /// Connect every provider that shares the credential.
    pub fn connect_family(
        &mut self,
        provider_id: &str,
        key: Option<String>,
    ) -> Result<Vec<ConnectedProvider>> {
        let family = self.credential_family(provider_id);
        if family.is_empty() {
            return Err(XeloxyError::NotFound(format!("provider `{provider_id}`")));
        }
        // Refuse the whole family up front if any member is a placeholder
        // template, rather than connecting the rest and then failing.
        for id in &family {
            if let Some(def) = self.provider(id) {
                if is_placeholder_base_url(&def.base_url) {
                    return Err(XeloxyError::Config(placeholder_base_url_error(
                        id,
                        &def.base_url,
                    )));
                }
            }
        }
        family
            .iter()
            .map(|id| self.connect(id, key.clone()))
            .collect()
    }

    /// Disconnect a provider and drop its cached key and health report.
    pub fn disconnect(&mut self, provider_id: &str) -> Result<()> {
        if self.provider(provider_id).is_none() {
            return Err(XeloxyError::NotFound(format!("provider `{provider_id}`")));
        }
        if let Some(entry) = self.state.get_mut(provider_id) {
            entry.connected = false;
            entry.api_key = None;
            entry.health = None;
        }
        Ok(())
    }

    /// Disconnect every provider that shares the credential.
    pub fn disconnect_family(&mut self, provider_id: &str) -> Result<Vec<String>> {
        let family = self.credential_family(provider_id);
        if family.is_empty() {
            return Err(XeloxyError::NotFound(format!("provider `{provider_id}`")));
        }
        for id in &family {
            self.disconnect(id)?;
        }
        Ok(family)
    }

    /// Stored API key: explicit key first, then the environment variable.
    pub fn api_key(&self, provider_id: &str) -> Option<String> {
        if let Some(entry) = self.state.get(provider_id) {
            if let Some(key) = &entry.api_key {
                return Some(key.clone());
            }
        }
        self.provider(provider_id)
            .and_then(|def| def.env_key.as_deref())
            .and_then(xeloxy_core::env_var)
    }

    /// The vault entry a provider's key is stored under.
    ///
    /// `None` for a provider that does not use an API key.
    pub fn credential_name(&self, provider_id: &str) -> Option<String> {
        self.provider(provider_id)
            .and_then(|def| def.env_key.as_deref())
            .map(credential_name)
    }

    /// Resolve provider keys from a credential source and apply them.
    ///
    /// `lookup` is called with the vault entry name (`provider/{ENV_KEY}`)
    /// and returns the stored secret. A provider whose key is found becomes
    /// connected with that key; a provider whose key is missing is left
    /// exactly as it was.
    ///
    /// The key itself never leaves this function: it goes straight into the
    /// registry's private state and is only ever shown masked.
    ///
    /// Returns the number of providers that received a key.
    pub fn resolve_credentials<F>(&mut self, mut lookup: F) -> usize
    where
        F: FnMut(&str) -> Option<String>,
    {
        // The pairs are collected first so the registry is not borrowed while
        // the lookup runs.
        let wanted: Vec<(String, String)> = self
            .catalog
            .iter()
            .filter_map(|def| {
                let env_key = def.env_key.as_deref()?;
                Some((def.id.clone(), credential_name(env_key)))
            })
            .collect();

        let mut resolved = 0;
        for (provider_id, entry) in wanted {
            let Some(key) = lookup(&entry) else {
                continue;
            };
            if key.trim().is_empty() {
                continue;
            }
            if self.connect(&provider_id, Some(key)).is_ok() {
                resolved += 1;
            }
        }
        resolved
    }

    pub fn set_health(&mut self, report: HealthReport) {
        let provider_id = report.provider_id.clone();
        self.state.entry(provider_id).or_default().health = Some(report);
    }

    pub fn health(&self, provider_id: &str) -> Option<&HealthReport> {
        self.state.get(provider_id).and_then(|s| s.health.as_ref())
    }

    /// Health for a provider, synthesising an `Unknown` report when none exists.
    pub fn health_or_unknown(&self, provider_id: &str) -> HealthReport {
        self.health(provider_id).cloned().unwrap_or(HealthReport {
            provider_id: provider_id.to_string(),
            state: HealthState::Unknown,
            latency_ms: None,
            checked_at_ms: now_ms(),
            detail: None,
        })
    }

    /// Models whose provider is currently connected.
    pub fn connected_models(&self) -> Vec<ModelDefinition> {
        self.models
            .iter()
            .filter(|m| self.is_connected(&m.provider_id))
            .cloned()
            .collect()
    }

    fn connected_view(&self, def: &ProviderDefinition) -> ConnectedProvider {
        let state = self.state.get(&def.id).cloned().unwrap_or_default();
        let key: Option<String> = state
            .api_key
            .clone()
            .or_else(|| def.env_key.as_deref().and_then(xeloxy_core::env_var));
        let key_from_env = state.api_key.is_none()
            && def
                .env_key
                .as_deref()
                .map(xeloxy_core::has_env)
                .unwrap_or(false);
        ConnectedProvider {
            definition: def.clone(),
            connected: state.connected,
            key_from_env,
            masked_key: key.as_deref().map(mask_key),
            health: state.health.clone().unwrap_or(HealthReport {
                provider_id: def.id.clone(),
                state: HealthState::Unknown,
                latency_ms: None,
                checked_at_ms: now_ms(),
                detail: None,
            }),
        }
    }
}

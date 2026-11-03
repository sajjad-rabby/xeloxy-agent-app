//! Discovery of Python plugins in the plugins directory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A Python plugin found on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginDescriptor {
    pub name: String,
    pub path: String,
    /// The `description` from the module docstring, when present.
    pub description: String,
    /// Functions the plugin exposes.
    pub functions: Vec<String>,
}

/// Scan a directory for `*.py` plugins.
pub fn discover_plugins(dir: &Path) -> Vec<PluginDescriptor> {
    let mut plugins = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return plugins;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("py") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let description = docstring(&text).unwrap_or_default();
        let functions = public_functions(&text);
        plugins.push(PluginDescriptor {
            name,
            path: path.to_string_lossy().to_string(),
            description,
            functions,
        });
    }

    plugins.sort_by(|a, b| a.name.cmp(&b.name));
    plugins
}

/// Extract the module docstring.
fn docstring(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix("\"\"\"")?;
    let end = rest.find("\"\"\"")?;
    Some(rest[..end].trim().to_string())
}

/// Find top level `def` names that are not private.
fn public_functions(text: &str) -> Vec<String> {
    let mut functions = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if line.len() != trimmed.len() {
            continue; // only top level definitions
        }
        if let Some(rest) = trimmed.strip_prefix("def ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() && !name.starts_with('_') {
                functions.push(name);
            }
        }
    }
    functions
}

/// Default plugins directory for a XELOXY root.
pub fn default_plugins_dir(root: &Path) -> PathBuf {
    root.join("plugins")
}

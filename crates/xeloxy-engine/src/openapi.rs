//! Validation of the engine's live OpenAPI document.
//!
//! The directive requires the live `/doc` document to be retrieved and
//! validated, and the detected API compatibility to be recorded rather than
//! assumed. This module checks that the document really is an OpenAPI
//! description and that every endpoint the client actually calls is
//! documented by the server it is talking to.
//!
//! The check is deliberately shallow: it proves the server documents the
//! surface the client uses, not that every response matches its schema.
//! Response shapes are enforced by the typed client.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use xeloxy_core::{Result, XeloxyError};

/// Every endpoint the v2 client (and the isolated legacy adapter) calls,
/// written the way the server documents them.
pub const EXPECTED_ENDPOINTS: &[&str] = &[
    "/api/health",
    "/global/health",
    "/api/session",
    "/api/session/{sessionID}/prompt",
    "/api/session/{sessionID}/event",
    "/api/session/{sessionID}/permission/{requestID}/reply",
    "/api/permission/request",
    "/api/permission/saved",
    "/api/permission/saved/{id}",
    "/api/question/request",
    "/api/fs/list",
    "/api/provider",
    "/api/model",
    "/event",
    // The legacy surface, documented by the server and used only through
    // the isolated compatibility adapter.
    "/session/{sessionID}/message",
];

/// What the live OpenAPI document says about the server the client is
/// talking to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiCompat {
    /// The OpenAPI dialect the server speaks, e.g. `3.1.0`.
    pub spec_version: String,
    /// The title the server gives itself.
    pub title: String,
    /// How many expected endpoints were checked.
    pub checked: usize,
    /// Expected endpoints the server does not document. Empty means the
    /// client surface and the documented surface agree.
    pub missing: Vec<String>,
}

impl ApiCompat {
    /// One-line summary for the status panel.
    pub fn summary(&self) -> String {
        if self.missing.is_empty() {
            format!(
                "OpenAPI {} — all {} client endpoints documented",
                self.spec_version, self.checked
            )
        } else {
            format!(
                "OpenAPI {} — {} of {} client endpoints documented, missing: {}",
                self.spec_version,
                self.checked - self.missing.len(),
                self.checked,
                self.missing.join(", ")
            )
        }
    }
}

/// Validate a retrieved `/doc` document against the endpoints the client
/// calls.
///
/// Returns an error when the document is not an OpenAPI description at
/// all; a document that merely lacks some endpoints is reported through
/// [`ApiCompat::missing`] instead, because a partially documented server
/// is still a server worth talking to.
pub fn validate(spec: &Value) -> Result<ApiCompat> {
    let spec_version = spec
        .get("openapi")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            XeloxyError::Engine(
                "/doc did not return an OpenAPI document (no `openapi` field)".to_string(),
            )
        })?
        .to_string();

    let paths = spec
        .get("paths")
        .and_then(Value::as_object)
        .ok_or_else(|| XeloxyError::Engine("/doc has no `paths` object".to_string()))?;

    let title = spec
        .pointer("/info/title")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();

    let missing = EXPECTED_ENDPOINTS
        .iter()
        .filter(|endpoint| !paths.contains_key(**endpoint))
        .map(|endpoint| endpoint.to_string())
        .collect();

    Ok(ApiCompat {
        spec_version,
        title,
        checked: EXPECTED_ENDPOINTS.len(),
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_complete_document_reports_no_missing_endpoints() {
        let mut paths = serde_json::Map::new();
        for endpoint in EXPECTED_ENDPOINTS {
            paths.insert(endpoint.to_string(), json!({}));
        }
        let spec = json!({
            "openapi": "3.1.0",
            "info": { "title": "opencode", "version": "1.0.0" },
            "paths": paths,
        });

        let compat = validate(&spec).unwrap();
        assert_eq!(compat.spec_version, "3.1.0");
        assert_eq!(compat.title, "opencode");
        assert_eq!(compat.checked, EXPECTED_ENDPOINTS.len());
        assert!(compat.missing.is_empty());
        assert!(compat.summary().contains("all"));
    }

    #[test]
    fn a_document_missing_endpoints_names_them() {
        let spec = json!({
            "openapi": "3.1.0",
            "info": { "title": "opencode" },
            "paths": {
                "/api/health": {},
                "/api/session": {},
            },
        });

        let compat = validate(&spec).unwrap();
        assert!(compat.missing.contains(&"/api/fs/list".to_string()));
        assert!(compat
            .missing
            .contains(&"/api/session/{sessionID}/prompt".to_string()));
        assert!(compat.summary().contains("missing"));
    }

    #[test]
    fn a_non_openapi_document_is_rejected() {
        let not_a_spec = json!({ "healthy": true });
        assert!(validate(&not_a_spec).is_err());

        let no_paths = json!({ "openapi": "3.1.0", "info": {} });
        assert!(validate(&no_paths).is_err());
    }
}

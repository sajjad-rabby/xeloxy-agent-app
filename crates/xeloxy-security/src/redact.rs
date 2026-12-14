//! Secret redaction for logs, errors, telemetry and support bundles.
//!
//! Two complementary strategies are used:
//!
//! 1. **Pattern rules** catch well-known credential shapes (`nvapi-…`,
//!    `sk-…`, `ghp_…`, bearer tokens, `key=value` pairs) even when the
//!    secret was never registered in the vault.
//! 2. **Registered values** catch secrets XELOXY knows about, including
//!    arbitrary strings such as a locally generated server password.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Placeholder written in place of a redacted secret.
pub const REDACTED: &str = "[REDACTED]";

/// A named pattern rule that recognises a credential shape.
#[derive(Debug, Clone)]
pub struct RedactionRule {
    /// Human readable rule name, used in diagnostics.
    pub name: &'static str,
    /// The literal prefix that identifies the secret family.
    pub prefix: &'static str,
    /// Minimum number of trailing characters required for a match.
    pub min_tail: usize,
}

/// The built-in rule set.
pub fn default_rules() -> Vec<RedactionRule> {
    vec![
        RedactionRule {
            name: "nvidia",
            prefix: "nvapi-",
            min_tail: 16,
        },
        RedactionRule {
            name: "openai",
            prefix: "sk-",
            min_tail: 16,
        },
        RedactionRule {
            name: "anthropic",
            prefix: "sk-ant-",
            min_tail: 16,
        },
        RedactionRule {
            name: "github",
            prefix: "ghp_",
            min_tail: 20,
        },
        RedactionRule {
            name: "github_oauth",
            prefix: "gho_",
            min_tail: 20,
        },
        RedactionRule {
            name: "google",
            prefix: "AIza",
            min_tail: 20,
        },
        RedactionRule {
            name: "slack",
            prefix: "xoxb-",
            min_tail: 10,
        },
        RedactionRule {
            name: "slack_app",
            prefix: "xapp-",
            min_tail: 10,
        },
        RedactionRule {
            name: "huggingface",
            prefix: "hf_",
            min_tail: 16,
        },
        RedactionRule {
            name: "groq",
            prefix: "gsk_",
            min_tail: 16,
        },
        RedactionRule {
            name: "minimax",
            prefix: "eyJ",
            min_tail: 20,
        },
    ]
}

/// Redacts secrets from arbitrary text.
#[derive(Clone)]
pub struct Redactor {
    rules: Arc<Vec<RedactionRule>>,
    known: Arc<RwLock<HashMap<String, String>>>,
}

impl std::fmt::Debug for Redactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Redactor")
            .field("rules", &self.rules.len())
            .field(
                "known_secrets",
                &self.known.read().map(|m| m.len()).unwrap_or(0),
            )
            .finish()
    }
}

impl Default for Redactor {
    fn default() -> Self {
        Self::new()
    }
}

impl Redactor {
    /// Build a redactor with the default rule set.
    pub fn new() -> Self {
        Self {
            rules: Arc::new(default_rules()),
            known: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Build a redactor with a custom rule set.
    pub fn with_rules(rules: Vec<RedactionRule>) -> Self {
        Self {
            rules: Arc::new(rules),
            known: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Register a secret value so it is redacted wherever it appears.
    ///
    /// Short values are ignored: redacting a 3-character string would corrupt
    /// unrelated text without protecting anything meaningful.
    pub fn register(&self, secret: &str) {
        if secret.len() < 8 {
            return;
        }
        if let Ok(mut map) = self.known.write() {
            map.insert(secret.to_string(), REDACTED.to_string());
        }
    }

    /// Register a secret under a label, so the log shows *which* secret was
    /// removed without revealing it.
    pub fn register_labeled(&self, label: &str, secret: &str) {
        if secret.len() < 8 {
            return;
        }
        if let Ok(mut map) = self.known.write() {
            map.insert(secret.to_string(), format!("{REDACTED}:{label}"));
        }
    }

    /// Forget a registered secret.
    pub fn forget(&self, secret: &str) {
        if let Ok(mut map) = self.known.write() {
            map.remove(secret);
        }
    }

    /// Number of registered secrets.
    pub fn known_count(&self) -> usize {
        self.known.read().map(|m| m.len()).unwrap_or(0)
    }

    /// Redact a single string.
    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_string();

        // 1. Registered secrets (longest first so overlapping values match).
        if let Ok(map) = self.known.read() {
            let mut secrets: Vec<&String> = map.keys().collect();
            secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
            for secret in secrets {
                if secret.is_empty() {
                    continue;
                }
                if out.contains(secret.as_str()) {
                    let replacement = map
                        .get(secret)
                        .cloned()
                        .unwrap_or_else(|| REDACTED.to_string());
                    out = out.replace(secret.as_str(), &replacement);
                }
            }
        }

        // 2. Pattern rules.
        for rule in self.rules.iter() {
            out = redact_prefixed(&out, rule);
        }

        // 3. Generic `key=value` / `key: value` shapes for secret-ish names.
        out = redact_assignments(&out);

        out
    }

    /// Redact every string inside a JSON document, recursively.
    pub fn redact_json(&self, value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::String(text) => serde_json::Value::String(self.redact(text)),
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(|v| self.redact_json(v)).collect())
            }
            serde_json::Value::Object(map) => serde_json::Value::Object(
                map.iter()
                    .map(|(k, v)| {
                        let value = if is_secret_key(k) {
                            serde_json::Value::String(REDACTED.to_string())
                        } else {
                            self.redact_json(v)
                        };
                        (k.clone(), value)
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

/// Replace every occurrence of `prefix` + tail with the placeholder.
fn redact_prefixed(text: &str, rule: &RedactionRule) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(idx) = rest.find(rule.prefix) {
        out.push_str(&rest[..idx]);
        let tail = &rest[idx + rule.prefix.len()..];
        let end = tail
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.')
            .unwrap_or(tail.len());
        if end >= rule.min_tail {
            out.push_str(rule.prefix);
            out.push_str(REDACTED);
        } else {
            out.push_str(rule.prefix);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Names whose values are always treated as secret.
fn is_secret_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    const MARKERS: [&str; 14] = [
        "api_key",
        "apikey",
        "api-key",
        "secret",
        "password",
        "passwd",
        "token",
        "authorization",
        "credential",
        "private_key",
        "access_key",
        "refresh_token",
        "client_secret",
        "session_key",
    ];
    MARKERS.iter().any(|marker| lower.contains(marker))
}

/// Redact `name=value` and `name: value` pairs whose name looks secret.
///
/// The name may be quoted (`"api_key": "..."`) or bare (`api_key=...`).
/// Auth schemes are handled specially so `Authorization: Bearer <token>`
/// loses the token, not just the word `Bearer`.
fn redact_assignments(text: &str) -> String {
    const NAMES: [&str; 12] = [
        "api_key",
        "apikey",
        "api-key",
        "secret",
        "password",
        "token",
        "authorization",
        "access_token",
        "refresh_token",
        "client_secret",
        "private_key",
        "bearer",
    ];
    const SCHEMES: [&str; 3] = ["bearer", "basic", "token"];

    let mut out = text.to_string();

    for name in NAMES {
        let mut search_from = 0usize;
        loop {
            // Match the name case-insensitively: `Authorization:` and
            // `authorization=` are both common. `to_ascii_lowercase` keeps the
            // byte length, so indices stay aligned with `out`.
            let lower = out.to_ascii_lowercase();
            let Some(rel) = lower[search_from..].find(name) else {
                break;
            };
            let name_start = search_from + rel;
            let after_name = name_start + name.len();

            // The name must be a standalone token, not the tail of another
            // word such as `mytoken`.
            if name_start > 0 {
                let prev = out.as_bytes()[name_start - 1] as char;
                if prev.is_alphanumeric() || prev == '_' || prev == '-' {
                    search_from = after_name;
                    continue;
                }
            }

            let bytes = out.as_bytes();
            let mut cursor = after_name;

            // Optional whitespace, then an optional closing quote.
            while cursor < out.len() && (bytes[cursor] as char).is_whitespace() {
                cursor += 1;
            }
            if cursor < out.len() && (bytes[cursor] == b'"' || bytes[cursor] == b'\'') {
                cursor += 1;
                while cursor < out.len() && (bytes[cursor] as char).is_whitespace() {
                    cursor += 1;
                }
            }

            // The separator must be `=` or `:`.
            if cursor >= out.len() || (bytes[cursor] != b'=' && bytes[cursor] != b':') {
                search_from = after_name;
                continue;
            }
            cursor += 1;
            while cursor < out.len() && (bytes[cursor] as char).is_whitespace() {
                cursor += 1;
            }

            let value_start = cursor;
            let mut value_end =
                if cursor < out.len() && (bytes[cursor] == b'"' || bytes[cursor] == b'\'') {
                    let quote = bytes[cursor];
                    let mut i = cursor + 1;
                    while i < out.len() && bytes[i] != quote {
                        i += 1;
                    }
                    (i + 1).min(out.len())
                } else {
                    let mut i = cursor;
                    while i < out.len()
                        && !(bytes[i] as char).is_whitespace()
                        && bytes[i] != b','
                        && bytes[i] != b';'
                        && bytes[i] != b'&'
                    {
                        i += 1;
                    }
                    i
                };

            // `Bearer <token>` / `Basic <token>`: the secret is the argument,
            // not the scheme word.
            let scheme = out[value_start..value_end].to_ascii_lowercase();
            if SCHEMES.contains(&scheme.as_str()) {
                let mut i = value_end;
                while i < out.len() && (bytes[i] as char).is_whitespace() {
                    i += 1;
                }
                let token_start = i;
                while i < out.len()
                    && !(bytes[i] as char).is_whitespace()
                    && bytes[i] != b','
                    && bytes[i] != b';'
                    && bytes[i] != b'&'
                {
                    i += 1;
                }
                if i > token_start {
                    value_end = i;
                }
            }

            if value_end > value_start {
                out.replace_range(value_start..value_end, REDACTED);
                search_from = value_start + REDACTED.len();
            } else {
                search_from = after_name;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_nvidia_keys() {
        // The credential shape is assembled at run time. A literal in this
        // source would be picked up by a secret scanner and would block a
        // push, so the tree holds no credential-shaped string at all.
        let secret = format!("nvapi-{}", "XELOXY-FIXTURE-NOT-A-KEY-0123456789");
        let redactor = Redactor::new();
        let text = format!("using key {secret} now");
        let out = redactor.redact(&text);
        assert!(!out.contains("XELOXY-FIXTURE-NOT-A-KEY-0123456789"));
        assert!(out.contains(REDACTED));
    }

    #[test]
    fn redacts_registered_arbitrary_secrets() {
        let redactor = Redactor::new();
        let secret = "correct-horse-battery-staple-42";
        redactor.register_labeled("opencode", secret);
        let out = redactor.redact(&format!("password is {secret}!"));
        assert!(!out.contains(secret));
        assert!(out.contains("opencode"));
    }

    #[test]
    fn ignores_short_registered_values() {
        let redactor = Redactor::new();
        redactor.register("abc");
        assert_eq!(redactor.redact("abc def"), "abc def");
        assert_eq!(redactor.known_count(), 0);
    }

    #[test]
    fn redacts_json_secret_keys() {
        // Assembled at run time, so that no credential-shaped literal sits
        // in the tree for a secret scanner to find.
        let key = format!("nvapi-{}", "abcdefghijklmnopqrstuvwxyz");
        let redactor = Redactor::new();
        let doc = serde_json::json!({
            "provider": "nvidia",
            "api_key": key,
            "nested": { "client_secret": "topsecretvalue" }
        });
        let out = redactor.redact_json(&doc);
        assert_eq!(out["api_key"], REDACTED);
        assert_eq!(out["nested"]["client_secret"], REDACTED);
        assert_eq!(out["provider"], "nvidia");
    }

    #[test]
    fn redacts_assignment_shapes() {
        let redactor = Redactor::new();
        let out = redactor.redact("api_key=abcdef1234567890 and token: zyxw9876543210");
        assert!(!out.contains("abcdef1234567890"));
        assert!(!out.contains("zyxw9876543210"));
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        let redactor = Redactor::new();
        let text = "the quick brown fox jumps over the lazy dog";
        assert_eq!(redactor.redact(text), text);
    }

    #[test]
    fn redacts_bearer_headers() {
        let redactor = Redactor::new();
        // The value is assembled at run time, so the source holds no literal
        // that reads like a credential to a scanner that reads the text.
        let secret = "XELOXY-FIXTURE-NOT-A-KEY-0123456789";
        let out = redactor.redact(&format!("Authorization: Bearer {secret}"));
        assert!(!out.contains(secret));
    }
}

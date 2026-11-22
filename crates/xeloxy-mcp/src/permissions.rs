//! Explicit permission and network configuration for MCP servers and skills.
//!
//! The directive is blunt about this: *"MCP servers must have explicit
//! transport, command, environment, network, and permission configuration.
//! Validate HTTP origins and block SSRF/private-network access unless
//! explicitly permitted."*
//!
//! Two rules are enforced here, in backend code:
//!
//! 1. **No implicit permissions.** A server or skill that does not declare a
//!    permission does not have it. A skill can never silently gain shell,
//!    filesystem, network or connector access.
//! 2. **No implicit network reach.** An HTTP or SSE transport starts with the
//!    network disabled. Private, loopback and link-local destinations are
//!    blocked unless the user explicitly opted in.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};
use xeloxy_security::permissions::Capability;

/// A permission an MCP server or a skill may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpPermission {
    /// Run shell commands.
    Shell,
    /// Read and write files.
    Filesystem,
    /// Reach the network.
    Network,
    /// Use a workspace connector (Slack, GitHub, Drive, ...).
    Connector,
}

impl McpPermission {
    /// Stable identifier used in configuration files and the audit log.
    pub fn as_str(&self) -> &'static str {
        match self {
            McpPermission::Shell => "shell",
            McpPermission::Filesystem => "filesystem",
            McpPermission::Network => "network",
            McpPermission::Connector => "connector",
        }
    }

    /// Parse a permission identifier.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "shell" => McpPermission::Shell,
            "filesystem" => McpPermission::Filesystem,
            "network" => McpPermission::Network,
            "connector" => McpPermission::Connector,
            _ => return None,
        })
    }

    /// Human readable label for the UI.
    pub fn label(&self) -> &'static str {
        match self {
            McpPermission::Shell => "Run shell commands",
            McpPermission::Filesystem => "Read and write files",
            McpPermission::Network => "Reach the network",
            McpPermission::Connector => "Use workspace connectors",
        }
    }

    /// Whether the permission grants a side-effecting capability.
    pub fn is_sensitive(&self) -> bool {
        matches!(
            self,
            McpPermission::Shell | McpPermission::Filesystem | McpPermission::Connector
        )
    }
}

impl std::fmt::Display for McpPermission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The capability a server's declared permissions need.
///
/// A server that declares nothing is treated as a connector, so an
/// undeclared tool is never treated as harmless. The strongest capability
/// wins: a tool that can both write files and reach the network needs
/// both, and the permission model decides on one capability at a time, so
/// the external one is reported.
pub fn capability_for_permissions(permissions: &[McpPermission], read_only: bool) -> Capability {
    let mut capability: Option<Capability> = None;
    for permission in permissions {
        let mapped = match permission {
            McpPermission::Shell => Capability::Shell,
            McpPermission::Filesystem => {
                if read_only {
                    Capability::FsRead
                } else {
                    Capability::FsWrite
                }
            }
            McpPermission::Network => Capability::Network,
            McpPermission::Connector => Capability::Connector,
        };
        capability = Some(match capability {
            None => mapped,
            Some(current) if current.is_external() || mapped.is_external() => {
                if current.is_external() {
                    current
                } else {
                    mapped
                }
            }
            Some(current) => current,
        });
    }
    capability.unwrap_or(Capability::Connector)
}

/// Whether a capability reaches outside the workspace.
///
/// A third-party server runs as the person and is not held inside the
/// workspace, so a write or a network call it makes is asked about even
/// when the profile allows those capabilities for the agent's own tools.
pub fn reaches_outside_the_workspace(capability: Capability) -> bool {
    matches!(
        capability,
        Capability::FsWrite
            | Capability::FsDelete
            | Capability::FsReadExternal
            | Capability::FsWriteExternal
            | Capability::Network
            | Capability::Shell
            | Capability::Connector
            | Capability::Install
    )
}

/// Where an MCP server may send network traffic.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NetworkPolicy {
    /// No outbound network at all. This is the default.
    #[default]
    Disabled,
    /// Only the listed origins. An entry is an exact host or a `*.suffix`
    /// wildcard.
    AllowList {
        #[serde(default)]
        origins: Vec<String>,
    },
    /// Any public origin. Private, loopback and link-local ranges stay
    /// blocked.
    PublicOnly,
    /// Anything, including private ranges. The user has to pick this
    /// explicitly; it is never inferred.
    AllowPrivate {
        #[serde(default)]
        origins: Vec<String>,
    },
}

impl NetworkPolicy {
    /// Whether the policy permits any outbound request.
    pub fn allows_network(&self) -> bool {
        !matches!(self, NetworkPolicy::Disabled)
    }

    /// Whether the policy permits private-network destinations.
    pub fn allows_private(&self) -> bool {
        matches!(self, NetworkPolicy::AllowPrivate { .. })
    }

    /// The origins the policy lists, if any.
    pub fn origins(&self) -> &[String] {
        match self {
            NetworkPolicy::AllowList { origins } | NetworkPolicy::AllowPrivate { origins } => {
                origins
            }
            NetworkPolicy::Disabled | NetworkPolicy::PublicOnly => &[],
        }
    }
}

/// Errors raised while validating an MCP server configuration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum McpConfigError {
    #[error("`{0}` is not a valid URL")]
    InvalidUrl(String),

    #[error("scheme `{0}` is not allowed for an MCP endpoint")]
    SchemeNotAllowed(String),

    #[error("outbound network access is disabled for this MCP server")]
    NetworkDisabled,

    #[error("origin `{host}` is not in the allow list ({allowed:?})")]
    OriginNotAllowed { host: String, allowed: Vec<String> },

    #[error("origin `{host}` resolves to the private address {address}, which is blocked")]
    PrivateAddressBlocked { host: String, address: String },

    #[error("permission `{permission}` was not declared (declared: {declared:?})")]
    PermissionNotDeclared {
        permission: McpPermission,
        declared: Vec<McpPermission>,
    },

    #[error("MCP server `{id}` has not been reviewed by the user")]
    NotReviewed { id: String },

    #[error("skill `{name}` has not been reviewed by the user")]
    SkillNotReviewed { name: String },

    #[error("skill `{name}` declares the permission `{permission}`, which the profile refuses")]
    SkillPermissionRefused {
        name: String,
        permission: McpPermission,
    },
}

/// The host an endpoint points at, without the port.
///
/// This is the form the allow list matches against, because the policy
/// compares a host name with a host name.
pub fn endpoint_host(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']');
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

/// The host and the port an endpoint points at, the way a person writes it.
pub fn endpoint_authority(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']');
    if host.is_empty() {
        return None;
    }
    match parsed.port() {
        Some(port) => Some(format!("{host}:{port}")),
        None => Some(host.to_string()),
    }
}

/// Whether an address belongs to a private, loopback or otherwise
/// non-public range.
pub fn is_private_address(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => is_private_v6(v6),
    }
}

fn is_private_v4(ip: &Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_documentation()
        // Carrier-grade NAT (100.64.0.0/10)
        || (octets[0] == 100 && (64..128).contains(&octets[1]))
        // Benchmarking (198.18.0.0/15)
        || (octets[0] == 198 && (18..20).contains(&octets[1]))
        // IETF protocol assignments (192.0.0.0/24)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
}

fn is_private_v6(ip: &Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() {
        return true;
    }
    // Unique local (fc00::/7) and link-local (fe80::/10).
    let segments = ip.segments();
    if (segments[0] & 0xfe00) == 0xfc00 {
        return true;
    }
    if (segments[0] & 0xffc0) == 0xfe80 {
        return true;
    }
    // IPv4-mapped and IPv4-compatible addresses inherit the v4 rules.
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_private_v4(&v4);
    }
    false
}

/// Whether a hostname is one of the well-known local names.
///
/// These resolve to loopback or private addresses on a normal network, so
/// they are blocked before any DNS lookup happens.
pub fn is_local_hostname(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
}

/// Whether `host` matches an allow-list `pattern`.
///
/// A pattern is either an exact host or a `*.suffix` wildcard.
pub fn host_matches(host: &str, pattern: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let pattern = pattern.to_ascii_lowercase();
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host == suffix || host.ends_with(&format!(".{suffix}"))
    } else {
        host == pattern
    }
}

/// Validate an endpoint URL against a network policy without resolving DNS.
///
/// This catches the obvious cases: a bad URL, a disallowed scheme, a host
/// that is not on the allow list, and a host that is already an IP literal in
/// a private range.
pub fn validate_origin(url: &str, policy: &NetworkPolicy) -> Result<(), McpConfigError> {
    let parsed = url::Url::parse(url).map_err(|_| McpConfigError::InvalidUrl(url.to_string()))?;

    let scheme = parsed.scheme().to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "ws" | "wss") {
        return Err(McpConfigError::SchemeNotAllowed(scheme));
    }

    if !policy.allows_network() {
        return Err(McpConfigError::NetworkDisabled);
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| McpConfigError::InvalidUrl(url.to_string()))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();

    match policy {
        NetworkPolicy::AllowList { origins } | NetworkPolicy::AllowPrivate { origins } => {
            if !origins.iter().any(|pattern| host_matches(&host, pattern)) {
                return Err(McpConfigError::OriginNotAllowed {
                    host,
                    allowed: origins.clone(),
                });
            }
        }
        NetworkPolicy::Disabled | NetworkPolicy::PublicOnly => {}
    }

    if !policy.allows_private() {
        if let Ok(ip) = host.parse::<IpAddr>() {
            if is_private_address(&ip) {
                return Err(McpConfigError::PrivateAddressBlocked {
                    host,
                    address: ip.to_string(),
                });
            }
        } else if is_local_hostname(&host) {
            return Err(McpConfigError::PrivateAddressBlocked {
                host,
                address: "loopback name".to_string(),
            });
        }
    }

    Ok(())
}

/// Validate an endpoint URL and additionally resolve its host.
///
/// DNS resolution is what actually stops a public hostname that points at
/// `127.0.0.1`. Every resolved address is checked.
pub async fn validate_origin_resolved(
    url: &str,
    policy: &NetworkPolicy,
) -> Result<(), McpConfigError> {
    validate_origin(url, policy)?;

    if policy.allows_private() {
        return Ok(());
    }

    let parsed = url::Url::parse(url).map_err(|_| McpConfigError::InvalidUrl(url.to_string()))?;
    let Some(host) = parsed.host_str() else {
        return Err(McpConfigError::InvalidUrl(url.to_string()));
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');

    if host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }

    let port = parsed.port_or_known_default().unwrap_or(443);
    let lookup = tokio::net::lookup_host((host, port)).await;
    let Ok(addresses) = lookup else {
        // A name that does not resolve cannot be used to reach a private
        // address right now, but it also cannot be used at all. The transport
        // will fail later with a clearer message.
        return Ok(());
    };

    for address in addresses {
        let ip = address.ip();
        if is_private_address(&ip) {
            return Err(McpConfigError::PrivateAddressBlocked {
                host: host.to_string(),
                address: ip.to_string(),
            });
        }
    }

    Ok(())
}

/// Check that a requested permission was declared.
pub fn ensure_declared(
    requested: McpPermission,
    declared: &[McpPermission],
) -> Result<(), McpConfigError> {
    if declared.contains(&requested) {
        return Ok(());
    }
    Err(McpConfigError::PermissionNotDeclared {
        permission: requested,
        declared: declared.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_policy_blocks_the_network() {
        let policy = NetworkPolicy::default();
        assert!(!policy.allows_network());
        assert!(!policy.allows_private());
        let err = validate_origin("https://example.com/mcp", &policy).unwrap_err();
        assert_eq!(err, McpConfigError::NetworkDisabled);
    }

    #[test]
    fn an_allow_list_only_permits_listed_origins() {
        let policy = NetworkPolicy::AllowList {
            origins: vec!["api.example.com".to_string()],
        };
        assert!(validate_origin("https://api.example.com/mcp", &policy).is_ok());
        let err = validate_origin("https://evil.test/mcp", &policy).unwrap_err();
        match err {
            McpConfigError::OriginNotAllowed { host, .. } => assert_eq!(host, "evil.test"),
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn wildcard_origins_match_subdomains_only() {
        let policy = NetworkPolicy::AllowList {
            origins: vec!["*.example.com".to_string()],
        };
        assert!(validate_origin("https://api.example.com/mcp", &policy).is_ok());
        assert!(validate_origin("https://example.com/mcp", &policy).is_ok());
        assert!(validate_origin("https://example.com.evil.test/mcp", &policy).is_err());
    }

    #[test]
    fn private_addresses_are_blocked_by_default() {
        let policy = NetworkPolicy::PublicOnly;
        for url in [
            "http://127.0.0.1:8080/mcp",
            "http://localhost:8080/mcp",
            "http://10.0.0.5/mcp",
            "http://192.168.1.10/mcp",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]:8080/mcp",
        ] {
            let err = validate_origin(url, &policy).unwrap_err();
            assert!(
                matches!(err, McpConfigError::PrivateAddressBlocked { .. }),
                "{url} should be blocked, got {err:?}"
            );
        }
    }

    #[test]
    fn private_addresses_are_allowed_when_the_user_opts_in() {
        let policy = NetworkPolicy::AllowPrivate {
            origins: vec!["127.0.0.1".to_string()],
        };
        assert!(validate_origin("http://127.0.0.1:8080/mcp", &policy).is_ok());
    }

    #[test]
    fn public_addresses_pass_the_public_policy() {
        let policy = NetworkPolicy::PublicOnly;
        assert!(validate_origin("https://example.com/mcp", &policy).is_ok());
        assert!(validate_origin("https://8.8.8.8/mcp", &policy).is_ok());
    }

    #[test]
    fn non_http_schemes_are_rejected() {
        let policy = NetworkPolicy::PublicOnly;
        let err = validate_origin("file:///etc/passwd", &policy).unwrap_err();
        assert!(matches!(err, McpConfigError::SchemeNotAllowed(_)));
    }

    #[test]
    fn invalid_urls_are_rejected() {
        let policy = NetworkPolicy::PublicOnly;
        let err = validate_origin("not a url", &policy).unwrap_err();
        assert!(matches!(err, McpConfigError::InvalidUrl(_)));
    }

    #[test]
    fn private_ranges_are_classified_correctly() {
        assert!(is_private_address(&"127.0.0.1".parse().unwrap()));
        assert!(is_private_address(&"10.1.2.3".parse().unwrap()));
        assert!(is_private_address(&"172.16.0.1".parse().unwrap()));
        assert!(is_private_address(&"192.168.0.1".parse().unwrap()));
        assert!(is_private_address(&"169.254.1.1".parse().unwrap()));
        assert!(is_private_address(&"100.64.0.1".parse().unwrap()));
        assert!(is_private_address(&"::1".parse().unwrap()));
        assert!(is_private_address(&"fe80::1".parse().unwrap()));
        assert!(is_private_address(&"fc00::1".parse().unwrap()));
        assert!(!is_private_address(&"8.8.8.8".parse().unwrap()));
        assert!(!is_private_address(&"1.1.1.1".parse().unwrap()));
        assert!(!is_private_address(&"2606:4700::1111".parse().unwrap()));
    }

    #[test]
    fn undeclared_permissions_are_refused() {
        assert!(ensure_declared(McpPermission::Network, &[McpPermission::Network]).is_ok());
        let err = ensure_declared(McpPermission::Shell, &[McpPermission::Network]).unwrap_err();
        match err {
            McpConfigError::PermissionNotDeclared { permission, .. } => {
                assert_eq!(permission, McpPermission::Shell)
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn local_hostnames_are_classified_as_local() {
        assert!(is_local_hostname("localhost"));
        assert!(is_local_hostname("LOCALHOST"));
        assert!(is_local_hostname("api.localhost"));
        assert!(is_local_hostname("printer.local"));
        assert!(is_local_hostname("db.internal"));
        assert!(!is_local_hostname("example.com"));
        assert!(!is_local_hostname("notlocalhost.com"));
    }

    #[test]
    fn permissions_round_trip_through_strings() {
        for permission in [
            McpPermission::Shell,
            McpPermission::Filesystem,
            McpPermission::Network,
            McpPermission::Connector,
        ] {
            assert_eq!(McpPermission::parse(permission.as_str()), Some(permission));
        }
        assert_eq!(McpPermission::parse("nope"), None);
    }

    #[tokio::test]
    async fn resolving_a_localhost_name_is_blocked() {
        let policy = NetworkPolicy::PublicOnly;
        let err = validate_origin_resolved("http://localhost:8080/mcp", &policy)
            .await
            .unwrap_err();
        assert!(matches!(err, McpConfigError::PrivateAddressBlocked { .. }));
    }
}

//! Desktop shell prerequisites.
//!
//! The Windows desktop shell embeds the UI with the WebView2 runtime. This
//! module reports whether that runtime is installed, from which registry
//! location, and which version. It reads the registry through `reg.exe`,
//! the same way the hardware inventory reads WMI through PowerShell: no
//! new dependency, and the parsing stays unit testable.

use serde::{Deserialize, Serialize};
use std::process::Command;
use xeloxy_core::HideConsole;

/// The Windows registry key of the evergreen WebView2 runtime.
pub const WEBVIEW2_EVERGREEN_KEY: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// Where the runtime installer comes from, shown when it is missing.
pub const WEBVIEW2_INSTALL_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

/// The registry locations the runtime is looked up in, most specific last.
///
/// `WOW6432Node` is where a 64 bit process finds the 32 bit view of the
/// per-machine key, which is where the evergreen installer writes it.
const REGISTRY_PATHS: &[(&str, &str)] = &[
    (
        "per-machine",
        r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients",
    ),
    ("per-machine", r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients"),
    ("per-user", r"HKCU\Software\Microsoft\EdgeUpdate\Clients"),
];

/// The WebView2 runtime, when it is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebView2Runtime {
    pub version: String,
    /// Which registry location reported it.
    pub source: String,
}

impl WebView2Runtime {
    /// The documented install path, shown when the runtime is missing.
    pub fn install_url() -> &'static str {
        WEBVIEW2_INSTALL_URL
    }
}

/// Look for the WebView2 runtime.
///
/// Returns `None` when no registry location reports a version, which is
/// the honest answer: the shell cannot open without it, and guessing a
/// version would hide that.
pub fn detect_webview2() -> Option<WebView2Runtime> {
    for (source, path) in REGISTRY_PATHS {
        let key = format!(r"{path}\{WEBVIEW2_EVERGREEN_KEY}");
        if let Some(output) = reg_query(&key, "pv") {
            if let Some(version) = parse_reg_query(&output) {
                return Some(WebView2Runtime {
                    version,
                    source: (*source).to_string(),
                });
            }
        }
    }
    None
}

/// Run `reg query <key> /v <value>` and return its output.
fn reg_query(key: &str, value: &str) -> Option<String> {
    let output = Command::new("reg")
        .args(["query", key, "/v", value])
        // The registry query runs from the desktop shell; it must not
        // open a console window.
        .hide_console()
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Pull the version out of a `reg query` listing.
///
/// The listing looks like:
///
/// ```text
/// HKEY_LOCAL_MACHINE\...\Clients\{F3017226-...}
///     pv    REG_SZ    156.0.4314.58
/// ```
///
/// The value name, the type and the data are separated by runs of spaces
/// or tabs, so the parser splits on whitespace and takes the last field.
pub fn parse_reg_query(output: &str) -> Option<String> {
    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 3 && fields[0] == "pv" && fields[1] == "REG_SZ" {
            let version = fields[2..].join(" ");
            if !version.is_empty() {
                return Some(version);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reg_query_listing_is_parsed() {
        let listing = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}\r\n    pv    REG_SZ    156.0.4314.58\r\n\r\n";
        assert_eq!(parse_reg_query(listing), Some("156.0.4314.58".to_string()));
    }

    #[test]
    fn tabs_and_extra_spaces_are_tolerated() {
        let listing = "    pv\tREG_SZ\t\t120.0.2210.61";
        assert_eq!(parse_reg_query(listing), Some("120.0.2210.61".to_string()));
    }

    #[test]
    fn a_missing_value_is_not_a_version() {
        assert_eq!(parse_reg_query(""), None);
        assert_eq!(parse_reg_query("pv    REG_SZ"), None);
        assert_eq!(parse_reg_query("someother    REG_SZ    1.0.0.0"), None);
    }

    #[test]
    fn the_install_url_is_the_documented_one() {
        assert_eq!(
            WebView2Runtime::install_url(),
            "https://developer.microsoft.com/microsoft-edge/webview2/"
        );
    }
}

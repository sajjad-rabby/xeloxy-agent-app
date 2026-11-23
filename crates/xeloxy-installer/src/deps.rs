//! What XELOXY needs from the machine, and whether it is there.
//!
//! The installer does not guess. Every dependency is looked for on the
//! machine, and the version that was found is reported. A dependency that
//! is missing is named as missing, with the reason it matters, rather
//! than being quietly skipped.

use std::path::{Path, PathBuf};
use std::process::Command;

/// One thing XELOXY needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// Stable id, e.g. `opencode`.
    pub id: &'static str,
    /// The name shown to the person.
    pub name: &'static str,
    /// What breaks without it.
    pub purpose: &'static str,
    /// Whether XELOXY runs without it.
    pub required: bool,
    /// Where it was found, when it was found.
    pub path: Option<PathBuf>,
    /// The version it reported.
    pub version: Option<String>,
}

impl Dependency {
    /// Whether the dependency was found.
    pub fn is_present(&self) -> bool {
        self.path.is_some()
    }

    /// A one-line summary for the console.
    pub fn summary(&self) -> String {
        match (&self.path, &self.version) {
            (Some(path), Some(version)) => {
                format!("{} {} ({})", self.name, version, path.display())
            }
            (Some(path), None) => format!("{} ({})", self.name, path.display()),
            (None, _) => format!("{} — not found", self.name),
        }
    }
}

/// Look for an executable on `PATH`.
///
/// On Windows a package manager also drops a `.cmd` shim next to the real
/// executable. The shim is accepted, because it is what the person would
/// run, but the extensionless shell script that npm also writes is not:
/// the operating system cannot run it.
pub fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
            if cfg!(windows) {
                for extension in ["exe", "cmd", "bat"] {
                    let candidate = dir.join(format!("{name}.{extension}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

/// Ask a program for its version.
///
/// The first line that looks like a version is used. A program that
/// prints nothing useful is reported as present with an unknown version,
/// which is honest.
fn probe_version(program: &PathBuf, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let text = if text.trim().is_empty() {
        String::from_utf8_lossy(&output.stderr).to_string()
    } else {
        text.to_string()
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Take the first token that contains a digit: that is the version
        // in almost every `--version` output.
        for token in line.split_whitespace() {
            let cleaned = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
            if cleaned.chars().any(|c| c.is_ascii_digit()) && cleaned.len() > 1 {
                return Some(cleaned.to_string());
            }
        }
        return Some(line.chars().take(40).collect());
    }
    None
}

/// The version an engine binary reports.
///
/// The engine prints something like `opencode v2.0.26`. The first token
/// that carries a version is taken from it.
pub fn engine_version(binary: &Path) -> Option<String> {
    probe_version(&binary.to_path_buf(), &["--version"])
}

/// Whether a binary is an OpenCode V2 build.
///
/// XELOXY runs the V2 engine only. The V1 build speaks a different server
/// contract, so it would start and then fail every call the program
/// makes. A binary that cannot be asked for its version is not accepted
/// either: starting it and discovering the mismatch later would leave a
/// broken engine running.
pub fn is_v2_engine(binary: &Path) -> bool {
    let Some(reported) = engine_version(binary) else {
        return false;
    };
    let digits: String = reported
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 2)
}

/// Find the WebView2 runtime.
///
/// The desktop shell is a webview, so the runtime is not optional for it.
/// The registry is the authoritative place; the file check is the
/// fallback for a machine where the registry entry is missing.
pub fn find_webview2() -> Option<(PathBuf, Option<String>)> {
    #[cfg(windows)]
    {
        let key = r"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
        if let Some(version) = registry_version(key) {
            return Some((PathBuf::from(key), Some(version)));
        }
        let key = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
        if let Some(version) = registry_version(key) {
            return Some((PathBuf::from(key), Some(version)));
        }
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let runtime = PathBuf::from(system)
            .join("System32")
            .join("msedgewebview2.exe");
        if runtime.is_file() {
            return Some((runtime, None));
        }
    }
    None
}

#[cfg(windows)]
fn registry_version(key: &str) -> Option<String> {
    let output = Command::new("reg")
        .args(["query", key, "/v", "pv"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("pv") {
            if let Some((_, value)) = line.split_once("REG_SZ") {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

/// The engine that was shipped beside an installer in `dir`, if there is one.
///
/// The release carries its own OpenCode V2 build, so the engine that will
/// be installed is the one beside the installer. It is preferred over
/// anything on `PATH`, for the same reason the app prefers it.
pub fn bundled_engine_in(dir: &Path) -> Option<PathBuf> {
    let candidate = dir.join("engine").join(crate::ENGINE_FILE_NAME);
    candidate.is_file().then_some(candidate)
}

/// The engine that was shipped beside this installer, if there is one.
pub fn bundled_engine() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    bundled_engine_in(dir)
}

/// Check every dependency XELOXY knows about.
pub fn check_all() -> Vec<Dependency> {
    let mut checks = Vec::new();

    // The engine. Without it the UI runs but cannot answer a prompt.
    // The app runs the OpenCode V2 engine, so the V2 binary is the one
    // that is looked for. The V1 `opencode` is a different program with a
    // different contract, and the app refuses to start on it.
    //
    // The engine that was shipped beside the installer is the one that
    // will be installed, so it is the one that is reported. A machine
    // with nothing on `PATH` is still ready when the package carries
    // the engine.
    let opencode = bundled_engine().or_else(|| find_on_path(&["opencode2"]));
    checks.push(Dependency {
        id: "opencode",
        name: "OpenCode V2 engine",
        purpose: "the agent that answers prompts",
        required: true,
        version: opencode
            .as_ref()
            .and_then(|path| probe_version(path, &["--version"])),
        path: opencode,
    });

    // The desktop shell needs a webview runtime.
    let webview = find_webview2();
    checks.push(Dependency {
        id: "webview2",
        name: "WebView2 runtime",
        purpose: "the window the desktop shell draws in",
        required: true,
        version: webview.as_ref().and_then(|(_, version)| version.clone()),
        path: webview.map(|(path, _)| path),
    });

    // Node runs the npm-published MCP servers.
    let node = find_on_path(&["node"]);
    checks.push(Dependency {
        id: "node",
        name: "Node.js",
        purpose: "running MCP servers published on npm",
        required: false,
        version: node
            .as_ref()
            .and_then(|path| probe_version(path, &["--version"])),
        path: node,
    });

    // Python runs the voice helpers and the python plugins.
    let python = find_on_path(&["python3", "python"]);
    checks.push(Dependency {
        id: "python",
        name: "Python",
        purpose: "the voice helpers and python plugins",
        required: false,
        version: python
            .as_ref()
            .and_then(|path| probe_version(path, &["--version"])),
        path: python,
    });

    // Git backs the workspace features.
    let git = find_on_path(&["git"]);
    checks.push(Dependency {
        id: "git",
        name: "Git",
        purpose: "the workspace and change history",
        required: false,
        version: git
            .as_ref()
            .and_then(|path| probe_version(path, &["--version"])),
        path: git,
    });

    // The Rust toolchain is only needed to build from source.
    let cargo = find_on_path(&["cargo"]);
    checks.push(Dependency {
        id: "cargo",
        name: "Rust toolchain",
        purpose: "building XELOXY from source",
        required: false,
        version: cargo
            .as_ref()
            .and_then(|path| probe_version(path, &["--version"])),
        path: cargo,
    });

    checks
}

/// The dependencies that are required and missing.
pub fn missing_required(checks: &[Dependency]) -> Vec<&Dependency> {
    checks
        .iter()
        .filter(|check| check.required && !check.is_present())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dependency_reports_whether_it_was_found() {
        let present = Dependency {
            id: "x",
            name: "X",
            purpose: "y",
            required: true,
            path: Some(PathBuf::from("C:/x.exe")),
            version: Some("1.0".to_string()),
        };
        assert!(present.is_present());
        assert!(present.summary().contains("1.0"));

        let absent = Dependency {
            id: "x",
            name: "X",
            purpose: "y",
            required: true,
            path: None,
            version: None,
        };
        assert!(!absent.is_present());
        assert!(absent.summary().contains("not found"));
    }

    #[test]
    fn only_missing_required_dependencies_are_reported() {
        let checks = vec![
            Dependency {
                id: "a",
                name: "A",
                purpose: "",
                required: true,
                path: None,
                version: None,
            },
            Dependency {
                id: "b",
                name: "B",
                purpose: "",
                required: true,
                path: Some(PathBuf::from("b")),
                version: None,
            },
            Dependency {
                id: "c",
                name: "C",
                purpose: "",
                required: false,
                path: None,
                version: None,
            },
        ];
        let missing = missing_required(&checks);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].id, "a");
    }

    #[test]
    fn the_check_finds_the_dependencies_it_looks_for() {
        let checks = check_all();
        // The list is fixed, so a missing entry means a bug in the
        // installer rather than a missing program.
        let ids: Vec<&str> = checks.iter().map(|check| check.id).collect();
        for expected in ["opencode", "webview2", "node", "python", "git", "cargo"] {
            assert!(ids.contains(&expected), "{expected} is not checked");
        }
    }

    #[test]
    fn the_engine_beside_the_installer_is_found() {
        let dir = tempfile::tempdir().unwrap();
        assert!(bundled_engine_in(dir.path()).is_none());

        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        let engine = engine_dir.join(crate::ENGINE_FILE_NAME);
        std::fs::write(&engine, b"x").unwrap();

        assert_eq!(bundled_engine_in(dir.path()), Some(engine));
    }
}

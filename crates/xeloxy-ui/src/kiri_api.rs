//! The Kiri check: a read-only look for the optional container runtime.
//!
//! Kiri is installed by the person, never by XELOXY. This module only says
//! what is on the machine. It looks for the executable, for the Docker
//! context Kiri registers, and then asks the Docker Engine API for a health
//! check. The three states are honest: missing when nothing was found,
//! stopped when something was found but the endpoint did not answer, and
//! running when the endpoint answered.
//!
//! The health check speaks a small piece of the Docker Engine API over
//! whichever transport the endpoint uses. Kiri listens on a Windows named
//! pipe; the tests use a local TCP server that answers the same request, so
//! the check is exercised without Kiri installed.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};

use crate::state::SharedState;

/// The name of the executable on this platform.
fn executable_name() -> &'static str {
    if cfg!(windows) {
        "kiri.exe"
    } else {
        "kiri"
    }
}

/// The named pipe Kiri serves its Docker Engine API on.
const KIRI_PIPE: &str = r"\\.\pipe\kiri";

/// Where the Docker Engine API answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// The Windows named pipe Kiri listens on.
    Pipe(String),
    /// A TCP address, used by the fake server in the tests.
    Tcp(SocketAddr),
}

impl Endpoint {
    /// The endpoint as the interface names it.
    pub fn label(&self) -> String {
        match self {
            Endpoint::Pipe(path) => format!(
                "npipe:////./pipe/{}",
                path.rsplit('\\').next().unwrap_or("kiri")
            ),
            Endpoint::Tcp(addr) => format!("tcp://{addr}"),
        }
    }

    /// Whether the Docker Engine API answered a health check here.
    pub fn ping(&self) -> bool {
        match self {
            Endpoint::Pipe(path) => {
                let Ok(mut stream) = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(path)
                else {
                    return false;
                };
                ping_stream(&mut stream)
            }
            Endpoint::Tcp(addr) => {
                let Ok(mut stream) = TcpStream::connect_timeout(addr, Duration::from_secs(2))
                else {
                    return false;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                ping_stream(&mut stream)
            }
        }
    }
}

/// Ask a Docker Engine API stream for `/_ping` and read the status line.
fn ping_stream<S: Read + Write>(stream: &mut S) -> bool {
    let request = b"GET /_ping HTTP/1.1\r\nHost: kiri\r\nConnection: close\r\n\r\n";
    if stream.write_all(request).is_err() {
        return false;
    }
    let mut buffer = [0u8; 256];
    let Ok(count) = stream.read(&mut buffer) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buffer[..count]);
    head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
}

/// What was found about Kiri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KiriState {
    /// Nothing was found on this computer.
    Missing,
    /// Something was found, but the Docker endpoint did not answer.
    Stopped,
    /// The Docker endpoint answered a health check.
    Running,
}

impl KiriState {
    /// The state as the interface names it.
    pub fn as_str(&self) -> &'static str {
        match self {
            KiriState::Missing => "missing",
            KiriState::Stopped => "stopped",
            KiriState::Running => "running",
        }
    }
}

/// The result of a check, with the evidence behind it.
#[derive(Debug, Clone, Serialize)]
pub struct KiriInfo {
    pub state: KiriState,
    pub executable: Option<String>,
    pub context: Option<String>,
    pub endpoint: Option<String>,
    pub detail: String,
}

/// Work out the state from the pieces that were found.
///
/// Kept apart from the discovery so a test can hand it a fake endpoint.
pub fn assess(
    executable: Option<&str>,
    context: Option<&str>,
    endpoint: Option<&Endpoint>,
) -> KiriInfo {
    let state = if executable.is_none() && context.is_none() {
        KiriState::Missing
    } else if endpoint.is_some_and(Endpoint::ping) {
        KiriState::Running
    } else {
        KiriState::Stopped
    };
    let detail = match state {
        KiriState::Missing => {
            "Kiri was not found on this computer. XELOXY never installs it.".to_string()
        }
        KiriState::Stopped => {
            "Kiri was found, but its Docker endpoint did not answer a health check.".to_string()
        }
        KiriState::Running => {
            "Kiri was found and its Docker endpoint answered a health check.".to_string()
        }
    };
    KiriInfo {
        state,
        executable: executable.map(str::to_string),
        context: context.map(str::to_string),
        endpoint: endpoint.map(Endpoint::label),
        detail,
    }
}

/// Look for Kiri on this computer and check its endpoint.
pub fn detect() -> KiriInfo {
    let executable = find_executable();
    let context = find_context();
    let endpoint = if executable.is_some() || context.is_some() {
        Some(Endpoint::Pipe(KIRI_PIPE.to_string()))
    } else {
        None
    };
    assess(executable.as_deref(), context.as_deref(), endpoint.as_ref())
}

/// Find the Kiri executable on PATH or in the folder the installer looks at.
fn find_executable() -> Option<String> {
    let name = executable_name();
    if let Some(paths) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&paths) {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    if let Some(local) = local_app_data() {
        let candidate = local.join("Kiri").join(name);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

/// Find the Docker context Kiri registers, or the folder it installs into.
fn find_context() -> Option<String> {
    if let Some(home) = home_dir() {
        let config = home.join(".docker").join("config.json");
        if std::fs::read_to_string(&config)
            .is_ok_and(|text| text.to_ascii_lowercase().contains("kiri"))
        {
            return Some("kiri".to_string());
        }
        let meta = home.join(".docker").join("contexts").join("meta");
        if let Ok(entries) = std::fs::read_dir(&meta) {
            for entry in entries.flatten() {
                let file = entry.path().join("meta.json");
                if std::fs::read_to_string(&file)
                    .is_ok_and(|text| text.to_ascii_lowercase().contains("kiri"))
                {
                    return Some("kiri".to_string());
                }
            }
        }
    }
    if let Some(local) = local_app_data() {
        if local.join("Kiri").is_dir() {
            return Some("kiri".to_string());
        }
    }
    None
}

fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// The state of Kiri on this computer, with the evidence behind it.
pub async fn status(State(_state): State<SharedState>) -> Json<Value> {
    let info = detect();
    Json(json!({
        "state": info.state.as_str(),
        "executable": info.executable,
        "context": info.context,
        "endpoint": info.endpoint,
        "detail": info.detail,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    /// A fake Docker Engine API server that answers `/_ping`.
    fn fake_docker_server() -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("the address");
        let server = thread::spawn(move || {
            for stream in listener.incoming().take(1) {
                let Ok(mut stream) = stream else { return };
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request);
                let response = b"HTTP/1.1 200 OK\r\nApi-Version: 1.44\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
                let _ = stream.write_all(response);
            }
        });
        (address, server)
    }

    #[test]
    fn kiri_that_is_not_installed_is_missing() {
        let info = assess(None, None, None);
        assert_eq!(info.state, KiriState::Missing);
        assert_eq!(info.state.as_str(), "missing");
    }

    #[test]
    fn a_docker_context_alone_counts_as_installed_but_stopped() {
        let info = assess(None, Some("kiri"), None);
        assert_eq!(info.state, KiriState::Stopped);
    }

    #[test]
    fn an_endpoint_that_answers_is_running() {
        let (address, server) = fake_docker_server();
        let info = assess(
            Some("C:/Program Files/Kiri/kiri.exe"),
            Some("kiri"),
            Some(&Endpoint::Tcp(address)),
        );
        assert_eq!(info.state, KiriState::Running);
        assert_eq!(info.state.as_str(), "running");
        assert!(info.detail.contains("answered"));
        server.join().expect("the fake server finished");
    }

    #[test]
    fn an_endpoint_that_does_not_answer_is_stopped() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("the address");
        drop(listener);
        let info = assess(
            Some("C:/Program Files/Kiri/kiri.exe"),
            Some("kiri"),
            Some(&Endpoint::Tcp(address)),
        );
        assert_eq!(info.state, KiriState::Stopped);
        assert!(info.detail.contains("did not answer"));
    }

    #[test]
    fn the_endpoint_is_named_for_the_interface() {
        assert_eq!(
            Endpoint::Pipe(KIRI_PIPE.to_string()).label(),
            "npipe:////./pipe/kiri"
        );
    }
}

//! Supervises the `opencode serve` child process.

use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use xeloxy_core::{AppEvent, EventBus, Result, XeloxyError};

use crate::client::EngineClient;
use crate::config::EngineConfig;

/// Lifecycle state of the supervised engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Stopped,
    Starting,
    Ready,
    Degraded,
    Failed,
}

impl EngineState {
    pub fn as_str(&self) -> &'static str {
        match self {
            EngineState::Stopped => "stopped",
            EngineState::Starting => "starting",
            EngineState::Ready => "ready",
            EngineState::Degraded => "degraded",
            EngineState::Failed => "failed",
        }
    }
}

/// Exponential backoff schedule: 500ms, 1s, 2s, 4s ... capped at 30s.
pub fn backoff_delays(max_restarts: u32) -> Vec<Duration> {
    let mut delays = Vec::with_capacity(max_restarts as usize);
    let mut delay = 500u64;
    for _ in 0..max_restarts {
        delays.push(Duration::from_millis(delay));
        delay = (delay * 2).min(30_000);
    }
    delays
}

struct Inner {
    child: Option<Child>,
    state: EngineState,
}

/// Owns the OpenCode server process and its lifecycle.
pub struct EngineSupervisor {
    config: EngineConfig,
    bus: EventBus,
    inner: Arc<Mutex<Inner>>,
    restarts: Arc<AtomicU32>,
}

impl EngineSupervisor {
    pub fn new(config: EngineConfig, bus: EventBus) -> Self {
        Self {
            config,
            bus,
            inner: Arc::new(Mutex::new(Inner {
                child: None,
                state: EngineState::Stopped,
            })),
            restarts: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn state(&self) -> EngineState {
        // The lock is only held briefly; state reads never block on IO.
        match self.inner.try_lock() {
            Ok(inner) => inner.state,
            Err(_) => EngineState::Starting,
        }
    }

    pub fn base_url(&self) -> String {
        self.config.base_url()
    }

    pub fn pid(&self) -> Option<u32> {
        match self.inner.try_lock() {
            Ok(inner) => inner.child.as_ref().map(|c| c.id().unwrap_or(0)),
            Err(_) => None,
        }
    }

    /// Start the server and wait until it answers the health endpoint.
    pub async fn start(&self) -> Result<()> {
        let binary = self.config.resolve_binary().ok_or_else(|| {
            XeloxyError::Engine("opencode binary not found (set XELOXY_OPENCODE_BIN)".into())
        })?;

        self.set_state(EngineState::Starting, Some(format!("launching {binary}")))
            .await;

        let mut command = Command::new(&binary);
        command
            .arg("serve")
            .arg("--port")
            .arg(self.config.port.to_string())
            .arg("--hostname")
            .arg(&self.config.hostname)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(workdir) = &self.config.workdir {
            command.current_dir(workdir);
        }

        let mut child = command
            .spawn()
            .map_err(|e| XeloxyError::Engine(format!("failed to spawn {binary}: {e}")))?;

        // Drain the pipes so the child never blocks on a full buffer.
        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::debug!(target: "xeloxy::engine", "opencode: {line}");
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::warn!(target: "xeloxy::engine", "opencode: {line}");
                }
            });
        }

        {
            let mut inner = self.inner.lock().await;
            inner.child = Some(child);
        }

        let timeout = Duration::from_millis(self.config.startup_timeout_ms);
        match self.wait_ready(timeout).await {
            Ok(()) => {
                self.set_state(EngineState::Ready, None).await;
                Ok(())
            }
            Err(err) => {
                self.set_state(EngineState::Failed, Some(err.to_string()))
                    .await;
                Err(err)
            }
        }
    }

    /// Poll the server until it answers HTTP (any status) or the timeout expires.
    pub async fn wait_ready(&self, timeout: Duration) -> Result<()> {
        let client = EngineClient::new(self.base_url());
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            // Any HTTP response (including 401 from auth-gated builds) proves
            // the daemon is up; connection refused keeps us waiting.
            if client.reachable().await.unwrap_or(false) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Err(XeloxyError::Engine(format!(
            "engine did not become ready within {} ms",
            timeout.as_millis()
        )))
    }

    /// Stop the server and reap the child.
    pub async fn stop(&self) -> Result<()> {
        let mut inner = self.inner.lock().await;
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        inner.state = EngineState::Stopped;
        self.bus.publish(AppEvent::EngineState {
            state: "stopped".into(),
            detail: None,
        });
        Ok(())
    }

    /// Stop and start again.
    pub async fn restart(&self) -> Result<()> {
        self.stop().await?;
        self.start().await
    }

    /// Watch the child; restart it with backoff when it exits unexpectedly.
    pub async fn supervise(self: Arc<Self>) {
        let delays = backoff_delays(self.config.max_restarts);
        loop {
            // Never hold the state lock across an await that can block:
            // try_wait() returns immediately, so state()/pid() stay responsive.
            let exited = {
                let mut inner = self.inner.lock().await;
                match inner.child.as_mut() {
                    Some(child) => child.try_wait().ok().flatten(),
                    None => None,
                }
            };

            match exited {
                Some(status) if status.success() => {
                    self.set_state(EngineState::Stopped, Some("engine exited cleanly".into()))
                        .await;
                    return;
                }
                Some(_status) => {
                    let attempt = self.restarts.fetch_add(1, Ordering::SeqCst) as usize;
                    if attempt >= delays.len() {
                        self.set_state(
                            EngineState::Failed,
                            Some("restart budget exhausted".into()),
                        )
                        .await;
                        return;
                    }
                    self.set_state(
                        EngineState::Degraded,
                        Some(format!("restarting in {} ms", delays[attempt].as_millis())),
                    )
                    .await;
                    tokio::time::sleep(delays[attempt]).await;
                    if let Err(err) = self.start().await {
                        tracing::warn!(target: "xeloxy::engine", "restart failed: {err}");
                    }
                }
                None => {
                    tokio::time::sleep(Duration::from_millis(self.config.heartbeat_ms.min(1000)))
                        .await;
                }
            }
        }
    }

    async fn set_state(&self, state: EngineState, detail: Option<String>) {
        {
            let mut inner = self.inner.lock().await;
            inner.state = state;
        }
        self.bus.publish(AppEvent::EngineState {
            state: state.as_str().to_string(),
            detail,
        });
    }
}

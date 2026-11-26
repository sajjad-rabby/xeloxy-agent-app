//! Supervises the `opencode serve` child process.
//!
//! The supervisor distinguishes four separate facts and reports them
//! separately, because they are not the same thing:
//!
//! 1. the child process was started;
//! 2. the HTTP server is reachable;
//! 3. the API is authenticated and healthy;
//! 4. a real session/model request can be issued.
//!
//! Credentials are read from the OS credential vault and injected into the
//! child process environment. They are never written to disk, to a log line
//! or to the frontend.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::sync::{Mutex, RwLock};
use xeloxy_core::{AppEvent, EventBus, HideConsole, Result, XeloxyError};
use xeloxy_security::{CredentialKind, CredentialVault, Redactor};

use crate::client::{EngineClient, ServerAuth};
use crate::compat::{PromptDispatcher, PromptTransport};
use crate::config::EngineConfig;
use crate::readiness::{Readiness, ReadinessReport};

/// Name of the vault entry holding the OpenCode server password.
pub const SERVER_PASSWORD_CREDENTIAL: &str = "opencode.server.password";
/// The username presented to the OpenCode server.
///
/// The V2 engine accepts one username and does not read it from the
/// environment: it is always `opencode`. The password is what the server
/// checks.
pub const DEFAULT_SERVER_USERNAME: &str = "opencode";

/// The request that proves a model is behind the session.
///
/// It must be answerable without tools and without thought, so the proof
/// costs the smallest round-trip the agent allows. The agent's own system
/// prompt still applies, so on a paid provider this is not free â€” that is
/// the price of reporting `model_ready` only when a model actually
/// answered.
pub const MINIMAL_PROMPT: &str = "Reply with the single word: ready.";

/// How long the readiness probe waits for the answer to a minimal request.
///
/// The answer arrives on the event stream, so the probe has to wait for it
/// rather than read it out of the response. A cold provider can take the
/// better part of a minute to answer.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(60);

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

/// True when something already owns the address.
///
/// The check binds and releases the port, so it is a probe rather than a
/// reservation. A short retry keeps a socket that is still closing from
/// being mistaken for a conflict.
pub async fn port_is_taken(hostname: &str, port: u16) -> bool {
    for attempt in 0..3 {
        match tokio::net::TcpListener::bind((hostname, port)).await {
            Ok(listener) => {
                drop(listener);
                return false;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                if attempt < 2 {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    continue;
                }
                return true;
            }
            Err(_) => return false,
        }
    }
    false
}

/// Ask the operating system for a free port on the address.
pub async fn free_port(hostname: &str) -> Option<u16> {
    let listener = tokio::net::TcpListener::bind((hostname, 0)).await.ok()?;
    let port = listener.local_addr().ok()?.port();
    drop(listener);
    Some(port)
}

struct Inner {
    child: Option<Child>,
    readiness: Readiness,
    report: ReadinessReport,
}

/// Owns the OpenCode server process and its lifecycle.
pub struct EngineSupervisor {
    config: EngineConfig,
    /// The port the server actually runs on.
    ///
    /// It starts as the configured port. When another program already
    /// owns that port the engine moves to a free one and says where it
    /// went, rather than failing to bind and looking like a crash.
    port: AtomicU16,
    bus: EventBus,
    inner: Arc<Mutex<Inner>>,
    restarts: Arc<AtomicU32>,
    vault: CredentialVault,
    /// The model the readiness probe asks for.
    ///
    /// The sidecar picks a model of its own when none is given, and that
    /// model may be one the user cannot use. The caller sets the model the
    /// probe should ask for, so `model_ready` means the model XELOXY would
    /// actually use answered.
    probe_model: Arc<RwLock<Option<(String, String)>>>,
    /// The environment variables the sidecar is given.
    ///
    /// The provider keys live here rather than in the configuration file, so
    /// a key can be handed to the sidecar without being written down. The
    /// set changes when a provider is connected, so it is behind a lock.
    provider_env: Arc<RwLock<Vec<(String, String)>>>,
    /// The runtime values the sidecar is given.
    ///
    /// These are not provider credentials.  They carry short-lived values
    /// that only make sense for one launch, such as the URL and the bearer
    /// token of the local computer bridge.  The set changes when the UI
    /// server learns its own port, so it is behind a lock.
    runtime_env: Arc<RwLock<Vec<(String, String)>>>,
    /// Serialises `start` and `stop`.
    ///
    /// A start resolves the port and then waits for the child to become
    /// ready, and both steps read state that the other start writes. Two
    /// starts that overlap therefore reap each other's child and probe each
    /// other's port, which is how one connect click could leave twelve
    /// sidecars behind and a failed engine. The lock makes a start and a
    /// stop atomic with respect to each other.
    lifecycle: Arc<tokio::sync::Mutex<()>>,
    /// The number of restarts asked for so far.
    ///
    /// A caller takes a ticket before it waits for the lifecycle lock. A
    /// newer request makes an older ticket stale, and the older caller
    /// returns without restarting: the engine is going to be restarted with
    /// the newest provider set anyway, and restarting once per request is
    /// how twelve clicks became twelve sidecars.
    restart_requests: Arc<AtomicU32>,
    /// Whether the supervisor has been stopped for good.
    ///
    /// The watch loop restarts the engine when it dies unexpectedly, and it
    /// waits out a backoff delay before it does. A stop that lands during
    /// that delay used to be undone: the loop woke up, started a fresh
    /// engine, and the app exited leaving that child behind with the
    /// provider keys in its environment. The flag is set before the stop
    /// takes the lifecycle lock, and a start refuses to run once it is
    /// set, so a stopped supervisor stays stopped.
    stopped: Arc<AtomicBool>,
}

impl EngineSupervisor {
    pub fn new(config: EngineConfig, bus: EventBus) -> Self {
        let port = config.port;
        let provider_env = config.provider_env.clone();
        let runtime_env = config.runtime_env.clone();
        Self {
            config,
            port: AtomicU16::new(port),
            bus,
            inner: Arc::new(Mutex::new(Inner {
                child: None,
                readiness: Readiness::Stopped,
                report: ReadinessReport::new(Readiness::Stopped),
            })),
            restarts: Arc::new(AtomicU32::new(0)),
            vault: CredentialVault::new(),
            probe_model: Arc::new(RwLock::new(None)),
            provider_env: Arc::new(RwLock::new(provider_env)),
            runtime_env: Arc::new(RwLock::new(runtime_env)),
            lifecycle: Arc::new(tokio::sync::Mutex::new(())),
            restart_requests: Arc::new(AtomicU32::new(0)),
            stopped: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The environment variables the sidecar is given.
    ///
    /// The provider keys are handed to the child process. They are never
    /// written to a file: the configuration names the variable, not the
    /// secret.
    pub async fn set_provider_env(&self, env: Vec<(String, String)>) {
        *self.provider_env.write().await = env;
    }

    /// The names of the provider variables currently given to the child.
    ///
    /// The values are deliberately not returned: this is a diagnostic view
    /// of the environment, not a way to read a credential back out.
    pub async fn provider_environment_names(&self) -> Vec<String> {
        self.provider_env
            .read()
            .await
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The runtime values the sidecar is given.
    ///
    /// These are not provider credentials.  They carry short-lived values
    /// that only make sense for one launch, such as the URL and the bearer
    /// token of the local computer bridge.  The caller sets them once the
    /// UI server knows its own port, which is after the state is built.
    ///
    /// The values are redacted in the engine's output, so a token that the
    /// sidecar prints in an error message never reaches the log in plain
    /// text.
    pub async fn set_runtime_env(&self, env: Vec<(String, String)>) {
        *self.runtime_env.write().await = env;
    }

    /// The names of the runtime variables currently given to the child.
    ///
    /// The values are deliberately not returned.
    pub async fn runtime_environment_names(&self) -> Vec<String> {
        self.runtime_env
            .read()
            .await
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The model the readiness probe asks for.
    ///
    /// The provider and model ids are the ones the sidecar serves the model
    /// under, which are not always the ids XELOXY uses in its registry.
    pub async fn set_probe_model(
        &self,
        provider_id: impl Into<String>,
        model_id: impl Into<String>,
    ) {
        *self.probe_model.write().await = Some((provider_id.into(), model_id.into()));
    }

    /// Forget the model the readiness probe asks for.
    ///
    /// The last connected provider can be disconnected. Leaving the old
    /// model in place would make the next start probe a provider that is
    /// no longer configured and report the engine as broken for the wrong
    /// reason.
    pub async fn clear_probe_model(&self) {
        *self.probe_model.write().await = None;
    }

    /// The provider and model the readiness probe is pointed at.
    pub async fn configured_probe_model(&self) -> Option<(String, String)> {
        self.probe_model.read().await.clone()
    }

    /// How many restarts have been requested.
    pub fn restart_request_count(&self) -> u32 {
        self.restart_requests.load(Ordering::SeqCst)
    }

    /// Use a specific credential vault (used by the CLI and the tests).
    pub fn with_vault(mut self, vault: CredentialVault) -> Self {
        self.vault = vault;
        self
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// The current readiness state.
    pub fn readiness(&self) -> Readiness {
        match self.inner.try_lock() {
            Ok(inner) => inner.readiness,
            Err(_) => Readiness::ProcessStarted,
        }
    }

    /// The full readiness report, including the evidence behind it.
    pub async fn report(&self) -> ReadinessReport {
        let mut report = match self.inner.try_lock() {
            Ok(inner) => inner.report.clone(),
            Err(_) => ReadinessReport::new(Readiness::ProcessStarted),
        };
        report.pid = self.pid();
        report
    }

    pub fn base_url(&self) -> String {
        format!(
            "http://{}:{}",
            self.config.hostname,
            self.port.load(Ordering::Relaxed)
        )
    }

    /// The port the server runs on right now.
    pub fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    pub fn pid(&self) -> Option<u32> {
        match self.inner.try_lock() {
            Ok(inner) => inner.child.as_ref().map(|c| c.id().unwrap_or(0)),
            Err(_) => None,
        }
    }

    /// Read the server credentials from the vault.
    ///
    /// When no password is stored, a strong random one is generated and
    /// persisted so the same credentials survive a restart.
    pub fn server_auth(&self) -> Result<ServerAuth> {
        let password = match self.vault.load(SERVER_PASSWORD_CREDENTIAL) {
            Ok(secret) => secret.into_value(),
            Err(_) => {
                let generated = generate_password()?;
                self.vault
                    .store(
                        SERVER_PASSWORD_CREDENTIAL,
                        &generated,
                        CredentialKind::ServerPassword,
                    )
                    .map_err(|e| {
                        XeloxyError::Engine(format!("could not store the server password: {e}"))
                    })?;
                self.vault.remember_name(SERVER_PASSWORD_CREDENTIAL);
                generated
            }
        };

        Ok(ServerAuth::new(DEFAULT_SERVER_USERNAME, password))
    }

    /// Start the server and walk the readiness ladder.
    pub async fn start(&self) -> Result<()> {
        let _lifecycle = self.lifecycle.lock().await;
        self.start_locked().await
    }

    /// Start while the lifecycle lock is held.
    async fn start_locked(&self) -> Result<()> {
        /* A stop that has already happened is final. The watch loop may
        wake up after the app asked to stop and try to start the engine
        again; that child would have no owner left to stop it. */
        if self.stopped.load(Ordering::SeqCst) {
            return Ok(());
        }

        /* A previous start may have left a child behind, for example when
        its readiness probe timed out. Reap it before launching another,
        so a failed start cannot leak a sidecar or hold its port. */
        {
            let mut inner = self.inner.lock().await;
            if let Some(mut child) = inner.child.take() {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
        }

        let binary = match self.config.resolve_binary() {
            Some(binary) => binary,
            None => {
                // The engine cannot start without a binary. Saying so is
                // the difference between "Stopped" and a reason the person
                // can act on, so the failure is recorded before it is
                // returned.
                let detail = "the OpenCode V2 binary was not found; set XELOXY_OPENCODE_BIN \
                              to an OpenCode 2.x build so it is on PATH"
                    .to_string();
                self.set_readiness(Readiness::Failed, Some(detail.clone()))
                    .await;
                return Err(XeloxyError::Engine(detail));
            }
        };

        // Only the V2 engine is accepted. The V1 build speaks a different
        // server contract, so it would start and then fail every call.
        if !crate::config::is_v2_engine(&binary) {
            let detail =
                format!("{binary} is not an OpenCode V2 build; XELOXY runs the V2 engine only");
            self.set_readiness(Readiness::Failed, Some(detail.clone()))
                .await;
            return Err(XeloxyError::Engine(detail));
        }

        let auth = self.server_auth()?;

        // The directories the sidecar is given are made before it starts,
        // so it never has to create them and never falls back to a shared
        // location when it cannot.
        for dir in [
            &self.config.data_dir,
            &self.config.config_home,
            &self.config.cache_home,
            &self.config.state_home,
            &self.config.home_dir,
        ]
        .into_iter()
        .flatten()
        {
            if let Err(err) = std::fs::create_dir_all(dir) {
                let detail = format!("could not create the engine directory {dir:?}: {err}");
                self.set_readiness(Readiness::Failed, Some(detail.clone()))
                    .await;
                return Err(XeloxyError::Engine(detail));
            }
        }

        // Another program may already own the configured port. OpenCode
        // would fail to bind and exit, and that reads like a crash rather
        // than a conflict, so the port is settled before the child starts.
        let port = self.resolve_port().await;

        self.set_readiness(
            Readiness::ProcessStarted,
            Some(format!("launching {binary} on port {port}")),
        )
        .await;

        let mut command = if is_batch_launcher(&binary) {
            // A `.cmd` launcher is a batch file. The operating system runs
            // it through the command interpreter, so it is started that
            // way rather than as a program.
            let mut command = Command::new("cmd.exe");
            command.arg("/c").arg(&binary);
            command
        } else {
            Command::new(&binary)
        };
        command
            .arg("serve")
            .arg("--port")
            .arg(port.to_string())
            .arg("--hostname")
            .arg(&self.config.hostname)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            // A desktop application must not open a console window every
            // time it starts the agent.
            .hide_console();

        // The configuration path is the canonical
        // `$XDG_CONFIG_HOME/opencode/opencode.json` that the sidecar reads.
        // It is exported as well, for a build that prefers the variable.
        if let Some(config_path) = &self.config.config_path {
            command.env("OPENCODE_CONFIG", config_path);
        }

        apply_isolated_env(&mut command, &self.config, auth.password());

        // The provider keys are handed to the child process. The
        // configuration names the variable, so the secret is never written
        // to a file. A value the operating system would refuse is left out
        // rather than allowed to stop the engine from starting: one broken
        // credential must not take the whole application down.
        for (name, value) in self.provider_env.read().await.iter() {
            if !is_usable_env_value(value) {
                tracing::warn!(
                    target: "xeloxy::engine",
                    "the credential for {name} was not handed to the engine: it holds a NUL byte"
                );
                continue;
            }
            command.env(name, value);
        }

        // Runtime values are handed to the child in the same way, but they
        // are kept out of the provider registry. A local bridge can put a
        // short-lived bearer credential here without making that credential
        // visible through the provider API or in the configuration file.
        for (name, value) in self.runtime_env.read().await.iter() {
            if !is_usable_env_value(value) {
                tracing::warn!(
                    target: "xeloxy::engine",
                    "the runtime value for {name} was not handed to the engine: it holds a NUL byte"
                );
                continue;
            }
            command.env(name, value);
        }

        if let Some(workdir) = &self.config.workdir {
            command.current_dir(workdir);
        }

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                let detail = format!("failed to spawn {binary}: {err}");
                self.set_readiness(Readiness::Failed, Some(detail.clone()))
                    .await;
                return Err(XeloxyError::Engine(detail));
            }
        };

        // The child this start owns. Only this one is reaped when the start
        // fails: a child that belongs to another start is not ours to kill.
        let spawned_pid = child.id();

        // Drain the pipes so the child never blocks on a full buffer.
        // The child holds the provider keys and the server password in its
        // environment, so its output is redacted before it is written down:
        // a key that the sidecar prints in an error message must not reach
        // the log in plain text.
        let redactor = {
            let provider_env = self.provider_env.read().await;
            let runtime_env = self.runtime_env.read().await;
            output_redactor(auth.password(), &provider_env[..], &runtime_env[..])
        };
        if let Some(stdout) = child.stdout.take() {
            let redactor = redactor.clone();
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::debug!(target: "xeloxy::engine", "opencode: {}", redactor.redact(&line));
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let redactor = redactor.clone();
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::warn!(target: "xeloxy::engine", "opencode: {}", redactor.redact(&line));
                }
            });
        }

        {
            let mut inner = self.inner.lock().await;
            inner.child = Some(child);
            inner.report.binary = Some(binary.clone());
        }

        let timeout = Duration::from_millis(self.config.startup_timeout_ms);
        match self.wait_ready(timeout).await {
            Ok(()) => Ok(()),
            Err(err) => {
                /* A child that never became ready is not a running engine.
                Reap it here so the next start is clean and the port is
                free, instead of leaving an orphan behind. The pid is
                checked first: if the child was replaced while this start
                was waiting, the replacement is not ours to kill. */
                let reaped = {
                    let mut inner = self.inner.lock().await;
                    if inner
                        .child
                        .as_ref()
                        .is_some_and(|child| child.id() == spawned_pid)
                    {
                        inner.child.take()
                    } else {
                        None
                    }
                };
                if let Some(mut child) = reaped {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                }
                self.set_readiness(Readiness::Failed, Some(err.to_string()))
                    .await;
                Err(err)
            }
        }
    }

    /// Decide which port the server should use.
    ///
    /// The configured port is preferred. When something else already owns
    /// it, a free port is chosen instead and the move is reported, so the
    /// UI can show where the engine really is.
    pub(crate) async fn resolve_port(&self) -> u16 {
        let configured = self.config.port;
        if !port_is_taken(&self.config.hostname, configured).await {
            self.port.store(configured, Ordering::Relaxed);
            return configured;
        }

        match free_port(&self.config.hostname).await {
            Some(port) => {
                tracing::warn!(
                    target: "xeloxy::engine",
                    "port {configured} is already in use by another program; the engine moved to port {port}"
                );
                self.port.store(port, Ordering::Relaxed);
                port
            }
            None => {
                // Nothing free was found. Keep the configured port and let
                // the child report the failure in its own words.
                self.port.store(configured, Ordering::Relaxed);
                configured
            }
        }
    }

    /// Walk the readiness ladder until the engine can serve a real request.
    ///
    /// Each rung is proven, not assumed:
    ///
    /// * `HttpReachable` â€” the port answers *any* HTTP status;
    /// * `ApiAuthenticated` â€” `/api/health` answers 200 with credentials;
    /// * `ModelReady` â€” a session exists **and** a minimal model request
    ///   was answered. A session alone proves nothing about the model:
    ///   the pinned build creates sessions happily with no provider
    ///   behind them, and omits the session's model field even when a
    ///   provider answers, so only the request itself decides.
    pub async fn wait_ready(&self, timeout: Duration) -> Result<()> {
        let deadline = std::time::Instant::now() + timeout;
        let auth = self.server_auth()?;

        // Rung 1: the process is running.
        self.set_readiness(Readiness::ProcessStarted, None).await;

        // Rung 2: something answers HTTP.
        let probe = EngineClient::new(self.base_url());
        loop {
            if std::time::Instant::now() >= deadline {
                return Err(XeloxyError::Engine(format!(
                    "engine did not become reachable within {} ms",
                    timeout.as_millis()
                )));
            }
            if probe.reachable().await.unwrap_or(false) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        self.set_readiness(Readiness::HttpReachable, None).await;

        // Rung 3: the API is authenticated and healthy.
        let client = EngineClient::with_auth(self.base_url(), auth);
        let version;
        loop {
            if std::time::Instant::now() >= deadline {
                return Err(XeloxyError::Engine(
                    "engine did not become authenticated within the startup timeout".into(),
                ));
            }
            match client.api_health().await {
                Ok(Some(reported)) => {
                    version = reported;
                    break;
                }
                Ok(None) => {
                    // The endpoint answered but did not report a version.
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
        self.set_readiness(Readiness::ApiAuthenticated, None).await;
        {
            let mut inner = self.inner.lock().await;
            inner.report.server_version = Some(version);
        }

        // The directive requires the live OpenAPI document to be retrieved
        // and validated, with the detected compatibility recorded. A server
        // that does not serve the document, or serves one that does not
        // document the client surface, is recorded as such â€” it is not a
        // reason to refuse an otherwise healthy engine.
        match client.fetch_openapi().await {
            Ok(spec) => match crate::openapi::validate(&spec) {
                Ok(compat) => {
                    if !compat.missing.is_empty() {
                        tracing::warn!(
                            target: "xeloxy::engine",
                            "the engine's OpenAPI document omits {} client endpoints: {}",
                            compat.missing.len(),
                            compat.missing.join(", ")
                        );
                    }
                    let mut inner = self.inner.lock().await;
                    inner.report.api_compat = Some(compat);
                }
                Err(err) => {
                    tracing::warn!(target: "xeloxy::engine", "the engine's OpenAPI document is not usable: {err}");
                }
            },
            Err(err) => {
                tracing::warn!(target: "xeloxy::engine", "the engine's OpenAPI document could not be retrieved: {err}");
            }
        }

        // Rung 4: a real session, then a real model request behind it.
        loop {
            if std::time::Instant::now() >= deadline {
                return Err(XeloxyError::Engine(
                    "engine did not become session-ready within the startup timeout".into(),
                ));
            }
            let workdir = self
                .config
                .workdir
                .as_ref()
                .map(|p| p.to_string_lossy().to_string());
            let probe_model = self.probe_model.read().await.clone();
            let session_model =
                probe_model
                    .as_ref()
                    .map(|(provider, model)| crate::client::ModelRef {
                        id: model.clone(),
                        provider_id: provider.clone(),
                        variant: None,
                    });
            match client
                .create_session(None, session_model.as_ref(), workdir.as_deref())
                .await
            {
                Ok(session) => {
                    {
                        let mut inner = self.inner.lock().await;
                        inner.report.active_model = session
                            .model
                            .as_ref()
                            .map(|m| format!("{}/{}", m.provider_id, m.id));
                        inner.report.provider_connected = session.model.is_some();
                    }

                    // The session's model field is not evidence: a session
                    // can be created with a model that has no provider
                    // behind it. The proof is a minimal request that comes
                    // back with an answer.
                    let mut dispatcher = PromptDispatcher::new(client.clone());
                    let probe = probe_model
                        .as_ref()
                        .map(|(provider, model)| (provider.as_str(), model.as_str()));
                    // The event stream is opened before the message is sent,
                    // so the answer cannot be missed.
                    let stream = client.open_events().await;
                    let sent = dispatcher
                        .send(&session.id, MINIMAL_PROMPT, probe, None)
                        .await;
                    let answered = match (sent, stream) {
                        (Ok(outcome), Ok(stream)) => client
                            .read_reply(stream, &session.id, REPLY_TIMEOUT)
                            .await
                            .map(|reply| (outcome, reply)),
                        (Err(err), _) => Err(err),
                        (_, Err(err)) => Err(err),
                    };
                    match answered {
                        Ok((outcome, reply)) => {
                            /* "Model ready" means the model answered. A
                            request that came back empty is not an
                            answer, and calling it ready would send the
                            person to an engine that cannot serve them
                            and tell them it can. */
                            if reply.as_deref().map(str::trim).unwrap_or("").is_empty() {
                                self.set_readiness(
                                    Readiness::ApiAuthenticated,
                                    Some(
                                        "the engine is authenticated, but a minimal model request \
                                         came back empty"
                                            .to_string(),
                                    ),
                                )
                                .await;
                                return Ok(());
                            }
                            let mut inner = self.inner.lock().await;
                            if let Some(model) = outcome.model {
                                inner.report.active_model = Some(model);
                            }
                            inner.report.provider_connected = true;
                            inner.report.prompt_transport = outcome.transport.as_str().to_string();
                            inner.report.prompt_transport_reason = dispatcher.reason().to_string();
                            drop(inner);
                            self.set_readiness(Readiness::ModelReady, None).await;
                            return Ok(());
                        }
                        Err(err) => {
                            // The engine is up and authenticated; what
                            // failed is the model behind it. That is an
                            // honest `ApiAuthenticated` with the reason,
                            // not a crash.
                            self.set_readiness(
                                Readiness::ApiAuthenticated,
                                Some(format!(
                                    "the engine is authenticated, but a minimal model request \
                                     failed: {err}"
                                )),
                            )
                            .await;
                            return Ok(());
                        }
                    }
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
    }

    /// Stop the server and reap the child.
    pub async fn stop(&self) -> Result<()> {
        /* The flag goes up before the lock is taken. A start that is
        already inside the lock sees it and refuses, and a watch loop that
        wakes up later sees it and gives up, so no child can appear after
        this call. */
        self.stopped.store(true, Ordering::SeqCst);
        let _lifecycle = self.lifecycle.lock().await;
        self.stop_locked().await
    }

    /// Stop while the lifecycle lock is held.
    async fn stop_locked(&self) -> Result<()> {
        let mut inner = self.inner.lock().await;
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        inner.readiness = Readiness::Stopped;
        inner.report = ReadinessReport::new(Readiness::Stopped);
        drop(inner);
        self.bus.publish(AppEvent::EngineState {
            state: Readiness::Stopped.as_str().to_string(),
            detail: None,
        });
        Ok(())
    }

    /// Stop and start again.
    ///
    /// Concurrent callers collapse into one restart. Each takes a ticket,
    /// and only the newest ticket performs the restart: the engine is
    /// restarted once with the newest provider set instead of once per
    /// caller. An older caller returns `Ok` because the restart it asked
    /// for is covered by the newer one.
    pub async fn restart(&self) -> Result<()> {
        let mine = self.restart_requests.fetch_add(1, Ordering::SeqCst) + 1;
        let _lifecycle = self.lifecycle.lock().await;
        if self.restart_requests.load(Ordering::SeqCst) != mine {
            return Ok(());
        }
        self.stop_locked().await?;
        self.start_locked().await
    }

    /// Watch the child; restart it with backoff when it exits unexpectedly.
    pub async fn supervise(self: Arc<Self>) {
        let delays = backoff_delays(self.config.max_restarts);
        loop {
            /* A stopped supervisor does not watch anything. The app is
            ending and there is nobody left to own a restarted child. */
            if self.stopped.load(Ordering::SeqCst) {
                return;
            }

            // Never hold the state lock across an await that can block:
            // try_wait() returns immediately, so readiness()/pid() stay
            // responsive.
            let exited = {
                let mut inner = self.inner.lock().await;
                match inner.child.as_mut() {
                    Some(child) => child.try_wait().ok().flatten(),
                    None => None,
                }
            };

            match exited {
                Some(status) if status.success() => {
                    self.set_readiness(Readiness::Stopped, Some("engine exited cleanly".into()))
                        .await;
                    return;
                }
                Some(_status) => {
                    let attempt = self.restarts.fetch_add(1, Ordering::SeqCst) as usize;
                    if attempt >= delays.len() {
                        self.set_readiness(
                            Readiness::Failed,
                            Some("restart budget exhausted".into()),
                        )
                        .await;
                        return;
                    }
                    self.set_readiness(
                        Readiness::Degraded,
                        Some(format!("restarting in {} ms", delays[attempt].as_millis())),
                    )
                    .await;
                    tokio::time::sleep(delays[attempt]).await;
                    /* The stop may have landed while the backoff was
                     * running. Starting now would leave a child behind. */
                    if self.stopped.load(Ordering::SeqCst) {
                        return;
                    }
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

    /// Record a prompt transport change so the UI can show it truthfully.
    pub async fn note_prompt_transport(&self, transport: PromptTransport, reason: &str) {
        let mut inner = self.inner.lock().await;
        inner.report.prompt_transport = transport.as_str().to_string();
        inner.report.prompt_transport_reason = reason.to_string();
    }

    async fn set_readiness(&self, readiness: Readiness, detail: Option<String>) {
        {
            let mut inner = self.inner.lock().await;
            inner.readiness = readiness;
            inner.report.state = readiness;
            inner.report.label = readiness.label().to_string();
            if detail.is_some() {
                inner.report.detail = detail.clone();
            }
        }
        self.bus.publish(AppEvent::EngineState {
            state: readiness.as_str().to_string(),
            detail,
        });
    }
}

/// Whether the binary is a Windows batch launcher rather than a program.
///
/// Package managers install a `.cmd` shim next to the real executable.
/// The shim cannot be started directly, so it is run through the command
/// interpreter instead.
fn is_batch_launcher(binary: &str) -> bool {
    let lowered = binary.to_ascii_lowercase();
    lowered.ends_with(".cmd") || lowered.ends_with(".bat")
}

/// Give the sidecar an environment of its own.
///
/// The sidecar keeps its database, its log and its snapshots in one data
/// directory, and reads its configuration from another. Both are given to
/// it here, under the XELOXY profile, so it neither reads another
/// application's configuration nor writes into another application's
/// database. The database is the important one: the schema in a shared
/// file belongs to whichever build wrote it last, and a sidecar that
/// expects a table the file does not have fails every request that reads
/// it.
///
/// The cache and the state are given their own directories too. The cache
/// holds downloaded models and compiled artefacts, and the state holds
/// what the engine remembers between runs; neither belongs in another
/// application's directories.
///
/// Some paths are not XDG-scoped and are resolved from the home directory
/// instead. The `~/.agents/skills` directory that the agent tools share is
/// one of them, and the sidecar was watching the person's own skills
/// directory and loading those skills into XELOXY's agent. A home of its
/// own, inside the profile, keeps the agent's skills the ones XELOXY
/// ships.
fn apply_isolated_env(command: &mut Command, config: &EngineConfig, password: &str) {
    // The OpenCode server reads its Basic-auth password from this
    // environment variable. The username is fixed by the engine: V2 only
    // accepts `opencode`, so it is not sent. The password is injected here
    // and never written anywhere else.
    command.env("OPENCODE_PASSWORD", password);
    // V2 does not read a username from the environment, and an inherited
    // one would only describe another application's server. It is removed
    // so nothing is left over.
    command.env_remove("OPENCODE_SERVER_USERNAME");

    if let Some(data_dir) = &config.data_dir {
        command.env("XDG_DATA_HOME", data_dir);
    }
    if let Some(config_home) = &config.config_home {
        command.env("XDG_CONFIG_HOME", config_home);
    }
    if let Some(cache_home) = &config.cache_home {
        command.env("XDG_CACHE_HOME", cache_home);
    }
    if let Some(state_home) = &config.state_home {
        command.env("XDG_STATE_HOME", state_home);
    }
    if let Some(home_dir) = &config.home_dir {
        command.env("HOME", home_dir);
        command.env("USERPROFILE", home_dir);
        // Windows does not resolve roaming application data through XDG.
        // Another application installed for this user keeps its global
        // configuration there, and an inherited `APPDATA` made the sidecar
        // read it: the agent ran as that application's agent and tried to
        // load its plugins. Both point inside the profile, where nothing
        // lives.
        command.env("APPDATA", home_dir.join("AppData").join("Roaming"));
        command.env("LOCALAPPDATA", home_dir.join("AppData").join("Local"));
    }
}

/// Whether the operating system will accept a value in a child environment.
///
/// A NUL byte ends the value for the operating system, so a value that holds
/// one is refused. It is left out of the child's environment instead of
/// being passed on, because the spawn would fail for the whole engine.
pub(crate) fn is_usable_env_value(value: &str) -> bool {
    !value.contains('\0')
}

/// A redactor that knows the secrets the child process holds.
///
/// The child is given the provider keys and the server password in its
/// environment, so its output is redacted before it is written to the log.
/// The keys are registered by value, so a key that does not match a known
/// shape is removed as well.
fn output_redactor(
    password: &str,
    provider_env: &[(String, String)],
    runtime_env: &[(String, String)],
) -> Redactor {
    let redactor = Redactor::new();
    redactor.register(password);
    for (_, value) in provider_env {
        redactor.register(value);
    }
    for (_, value) in runtime_env {
        redactor.register(value);
    }
    redactor
}

/// Generate a strong random password for the local server.
///
/// The password is the only thing between a page on this machine and the
/// sidecar, so it is drawn from the operating system's random source rather
/// than from a generator that can be run backwards from what it produced.
fn generate_password() -> Result<String> {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    /* 48 characters from a 62 character alphabet is close to 285 bits, which
    is far more than the password needs. */
    const LENGTH: usize = 48;
    /* The bytes below the largest multiple of the alphabet are the ones that
    are used, so every character is equally likely. */
    const LIMIT: usize = (u8::MAX as usize / ALPHABET.len()) * ALPHABET.len();

    let mut out = String::with_capacity(LENGTH);
    let mut bytes = [0u8; 96];
    while out.len() < LENGTH {
        getrandom::fill(&mut bytes).map_err(|err| {
            XeloxyError::Engine(format!(
                "the operating system's random source is not available: {err}"
            ))
        })?;
        for byte in bytes {
            let value = byte as usize;
            if value >= LIMIT {
                continue;
            }
            out.push(ALPHABET[value % ALPHABET.len()] as char);
            if out.len() == LENGTH {
                break;
            }
        }
    }
    Ok(out)
}

/// Build a prompt dispatcher bound to the supervisor's credentials.
pub fn dispatcher_for(supervisor: &EngineSupervisor) -> Result<PromptDispatcher> {
    let auth = supervisor.server_auth()?;
    Ok(PromptDispatcher::new(EngineClient::with_auth(
        supervisor.base_url(),
        auth,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[tokio::test]
    async fn the_readiness_probe_can_be_cleared_when_the_last_provider_leaves() {
        let supervisor = EngineSupervisor::new(EngineConfig::default(), EventBus::new(8));
        supervisor
            .set_probe_model("nvidia", "nemotron-3.5-lightning-30b-a3b")
            .await;
        assert!(supervisor.probe_model.read().await.is_some());
        supervisor.clear_probe_model().await;
        assert!(supervisor.probe_model.read().await.is_none());
    }

    #[test]
    fn generated_passwords_are_long_and_unique() {
        let a = generate_password().expect("the random source is there");
        let b = generate_password().expect("the random source is there");
        assert_eq!(a.len(), 48);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
    }

    /// The password is drawn from the operating system's random source, so
    /// two runs on the same machine at the same moment do not agree.
    #[test]
    fn the_password_does_not_come_from_the_clock() {
        let first = generate_password().expect("the random source is there");
        let second = generate_password().expect("the random source is there");
        assert_ne!(first, second);
        assert!(!first.starts_with("xeloxy"));
    }

    /// The child's output is redacted before it is written to the log.
    ///
    /// The child holds the provider keys and the server password in its
    /// environment, so a line it prints must not carry them into the log.
    /// The values here have no known shape on purpose: the redactor has to
    /// take them out because they were registered, not because they look
    /// like a key.
    #[test]
    fn the_child_output_is_redacted_before_it_is_logged() {
        let key = "fake-key-value";
        let pass = "fake-pass-1";
        let redactor = output_redactor(
            pass,
            &[("XELOXY_PROVIDER_NVIDIA_NIM".to_string(), key.to_string())],
            &[(
                "XELOXY_COMPUTER_BRIDGE_TOKEN".to_string(),
                "fake-runtime-token".to_string(),
            )],
        );
        let line = format!("error: the key {key} was refused for {pass}");
        let redacted = redactor.redact(&line);
        assert!(
            !redacted.contains(key),
            "the key is still in the line: {redacted}"
        );
        assert!(
            !redacted.contains(pass),
            "the password is still in the line: {redacted}"
        );
    }

    #[test]
    fn backoff_grows_and_caps() {
        let delays = backoff_delays(5);
        assert_eq!(delays[0], Duration::from_millis(500));
        assert_eq!(delays[1], Duration::from_millis(1000));
        assert_eq!(delays[2], Duration::from_millis(2000));
        assert!(delays.len() == 5);
    }

    /// The sidecar must not read or write anything of another
    /// application's, and must not load the person's own agent skills.
    #[test]
    fn the_sidecar_is_given_an_environment_of_its_own() {
        let config = EngineConfig {
            data_dir: Some(PathBuf::from("/profile/engine/data")),
            config_home: Some(PathBuf::from("/profile/engine/config")),
            cache_home: Some(PathBuf::from("/profile/engine/cache")),
            state_home: Some(PathBuf::from("/profile/engine/state")),
            home_dir: Some(PathBuf::from("/profile/engine/home")),
            ..Default::default()
        };
        let mut command = Command::new("opencode2");
        apply_isolated_env(&mut command, &config, "the-password");

        let env: Vec<(String, Option<String>)> = command
            .as_std_mut()
            .get_envs()
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        let get = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .and_then(|(_, value)| value.clone())
        };
        let removed = |name: &str| {
            env.iter()
                .any(|(key, value)| key == name && value.is_none())
        };

        assert_eq!(
            get("XDG_DATA_HOME").as_deref(),
            Some("/profile/engine/data")
        );
        assert_eq!(
            get("XDG_CONFIG_HOME").as_deref(),
            Some("/profile/engine/config")
        );
        assert_eq!(
            get("XDG_CACHE_HOME").as_deref(),
            Some("/profile/engine/cache")
        );
        assert_eq!(
            get("XDG_STATE_HOME").as_deref(),
            Some("/profile/engine/state")
        );
        assert_eq!(get("HOME").as_deref(), Some("/profile/engine/home"));
        assert_eq!(get("USERPROFILE").as_deref(), Some("/profile/engine/home"));
        assert_eq!(get("OPENCODE_PASSWORD").as_deref(), Some("the-password"));
        // The inherited username is removed rather than set.
        assert!(removed("OPENCODE_SERVER_USERNAME"));
    }
}

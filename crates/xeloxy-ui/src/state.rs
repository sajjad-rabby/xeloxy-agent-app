//! Shared application state for the XELOXY UI server.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::{Mutex, RwLock};
use xeloxy_core::{AppConfig, EventBus, HardwareGate, XeloxyPaths};
use xeloxy_engine::{EngineConfig, EngineSupervisor};
use xeloxy_mcp::{McpRegistry, McpSupervisor};
use xeloxy_memory::MemoryStore;
use xeloxy_migrate::MigrationEngine;
use xeloxy_router::Router;
use xeloxy_security::{ApprovalHub, AuditLog, CredentialVault, Redactor};
use xeloxy_tasks::automation::AutomationStore;
use xeloxy_tasks::board::BoardStore;
use xeloxy_tasks::store::TaskStore;
use xeloxy_vision::CaptureRegistry;
use xeloxy_voice::{SttEngine, TtsEngine, VoiceDiscovery};

use crate::sessions::SessionStore;

/// What the desktop shell does when the app has to start again on another
/// profile.
///
/// The command line has no window to restart, so the hook is empty there
/// and the route says the app has to be started again by hand.
pub type RestartHook = Arc<dyn Fn(String) + Send + Sync>;

/// Everything the UI server needs.
pub struct AppState {
    pub paths: XeloxyPaths,
    pub config: RwLock<AppConfig>,
    pub bus: EventBus,
    pub router: RwLock<Router>,
    pub voice: VoiceDiscovery,
    pub tts: TtsEngine,
    pub stt: SttEngine,
    pub engine: Arc<EngineSupervisor>,
    /// The request-backed readiness result for the in-process Rig engine.
    pub rig_readiness: crate::rig_readiness::RigReadinessCache,
    pub mcp: Arc<McpSupervisor>,
    pub memory: MemoryStore,
    pub migration: MigrationEngine,
    /// The Kanban board. Cards survive a restart.
    pub board: BoardStore,
    /// The automations and the runs they made. They survive a restart.
    pub automations: AutomationStore,
    /// The conversations and the workspaces they are bound to.
    pub sessions: RwLock<SessionStore>,
    /// The runs that are in flight, so a message can be stopped.
    pub chat_cancels: crate::chat_cancel::ChatCancels,
    /// Durable follow-up admission and per-conversation queue controls.
    pub followups: crate::followups::FollowupManager,
    /// The authenticated loopback bridge the OpenCode computer plugin calls.
    ///
    /// The bridge owns the broker, the per-launch bearer token and the
    /// mapping from a conversation to the lease it may act on.
    pub computer_bridge: Arc<crate::computer_bridge::ComputerBridge>,
    /// Camera and screen capture sessions. Off until the user starts one.
    pub capture: RwLock<CaptureRegistry>,
    /// What the desktop shell may let the webview open.
    ///
    /// The interface opens the gate when the person agrees in the app's own
    /// dialog, and closes it when the consent is withdrawn.
    pub hardware: HardwareGate,
    /// The app's own window, when there is one.
    ///
    /// The desktop shell hands its window over so that a native dialog —
    /// the folder picker — belongs to the window that asked for it instead
    /// of opening behind it. The command line has no window, and the picker
    /// opens on its own there.
    pub window: RwLock<Option<crate::picker::ParentWindow>>,
    /// The folder picker, when one is set.
    ///
    /// The native picker is the one that is used. A test puts its own here,
    /// so the route can be exercised without a person and without a native
    /// window opening on the machine the tests run on.
    pub picker: RwLock<Option<crate::picker::FolderPicker>>,
    /// Providers whose model list has already been asked for.
    ///
    /// A provider that is not in the curated catalogue is asked once which
    /// models it serves, so the manual picker can offer them.
    pub discovered: RwLock<std::collections::HashSet<String>>,
    pub started_at: Instant,
    /// Where the usage ledger is persisted.
    pub usage_path: std::path::PathBuf,
    /// The credential store. Provider keys live here, never in the config
    /// file and never in the browser.
    pub vault: CredentialVault,
    /// The secret-free audit log.
    pub audit: AuditLog,
    /// The shared approval gate. Both engines ask it before a tool runs.
    pub approvals: Arc<ApprovalHub>,
    /// The bridge that carries the sidecar's permission queue into the
    /// shared gate.
    pub approval_bridge: Arc<crate::approval_bridge::OpenCodeApprovalBridge>,
    /// The canonical store. Tasks, conversations, runs and events live here
    /// so both engines write to the same place.
    pub store: TaskStore,
    /// The sign-ins that are waiting for the person.
    ///
    /// The entry is the proof key of the flow. It is held in memory only, so
    /// a sign-in that is never finished leaves nothing behind.
    pub oauth_pending: RwLock<std::collections::HashMap<String, crate::mcp_api::PendingSignIn>>,
    /// The Slack sign-in that is waiting for the person.
    ///
    /// The proof key of the flow is held in memory only, so a sign-in that
    /// is never finished leaves nothing behind.
    pub slack_pending: RwLock<Option<crate::connectors_api::PendingSlackSignIn>>,
    /// The cache job that is running, and the flag that stops it.
    pub cache_jobs: crate::cache_api::CacheJobs,
    /// Whether the profile is locked.
    ///
    /// A profile with a password starts locked. The server then refuses
    /// everything except the gate itself, so the lock is not only a picture
    /// on the screen.
    pub locked: AtomicBool,
    /// What the desktop shell does when the app has to start again on
    /// another profile.
    ///
    /// The command line has no window to restart, so the hook is empty
    /// there and the route says the app has to be started again by hand.
    pub restart: RwLock<Option<RestartHook>>,
    /// The report of the shutdown that happened, if one has happened.
    ///
    /// The ending can be asked for more than once: the window's close and
    /// the tray's Quit are the same ending, and the command line's
    /// interrupt is another way in. The report is kept so a later asking
    /// gets the same answer. A second report that counted nothing would
    /// describe a helper that has already gone as one that was never
    /// started.
    pub shutdown_report: Mutex<Option<ShutdownReport>>,
}

impl AppState {
    /// Build the state from the configuration on disk.
    pub async fn bootstrap(paths: XeloxyPaths) -> anyhow::Result<Self> {
        Self::bootstrap_with_vault(paths, CredentialVault::new()).await
    }

    /// Build the state with a specific credential vault.
    ///
    /// Tests use this so that no credential name ever reaches the real
    /// profile or the real credential manager.
    pub async fn bootstrap_with_vault(
        paths: XeloxyPaths,
        vault: CredentialVault,
    ) -> anyhow::Result<Self> {
        Self::bootstrap_with_vault_and_gate(paths, vault, HardwareGate::new()).await
    }

    /// Build the state with a specific hardware gate.
    ///
    /// The desktop shell passes its own gate in, so the shell and the
    /// interface agree on what the webview may open.
    pub async fn bootstrap_with_gate(
        paths: XeloxyPaths,
        hardware: HardwareGate,
    ) -> anyhow::Result<Self> {
        Self::bootstrap_with_vault_and_gate(paths, CredentialVault::new(), hardware).await
    }

    /// Build the state with a specific credential vault and hardware gate.
    pub async fn bootstrap_with_vault_and_gate(
        paths: XeloxyPaths,
        vault: CredentialVault,
        hardware: HardwareGate,
    ) -> anyhow::Result<Self> {
        /* The native helper is the production adapter.  It is one process
         * per native lease, and it is only started when a conversation
         * actually takes a lease. */
        let adapter: Arc<dyn crate::computer_broker::ComputerAdapter> =
            Arc::new(crate::computer_ndjson_adapter::NdjsonComputerAdapter::windows_default());
        Self::bootstrap_with_vault_and_gate_and_computer(paths, vault, hardware, adapter).await
    }

    /// Build the state with a specific computer adapter.
    ///
    /// Production uses the native Windows adapter.  The integration tests
    /// pass the deterministic fake adapter, so a test never starts a real
    /// helper process and never touches the person else's windows.
    pub async fn bootstrap_with_vault_and_gate_and_computer(
        paths: XeloxyPaths,
        vault: CredentialVault,
        hardware: HardwareGate,
        computer_adapter: Arc<dyn crate::computer_broker::ComputerAdapter>,
    ) -> anyhow::Result<Self> {
        paths.ensure()?;
        /* The licence-cleared skills are written on first run. A skill the
        person already has is never overwritten. */
        if let Err(err) = crate::bundled_skills::install(&paths) {
            tracing::warn!(target: "xeloxy::ui", "the bundled skills could not be installed: {err}");
        }
        /* The sidecar reads skills from its own home, so the profile's skills
        are synced there before the engine starts. */
        if let Err(err) = crate::skill_runtime::sync_to_engine(&paths) {
            tracing::warn!(target: "xeloxy::ui", "the skills could not be synced to the engine: {err}");
        }
        let config = AppConfig::load(&paths)?;
        let bus = EventBus::default();

        let mut router = Router::new(xeloxy_router::ProviderRegistry::new());
        // The usage ledger is persisted so the numbers survive a restart.
        let usage_path = paths.config_dir().join("usage.json");
        if let Ok(ledger) = xeloxy_router::UsageLedger::load(&usage_path) {
            *router.usage_mut() = ledger;
        }
        // Provider keys are read from the vault at startup, so a provider the
        // user connected earlier is connected again without being asked.
        let resolved = router
            .registry_mut()
            .resolve_credentials(|entry| vault.load(entry).ok().map(|secret| secret.into_value()));
        if resolved > 0 {
            tracing::info!(
                target: "xeloxy::ui",
                "restored {resolved} provider credential(s) from the vault"
            );
        }
        // The sidecar is given XELOXY's own configuration, so it runs under
        // XELOXY's permission rules and as XELOXY's agent instead of
        // inheriting another application's configuration from the
        // environment. The providers XELOXY has connected are named in it,
        // and their keys are handed to the sidecar through the environment.
        let connected: Vec<String> = router
            .registry()
            .connected()
            .into_iter()
            .map(|provider| provider.definition.id)
            .collect();
        let provider_env = crate::engine_config::provider_env(
            router.registry().catalog(),
            &connected,
            &|id: &str| router.registry().api_key(id),
        );
        let engine_config_path = match crate::engine_config::write(
            &paths,
            router.registry().catalog(),
            router.registry().models(),
            &connected,
        ) {
            Ok(path) => Some(path),
            Err(err) => {
                tracing::warn!(
                    target: "xeloxy::ui",
                    "the engine configuration could not be written: {err}"
                );
                None
            }
        };
        let engine = Arc::new(EngineSupervisor::new(
            EngineConfig {
                // The engine the installer shipped is named in the
                // configuration, so an installed copy runs the build it
                // was given rather than whatever the machine happens to
                // have on its path.
                binary: config.engine_binary.clone(),
                port: config.engine_port,
                config_path: engine_config_path,
                // The sidecar keeps its database, its log and its snapshots in
                // one data directory, and reads its configuration from
                // another. Both are given to it under the XELOXY profile, so
                // it neither reads another application's configuration nor
                // writes into another application's database.
                data_dir: Some(paths.config_dir().join("engine").join("data")),
                config_home: Some(crate::engine_config::config_home(&paths)),
                // The cache and the state are the engine's own as well, so
                // the models it downloads and the things it remembers stay
                // with the profile.
                cache_home: Some(paths.config_dir().join("engine").join("cache")),
                state_home: Some(paths.config_dir().join("engine").join("state")),
                // The sidecar is given a home of its own. Some paths are
                // not XDG-scoped and are resolved from the home directory
                // instead, and the `~/.agents/skills` directory that the
                // agent tools share is one of them: the sidecar was
                // watching the person's own skills directory and loading
                // those skills into XELOXY's agent.
                home_dir: Some(paths.config_dir().join("engine").join("home")),
                provider_env,
                ..Default::default()
            },
            bus.clone(),
        ));
        // The readiness probe asks for a model the user can actually use, so
        // `model_ready` means the model XELOXY would serve answered. The
        // sidecar is given the provider-qualified id it serves the model
        // under, which is not always XELOXY's own provider id.
        if let Some(model) = router.registry().connected_models().first() {
            let (provider_id, model_id) = model.api_model();
            engine.set_probe_model(provider_id, model_id).await;
        }

        let mcp_registry = McpRegistry::load(&paths.mcp_servers_file()).unwrap_or_default();
        /* The access token of an MCP server lives in the vault, never in the
        registry file. The supervisor asks for it only when a request is
        about to be made. */
        let mcp_vault = vault.clone();
        /* The log is made before the supervisor so the lifecycle of a server
        is written down from the moment the first one starts. */
        let audit = AuditLog::new(paths.config_dir().join("audit.jsonl"), Redactor::new());
        let mcp = Arc::new(
            McpSupervisor::with_credentials(
                mcp_registry,
                bus.clone(),
                Arc::new(move |config| {
                    mcp_vault
                        .load(&crate::mcp_api::token_name(&config.id))
                        .ok()
                        .map(|secret| secret.into_value())
                }),
            )
            .with_audit(audit.clone()),
        );

        let memory = MemoryStore::new(&paths);
        let migration = MigrationEngine::discover(paths.clone());
        let board = BoardStore::open(paths.config_dir().join("board.redb"))?;
        let automations = AutomationStore::open(paths.config_dir().join("automations.redb"))?;
        /* The one-time workspace migration changes the conversation store, so
        its backup is made while the file is closed. Redb keeps the file open
        for as long as the store lives, and Windows refuses to copy an open
        database with a sharing violation. */
        let workspace_migration = !crate::settings_api::load_from(&paths).workspaces_migrated;
        let migration_backup = if workspace_migration {
            backup_the_session_store(&paths)
        } else {
            Ok(None)
        };
        let store = TaskStore::open(paths.config_dir().join("tasks.redb"))?;
        // The session view reads the canonical store, so the UI and the
        // engines share one transcript.
        let sessions = SessionStore::new(store.clone(), paths.root());
        // The conversations from the old JSON file are brought over once, so
        // the user does not lose the history they already had.
        match sessions.import_legacy(&paths.sessions_file()) {
            Ok(0) => {}
            Ok(count) => tracing::info!(
                target: "xeloxy::ui",
                "brought {count} conversation(s) over from the old session file"
            ),
            Err(err) => tracing::warn!(
                target: "xeloxy::ui",
                "the old session file could not be read: {err}"
            ),
        }
        /* Every conversation belongs to a workspace. The ones that were
        started before the rule existed are moved into General. The copy was
        made before the store was opened; if it could not be made, the move
        is left for the next start rather than changing the store without a
        recovery point. */
        if workspace_migration {
            match migration_backup {
                Ok(_) => {
                    match sessions.migrate_to_general() {
                        Ok(0) => {}
                        Ok(count) => tracing::info!(
                            target: "xeloxy::ui",
                            "moved {count} conversation(s) into the General workspace"
                        ),
                        Err(err) => tracing::warn!(
                            target: "xeloxy::ui",
                            "the conversations could not be moved into General: {err}"
                        ),
                    }
                    let mut settings = crate::settings_api::load_from(&paths);
                    settings.workspaces_migrated = true;
                    let _ = crate::settings_api::save_to(&paths, &settings);
                }
                Err(err) => tracing::warn!(
                    target: "xeloxy::ui",
                    "the workspace migration was left for the next start because the conversation store could not be copied: {err}"
                ),
            }
        }
        /* Older builds could make an empty General folder during startup.
         * It is only synthetic when no conversation uses it and no file was
         * put inside it. A person who named that folder in the workspace
         * registry keeps it. */
        let settings = crate::settings_api::load_from(&paths);
        let named_general = settings
            .workspaces
            .iter()
            .any(|workspace| sessions.is_general_workspace(&workspace.folder));
        if !named_general {
            match sessions.cleanup_empty_general() {
                Ok(false) => {}
                Ok(true) => tracing::info!(
                    target: "xeloxy::ui",
                    "removed the empty synthetic General workspace"
                ),
                Err(err) => tracing::warn!(
                    target: "xeloxy::ui",
                    "the empty synthetic General workspace could not be removed: {err}"
                ),
            }
        }
        /* The pending requests are kept in the profile, so a request that
        was waiting when the app was closed is shown again instead of
        disappearing. */
        let approvals = ApprovalHub::with_store(
            audit.clone(),
            bus.clone(),
            paths.config_dir().join("approvals.json"),
        );
        let approval_bridge = Arc::new(crate::approval_bridge::OpenCodeApprovalBridge::new(
            Arc::clone(&approvals),
        ));

        /* A profile with a password starts locked, but only once it has
        been set up. The password lives in a machine-wide vault entry, so
        a password left by another profile must not lock a fresh one: the
        person would arrive at a gate with no way through it. An
        unconfigured profile has no name yet and always opens. */
        let profile_record: crate::profile_api::LocalProfile =
            std::fs::read_to_string(paths.config_dir().join("profile.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        let configured = !profile_record.name.trim().is_empty();
        let locked = configured && vault.load(crate::profile_api::PASSWORD_ENTRY).is_ok();

        /* The computer broker owns the native leases, the focus queue and the
         * crew grants.  The bridge in front of it adds the per-launch bearer
         * token and the conversation-to-lease mapping, so a model never
         * names a lease. */
        let computer_broker = Arc::new(
            crate::computer_broker::ComputerBroker::new(vec![computer_adapter]).map_err(
                |error| {
                    anyhow::anyhow!("the computer broker could not be built: {}", error.message)
                },
            )?,
        );
        let computer_bridge =
            Arc::new(crate::computer_bridge::ComputerBridge::new(computer_broker));

        Ok(Self {
            paths,
            config: RwLock::new(config),
            bus,
            router: RwLock::new(router),
            voice: VoiceDiscovery::new(),
            tts: TtsEngine::new(),
            stt: SttEngine::new(),
            engine,
            rig_readiness: crate::rig_readiness::RigReadinessCache::default(),
            mcp,
            memory,
            migration,
            board,
            automations,
            sessions: RwLock::new(sessions),
            chat_cancels: crate::chat_cancel::ChatCancels::default(),
            followups: crate::followups::FollowupManager::default(),
            computer_bridge: computer_bridge,
            capture: RwLock::new(CaptureRegistry::new()),
            hardware,
            window: RwLock::new(None),
            picker: RwLock::new(None),
            discovered: RwLock::new(std::collections::HashSet::new()),
            started_at: Instant::now(),
            usage_path,
            vault,
            audit,
            approvals,
            approval_bridge,
            store,
            oauth_pending: RwLock::new(std::collections::HashMap::new()),
            slack_pending: RwLock::new(None),
            cache_jobs: crate::cache_api::CacheJobs::default(),
            locked: AtomicBool::new(locked),
            restart: RwLock::new(None),
            shutdown_report: Mutex::new(None),
        })
    }

    /// Seconds since the server started.
    pub fn uptime_seconds(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    /// Whether the profile is locked.
    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::SeqCst)
    }

    /// Lock or unlock the profile.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    /// Ask the shell to start the app again on another profile.
    ///
    /// The command line has no window to restart, so the hook is empty
    /// there and the caller says the app has to be started again by hand.
    pub async fn restart_on(&self, profile: &str) -> bool {
        let hook = self.restart.read().await.clone();
        match hook {
            Some(hook) => {
                hook(profile.to_string());
                true
            }
            None => false,
        }
    }

    /// Watch the automations and run the ones that come due.
    pub fn spawn_scheduler(self: &Arc<Self>) {
        crate::scheduler::spawn(Arc::clone(self));
    }

    /// Recover and drain durable follow-ups.
    pub fn spawn_followups(self: &Arc<Self>) {
        let state = Arc::clone(self);
        tokio::spawn(async move {
            crate::followups::reconcile(&state).await;
            crate::followups::spawn(Arc::clone(&state));
        });
    }

    /// Watch the reminders and fire the ones that come due.
    pub fn spawn_reminders(self: &Arc<Self>) {
        crate::reminders::spawn(Arc::clone(self));
    }

    /// Watch the sidecar's permission queue.
    ///
    /// The sidecar keeps its own queue, so this task carries each request
    /// into the shared gate and sends the answer back. The Rig engine asks
    /// the same gate directly, so the user sees one kind of approval card
    /// whichever engine is running.
    pub fn spawn_approval_poller(self: &Arc<Self>) {
        let state = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                if let Ok(dispatcher) = xeloxy_engine::dispatcher_for(&state.engine) {
                    let client = dispatcher.client();
                    /* The sidecar asks about the folder it is working in, so
                    every folder the person has open is polled. The profile
                    folder is polled as well, because a run that was
                    started without a workspace works there. */
                    let mut projects = vec![state.paths.root().to_string_lossy().to_string()];
                    {
                        let settings = crate::settings_api::load_from(&state.paths);
                        for workspace in &settings.workspaces {
                            let folder = workspace.folder.trim();
                            if !folder.is_empty() && !projects.iter().any(|item| item == folder) {
                                projects.push(folder.to_string());
                            }
                        }
                    }
                    for project in &projects {
                        state.approval_bridge.poll_once(client, project).await;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(750)).await;
            }
        });
    }
}

/// Copy the conversation store before it is changed.
///
/// The move of the conversations that had no workspace is the first change
/// made to the store by a newer version, so a copy is kept. The copy is
/// written beside the store, in a folder of its own, and the oldest ones
/// are taken away so the profile does not grow without end.
fn backup_the_session_store(
    paths: &xeloxy_core::XeloxyPaths,
) -> std::io::Result<Option<std::path::PathBuf>> {
    let store = paths.config_dir().join("tasks.redb");
    if !store.is_file() {
        return Ok(None);
    }
    let backups = paths.config_dir().join("backups");
    std::fs::create_dir_all(&backups)?;
    let stamp = xeloxy_core::now_ms();
    let copy = backups.join(format!("tasks-{stamp}.redb"));
    std::fs::copy(&store, &copy)?;
    tracing::info!(
        target: "xeloxy::ui",
        "the conversation store was copied to {} before it was changed",
        copy.display()
    );
    /* Only the last few copies are kept. The oldest are taken away. */
    let mut copies: Vec<std::path::PathBuf> = std::fs::read_dir(&backups)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| name.starts_with("tasks-") && name.ends_with(".redb"))
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    copies.sort();
    while copies.len() > 5 {
        if let Some(oldest) = copies.first() {
            let _ = std::fs::remove_file(oldest);
        }
        copies.remove(0);
    }
    Ok(Some(copy))
}

/// Convenient alias for the shared state.
pub type SharedState = Arc<AppState>;

impl AppState {
    /// Stop the engine and the native computer helpers before the app goes.
    ///
    /// The engine is a child process that holds the provider keys in its
    /// environment and a port of its own, so it is stopped rather than left
    /// behind. A failure is logged and not raised: the app is ending either
    /// way, and a child that cannot be reached is not worth holding the
    /// window open for.
    ///
    /// The native computer helpers are stopped next. Each one is asked to
    /// close, its input is closed, and its exit is awaited, so a helper
    /// process is never left running behind the window. A helper whose
    /// cleanup could not be confirmed is counted as pending rather than
    /// described as stopped: a native session that may still be doing
    /// something is not a finished one.
    ///
    /// The report says what happened, so the caller can say it too.
    ///
    /// The path can be asked for more than once: the window's close and the
    /// tray's Quit are the same ending, and the command line's interrupt is
    /// another way in. The report is kept, so a later asking gets the same
    /// answer instead of one that counts nothing and would describe a
    /// helper that has already gone as one that was never started.
    pub async fn shut_down(&self) -> ShutdownReport {
        // The lock is held across the stopping, so two callers cannot both
        // stop the helpers and both publish a report.
        let mut slot = self.shutdown_report.lock().await;
        if let Some(report) = *slot {
            return report;
        }
        if let Err(err) = self.engine.stop().await {
            tracing::warn!(target: "xeloxy::ui", "the engine did not stop: {err}");
        }

        let helpers = self.computer_bridge.broker().shutdown_all().await;
        let (stopped, cleanup_pending) = crate::computer_broker::cleanup_counts(&helpers);
        if cleanup_pending > 0 {
            tracing::warn!(
                target: "xeloxy::ui",
                "{cleanup_pending} native computer helper(s) did not confirm their cleanup"
            );
        }
        self.bus.publish(xeloxy_core::AppEvent::ComputerCleanup {
            stopped,
            cleanup_pending,
        });
        let report = ShutdownReport {
            stopped,
            cleanup_pending,
        };
        *slot = Some(report);
        report
    }
}

/// What the shutdown path managed to finish.
///
/// The counts are the honest ones: `cleanup_pending` counts the native
/// helpers whose cleanup could not be confirmed, so a caller never has to
/// guess whether a helper process is still alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownReport {
    /// The helpers that confirmed their cleanup.
    pub stopped: usize,
    /// The helpers that did not confirm their cleanup.
    pub cleanup_pending: usize,
}

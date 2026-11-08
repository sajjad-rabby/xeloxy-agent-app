//! Shared application state for the XELOXY UI server.

use std::sync::Arc;
use std::time::Instant;

use tokio::sync::RwLock;
use xeloxy_core::{AppConfig, EventBus, XeloxyPaths};
use xeloxy_engine::{EngineConfig, EngineSupervisor};
use xeloxy_mcp::{McpRegistry, McpSupervisor};
use xeloxy_memory::MemoryStore;
use xeloxy_migrate::MigrationEngine;
use xeloxy_router::Router;
use xeloxy_tasks::board::BoardStore;
use xeloxy_vision::CaptureRegistry;
use xeloxy_voice::{SttEngine, TtsEngine, VoiceDiscovery};

use crate::sessions::SessionStore;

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
    pub mcp: Arc<McpSupervisor>,
    pub memory: MemoryStore,
    pub migration: MigrationEngine,
    /// The Kanban board. Cards survive a restart.
    pub board: BoardStore,
    /// The conversations and the workspaces they are bound to.
    pub sessions: RwLock<SessionStore>,
    /// Camera and screen capture sessions. Off until the user starts one.
    pub capture: RwLock<CaptureRegistry>,
    /// Providers whose model list has already been asked for.
    ///
    /// A provider that is not in the curated catalogue is asked once which
    /// models it serves, so the manual picker can offer them.
    pub discovered: RwLock<std::collections::HashSet<String>>,
    pub started_at: Instant,
    /// Where the usage ledger is persisted.
    pub usage_path: std::path::PathBuf,
}

impl AppState {
    /// Build the state from the configuration on disk.
    pub async fn bootstrap(paths: XeloxyPaths) -> anyhow::Result<Self> {
        paths.ensure()?;
        let config = AppConfig::load(&paths)?;
        let bus = EventBus::default();

        let mut router = Router::new(xeloxy_router::ProviderRegistry::new());
        // The usage ledger is persisted so the numbers survive a restart.
        let usage_path = paths.config_dir().join("usage.json");
        if let Ok(ledger) = xeloxy_router::UsageLedger::load(&usage_path) {
            *router.usage_mut() = ledger;
        }
        let engine = Arc::new(EngineSupervisor::new(
            EngineConfig {
                port: config.engine_port,
                ..Default::default()
            },
            bus.clone(),
        ));

        let mcp_registry = McpRegistry::load(&paths.mcp_servers_file()).unwrap_or_default();
        let mcp = Arc::new(McpSupervisor::new(mcp_registry, bus.clone()));

        let memory = MemoryStore::new(&paths);
        let migration = MigrationEngine::discover(paths.clone());
        let board = BoardStore::open(paths.config_dir().join("board.redb"))?;
        let sessions = SessionStore::load(&paths.sessions_file());

        Ok(Self {
            paths,
            config: RwLock::new(config),
            bus,
            router: RwLock::new(router),
            voice: VoiceDiscovery::new(),
            tts: TtsEngine::new(),
            stt: SttEngine::new(),
            engine,
            mcp,
            memory,
            migration,
            board,
            sessions: RwLock::new(sessions),
            capture: RwLock::new(CaptureRegistry::new()),
            discovered: RwLock::new(std::collections::HashSet::new()),
            started_at: Instant::now(),
            usage_path,
        })
    }

    /// Seconds since the server started.
    pub fn uptime_seconds(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }
}

/// Convenient alias for the shared state.
pub type SharedState = Arc<AppState>;

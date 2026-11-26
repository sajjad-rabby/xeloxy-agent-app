//! XELOXY command line entry point.

use std::sync::Arc;

use clap::{Parser, Subcommand};
use xeloxy_core::{AppConfig, XeloxyPaths};
use xeloxy_engine::EngineConfig;
use xeloxy_mcp::{CapabilityHub, McpRegistry, McpSupervisor};
use xeloxy_memory::MemoryStore;
use xeloxy_migrate::MigrationEngine;
use xeloxy_router::ProviderRegistry;

/// XELOXY — Dream • Plan • Execute
#[derive(Debug, Parser)]
#[command(name = "xeloxy", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Start the local holographic UI and JSON API server.
    Serve {
        /// Port for the UI server (overrides config).
        #[arg(long)]
        port: Option<u16>,
        /// Also start the OpenCode engine supervisor.
        #[arg(long, default_value_t = true)]
        with_engine: bool,
    },
    /// Audit hardware, toolchain and connected providers.
    Doctor,
    /// Show where XELOXY keeps its files.
    Paths,
    /// List the default provider catalog and connection state.
    Providers {
        /// Only show connected providers.
        #[arg(long)]
        connected: bool,
    },
    /// Discover available voices across connected providers.
    Voices,
    /// Search the memory wiki.
    Memory {
        /// Search query.
        query: String,
        /// Maximum hits.
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Manage the memory store: status, forget, prune, backup, restore, export.
    MemoryAdmin {
        #[command(subcommand)]
        action: MemoryAction,
    },
    /// List synthesised skills.
    Skills,
    /// Import a setup from another agent platform.
    Migrate {
        /// Source platform (opencode, claude-code, openclaw, hermes, cursor, windsurf, cline, dot, openwork, laya).
        #[arg(long)]
        from: String,
        /// Optional explicit path to scan.
        #[arg(long)]
        path: Option<String>,
        /// Apply the plan (default is a dry run).
        #[arg(long)]
        apply: bool,
    },
    /// Inspect or control the OpenCode engine.
    Engine {
        #[command(subcommand)]
        action: EngineAction,
    },
    /// Show what the providers were used for: calls, tokens, spend and latency.
    Usage {
        /// Only show one provider.
        #[arg(long)]
        provider: Option<String>,
        /// Clear the recorded usage.
        #[arg(long)]
        reset: bool,
    },
    /// Measure the parts of the runtime that are usually only claimed.
    Bench {
        #[command(subcommand)]
        action: BenchAction,
    },
}

#[derive(Debug, Subcommand)]
enum BenchAction {
    /// Measure the task classifier on prompts of a given size.
    Classify {
        /// Size of the benchmark prompt, in bytes.
        #[arg(long, default_value_t = 10 * 1024)]
        bytes: usize,
        /// How many times the prompt is classified.
        #[arg(long, default_value_t = 200)]
        iterations: u32,
    },
    /// Ask the local runtime which models it really has.
    Local {
        /// Base URL of the local runtime.
        #[arg(long, default_value = "http://localhost:11434/v1")]
        base_url: String,
    },
}

#[derive(Debug, Subcommand)]
enum EngineAction {
    /// Start the engine and wait until healthy.
    Start,
    /// Show the engine state.
    Status,
}

#[derive(Debug, Subcommand)]
enum MemoryAction {
    /// Show the workspace, the page count and the index state.
    Status,
    /// Remove one page from the wiki and from the index.
    Forget {
        /// The page title.
        title: String,
    },
    /// Remove pages that match a retention policy.
    Prune {
        /// Drop pages not touched for this many days.
        #[arg(long)]
        max_age_days: Option<u32>,
        /// Drop pages whose confidence fell below this value.
        #[arg(long)]
        min_confidence: Option<f32>,
        /// Drop pages carrying this tag.
        #[arg(long)]
        drop_tag: Option<String>,
    },
    /// Take a backup of the wiki, the index and the graph.
    Backup,
    /// Restore the store from a backup.
    Restore {
        /// The backup directory. Defaults to the most recent backup.
        #[arg(long)]
        path: Option<String>,
    },
    /// Export the workspace as a portable JSON bundle.
    Export,
    /// Rebuild the derived index from the wiki.
    Reindex,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .compact()
        .init();

    let cli = Cli::parse();
    let paths = XeloxyPaths::discover_default();
    /* A removal asked for this profile. The profile is taken away now,
    before anything opens it, and the command carries on with the
    profile it falls back to. */
    let paths = if xeloxy_ui::profile_data::apply_a_scheduled_delete(&paths) {
        XeloxyPaths::user_root()
    } else {
        paths
    };
    paths.ensure()?;

    match cli.command {
        Command::Serve { port, with_engine } => serve(paths, port, with_engine).await,
        Command::Doctor => doctor(&paths).await,
        Command::Paths => {
            print_paths(&paths);
            Ok(())
        }
        Command::Providers { connected } => providers(&paths, connected),
        Command::Voices => voices(&paths).await,
        Command::Memory { query, limit } => memory(&paths, &query, limit).await,
        Command::MemoryAdmin { action } => memory_admin(&paths, action).await,
        Command::Skills => skills(&paths),
        Command::Migrate { from, path, apply } => migrate(&paths, &from, path, apply),
        Command::Engine { action } => engine_action(action).await,
        Command::Usage { provider, reset } => usage(&paths, provider, reset),
        Command::Bench { action } => bench(action).await,
    }
}

async fn serve(paths: XeloxyPaths, port: Option<u16>, with_engine: bool) -> anyhow::Result<()> {
    let config = AppConfig::load(&paths)?;
    let ui_port = port.unwrap_or(config.ui_port);

    let state = xeloxy_ui::state::AppState::bootstrap(paths).await?;
    let shared = Arc::new(state);

    // The reminders are local. They fire whether or not the engine is on,
    // because a reminder is a note on this machine and not a request to a
    // model.
    shared.spawn_reminders();

    // Durable follow-ups are local too. Recovery runs before the drainer so
    // an interrupted admission is never sent again without proof.
    shared.spawn_followups();

    if with_engine && config.engine_enabled {
        let engine = shared.engine.clone();
        let bus = shared.bus.clone();
        /* The computer plugin reaches the bridge over loopback, so the
         * sidecar has to be told where the bridge is and how to prove it is
         * allowed in.  The token is handed through the runtime environment
         * and is never written to the configuration file. */
        engine
            .set_runtime_env(shared.computer_bridge.runtime_env(ui_port))
            .await;
        // The sidecar's permission queue is carried into the shared gate, so
        // the user sees one kind of approval card whichever engine is running.
        shared.spawn_approval_poller();
        // Automations run through the same engine, so they are watched only
        // while the engine is on.
        shared.spawn_scheduler();
        tokio::spawn(async move {
            match engine.start().await {
                Ok(()) => {
                    let supervisor = Arc::clone(&engine);
                    tokio::spawn(async move { supervisor.supervise().await });
                }
                Err(err) => {
                    tracing::warn!(target: "xeloxy", "engine did not start: {err}");
                    bus.publish(xeloxy_core::AppEvent::EngineState {
                        state: "failed".into(),
                        detail: Some(err.to_string()),
                    });
                }
            }
        });
    }

    if config.mcp_enabled {
        let mcp = shared.mcp.clone();
        tokio::spawn(async move {
            if let Err(err) = mcp.start_all().await {
                tracing::warn!(target: "xeloxy", "mcp startup: {err}");
            }
        });
    }

    println!(
        "{} v{} — {}",
        xeloxy_core::PRODUCT_NAME,
        xeloxy_core::VERSION,
        xeloxy_core::PRODUCT_TAGLINE
    );
    println!("UI:  http://127.0.0.1:{ui_port}");
    println!(
        "Engine: {} ({})",
        shared.engine.base_url(),
        shared.engine.readiness().as_str()
    );
    println!("Press Ctrl+C to stop.");

    xeloxy_ui::serve(shared, ui_port).await
}

/// Print where XELOXY keeps its files.
///
/// The command line and the desktop shell can be pointed at different
/// profiles. This prints the one that is active right now, so there is
/// never a question about which directory holds the configuration.
fn print_paths(paths: &XeloxyPaths) {
    println!("=== {} paths ===", xeloxy_core::PRODUCT_NAME);
    println!("root:          {}", paths.root().display());
    println!("config:        {}", paths.config_file().display());
    println!("mcp registry:  {}", paths.mcp_servers_file().display());
    println!("skills:        {}", paths.skills_dir().display());
    println!("plugins:       {}", paths.plugins_dir().display());
    println!("memory:        {}", paths.memory_dir().display());
    println!("logs:          {}", paths.log_file().display());
    println!("source:        {}", xeloxy_core::profile_source());
}

async fn doctor(paths: &XeloxyPaths) -> anyhow::Result<()> {
    println!(
        "=== {} v{} doctor ===",
        xeloxy_core::PRODUCT_NAME,
        xeloxy_core::VERSION
    );

    let profile = xeloxy_hal::detect();
    println!("\n-- Hardware --");
    println!("OS:            {}", profile.os);
    println!(
        "CPU:           {} ({}C/{}T, {} MHz)",
        profile.cpu.brand,
        profile.cpu.physical_cores,
        profile.cpu.logical_cores,
        profile.cpu.max_clock_mhz
    );
    println!(
        "RAM:           {:.1} GB total / {:.1} GB available",
        profile.memory.total_bytes as f64 / 1024.0 / 1024.0 / 1024.0,
        profile.memory.available_bytes as f64 / 1024.0 / 1024.0 / 1024.0
    );
    for gpu in &profile.gpus {
        println!(
            "GPU:           {} [{}] {:.1} GB (driver {})",
            gpu.name,
            gpu.backend.as_str().to_uppercase(),
            gpu.vram_bytes as f64 / 1024.0 / 1024.0 / 1024.0,
            gpu.driver_version.as_deref().unwrap_or("?")
        );
    }

    println!("\n-- Backends --");
    let report = &profile.backend_report;
    println!(
        "Adapter:       {}",
        report
            .adapter
            .as_ref()
            .map(|adapter| format!(
                "{} ({} VRAM, {})",
                adapter.name,
                adapter.vram_bytes / (1024 * 1024),
                if adapter.discrete {
                    "discrete"
                } else {
                    "integrated"
                }
            ))
            .unwrap_or_else(|| "none detected".to_string())
    );
    println!(
        "Graphics API:  {}",
        if report.graphics_apis.is_empty() {
            "none detected".to_string()
        } else {
            report
                .graphics_apis
                .iter()
                .map(|api| api.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    println!(
        "Inference:     {} (selected)",
        report.inference_backend.as_str()
    );
    match &report.exercised_backend {
        Some(exercised) => println!(
            "Exercised:     {} (observed)\n               {}",
            exercised.backend.as_str(),
            exercised.evidence
        ),
        None => println!("Exercised:     none observed (no runtime was seen doing the work)"),
    }

    println!("\n-- Budgets --");
    println!(
        "VRAM:          {} MB total, {} MB available, {} MB reserved",
        profile.vram_budget_mb,
        profile
            .available_vram_mb
            .map(|value| value.to_string())
            .unwrap_or_else(|| "unknown".to_string()),
        profile.reserved_vram_mb
    );
    println!(
        "               avatar {} MB, local models {} MB",
        profile.avatar_vram_budget_mb, profile.local_model_vram_budget_mb
    );
    println!(
        "Tier:          {} (avatar cube budget {})",
        profile.tier.as_str(),
        profile.avatar_cube_budget
    );
    println!(
        "Thread pools:  {} interactive, {} inference, {} background",
        profile.thread_pools.interactive,
        profile.thread_pools.inference,
        profile.thread_pools.background
    );

    let governor = xeloxy_hal::Governor::new(profile.clone());
    println!("\n-- Runtime environment --");
    for (key, value) in governor.environment_plan() {
        println!("{key}={value}");
    }

    println!("\n-- Desktop --");
    match xeloxy_hal::detect_webview2() {
        Some(runtime) => println!(
            "WebView2:      {} ({} registry)",
            runtime.version, runtime.source
        ),
        None => println!(
            "WebView2:      not installed - the desktop shell needs it, install from {}",
            xeloxy_hal::WEBVIEW2_INSTALL_URL
        ),
    }
    println!("UI binding:    loopback only (127.0.0.1), never exposed to the LAN");
    println!("Launchers:     run_xeloxy.ps1 / run_xeloxy.bat / run_xeloxy.sh");

    for note in &profile.notes {
        println!("note:          {note}");
    }

    println!("\n-- Toolchain --");
    println!(
        "opencode:      {}",
        EngineConfig::default()
            .resolve_binary()
            .unwrap_or_else(|| "NOT FOUND".into())
    );
    println!(
        "uv:            {}",
        xeloxy_py::find_uv()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "NOT FOUND".into())
    );
    println!(
        "protoc:        {}",
        which("protoc").unwrap_or_else(|| "NOT FOUND".into())
    );

    println!("\n-- Providers --");
    let registry = ProviderRegistry::new();
    let connected = registry.connected();
    println!(
        "catalog:       {} providers, {} connected",
        registry.catalog().len(),
        connected.len()
    );
    for provider in &connected {
        println!(
            "  ✓ {} ({}) key {}",
            provider.definition.name,
            provider.definition.id,
            provider.masked_key.as_deref().unwrap_or("?")
        );
    }

    println!("\n-- Storage --");
    println!("root:          {}", paths.root().display());
    println!("config:        {}", paths.config_file().display());
    println!("memory:        {}", paths.wiki_dir().display());

    Ok(())
}

fn providers(paths: &XeloxyPaths, connected_only: bool) -> anyhow::Result<()> {
    let _ = paths;
    let registry = ProviderRegistry::new();
    let mut index = 0;
    for provider in registry.providers() {
        if connected_only && !provider.connected {
            continue;
        }
        index += 1;
        let state = if provider.connected { "✓" } else { " " };
        println!(
            "{:>3}. [{state}] {:<28} {:<34} prio {}",
            index,
            provider.definition.name,
            provider.definition.base_url,
            provider.definition.priority
        );
    }
    println!(
        "\n{} providers in catalog, {} connected via environment",
        registry.catalog().len(),
        registry.connected().len()
    );
    Ok(())
}

async fn voices(paths: &XeloxyPaths) -> anyhow::Result<()> {
    let registry = ProviderRegistry::new();
    let discovery = xeloxy_voice::VoiceDiscovery::new();
    println!("Discovering voices across connected providers…");
    let found = discovery.discover_all(&registry).await;
    let selection = xeloxy_voice::select_voice_stack(&registry, &found);

    if found.is_empty() {
        println!("No voices discovered (no voice provider connected).");
        println!("Connect NVIDIA NIM, MiniMax, OpenAI, Groq or ElevenLabs, or install Kokoro/Piper locally.");
    }
    for voice in &found {
        println!(
            "  {:<34} {:<22} {:<6} {}ms q{}{}",
            voice.display_name,
            voice.engine,
            voice.language,
            voice.latency_ms,
            voice.quality,
            if voice.local { "  [local]" } else { "" }
        );
    }
    println!("\nSelection: {}", selection.rationale);
    let _ = paths;
    Ok(())
}

async fn memory(paths: &XeloxyPaths, query: &str, limit: usize) -> anyhow::Result<()> {
    let store = MemoryStore::new(paths);
    let hits = store.search(query, limit).await?;
    if hits.is_empty() {
        println!("No memories match `{query}`.");
        return Ok(());
    }
    for hit in hits {
        println!(
            "{:.2}  {}  (confidence {:.2})\n     {}",
            hit.score, hit.title, hit.confidence, hit.snippet
        );
    }
    Ok(())
}

async fn memory_admin(paths: &XeloxyPaths, action: MemoryAction) -> anyhow::Result<()> {
    let store = MemoryStore::new(paths);
    match action {
        MemoryAction::Status => {
            let status = store.index_status();
            let entries = store.list_wiki().await?;
            println!("Workspace: {}", store.workspace_id());
            println!("Schema version: {}", xeloxy_memory::MEMORY_SCHEMA_VERSION);
            println!("Pages: {}", entries.len());
            println!("Indexed: {}", status.indexed);
            if let Some(reason) = status.reason {
                println!("Index needs a rebuild: {reason}");
            }
            for entry in entries {
                println!(
                    "  {:<40} confidence {:.2}  source {}",
                    entry.title, entry.confidence, entry.source
                );
            }
        }
        MemoryAction::Forget { title } => {
            if store.forget(&title).await? {
                println!("Forgot `{title}`.");
            } else {
                println!("No page named `{title}`.");
            }
        }
        MemoryAction::Prune {
            max_age_days,
            min_confidence,
            drop_tag,
        } => {
            let policy = xeloxy_memory::RetentionPolicy {
                max_age_days,
                min_confidence,
                drop_tag,
            };
            let removed = store.prune(&policy).await?;
            if removed.is_empty() {
                println!("Nothing matched the retention policy.");
            } else {
                for title in &removed {
                    println!("Removed `{title}`.");
                }
            }
        }
        MemoryAction::Backup => {
            let manifest = store.backup(paths.root())?;
            println!(
                "Backed up {} file(s) to {}",
                manifest.files.len(),
                paths
                    .root()
                    .join("memory")
                    .join("backups")
                    .join(format!("backup-{}", manifest.created_at_ms))
                    .display()
            );
        }
        MemoryAction::Restore { path } => {
            let dir = match path {
                Some(path) => std::path::PathBuf::from(path),
                None => {
                    let backups = paths.root().join("memory").join("backups");
                    let mut candidates: Vec<std::path::PathBuf> = std::fs::read_dir(&backups)
                        .ok()
                        .map(|entries| {
                            entries
                                .flatten()
                                .map(|entry| entry.path())
                                .filter(|path| path.is_dir())
                                .collect()
                        })
                        .unwrap_or_default();
                    candidates.sort();
                    match candidates.pop() {
                        Some(dir) => dir,
                        None => {
                            println!("There is no backup to restore.");
                            return Ok(());
                        }
                    }
                }
            };
            let restored = store.restore(&dir)?;
            println!("Restored {restored} file(s) from {}", dir.display());
        }
        MemoryAction::Export => {
            let path = paths.root().join("memory").join("export.json");
            let bundle = store.export(&path)?;
            println!(
                "Exported {} document(s) to {}",
                bundle.documents.len(),
                path.display()
            );
        }
        MemoryAction::Reindex => {
            let index = store.reindex()?;
            println!("Rebuilt the index with {} document(s).", index.len());
        }
    }
    Ok(())
}

/// Format an estimated spend, or say that it is not known.
fn money(value: Option<f64>) -> String {
    match value {
        Some(amount) => format!("${amount:.4}"),
        None => "not known".to_string(),
    }
}

/// Show what the providers were used for.
fn usage(paths: &XeloxyPaths, provider: Option<String>, reset: bool) -> anyhow::Result<()> {
    let path = paths.config_dir().join("usage.json");
    let mut ledger = xeloxy_router::UsageLedger::load(&path).unwrap_or_default();

    if reset {
        ledger.clear();
        ledger.save(&path)?;
        println!("Cleared the recorded usage.");
        return Ok(());
    }

    let summary = match provider.as_deref() {
        Some(provider_id) => ledger.summary_for_provider(provider_id),
        None => ledger.summary(),
    };

    println!(
        "Calls {}  ·  ok {}  ·  failed {}  ·  tokens {}  ·  spend {}",
        summary.calls,
        summary.successes,
        summary.failures,
        summary.total_tokens,
        money(summary.estimated_spend_usd)
    );
    println!(
        "Mean latency {} ms  ·  p95 {} ms  ·  mean TTFT {}",
        summary.mean_latency_ms,
        summary.p95_latency_ms,
        summary
            .mean_ttft_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| "not measured".to_string())
    );
    if summary.unpriced_calls > 0 {
        println!(
            "{} call(s) had no price in the built-in table, so the spend is a lower bound.",
            summary.unpriced_calls
        );
    }

    if !summary.by_provider.is_empty() {
        println!("\nBy provider");
        for group in &summary.by_provider {
            println!(
                "  {:<24} calls {:>4}  failed {:>3}  tokens {:>9}  spend {}",
                group.id,
                group.calls,
                group.failures,
                group.total_tokens,
                money(group.estimated_spend_usd)
            );
        }
    }

    if !summary.by_model.is_empty() {
        println!("\nBy model");
        for group in &summary.by_model {
            println!(
                "  {:<40} calls {:>4}  tokens {:>9}  spend {}",
                group.id,
                group.calls,
                group.total_tokens,
                money(group.estimated_spend_usd)
            );
        }
    }

    if !summary.failures_by_class.is_empty() {
        println!("\nFailures by class");
        for (class, count) in &summary.failures_by_class {
            println!("  {:<16} {count}", class);
        }
    }

    let alerts = ledger.alerts(xeloxy_core::now_ms());
    if !alerts.is_empty() {
        println!("\nBudgets");
        for alert in &alerts {
            println!(
                "  [{}] {} — {:.0}/{:.0} {}",
                alert.level.as_str(),
                alert.budget_id,
                alert.used,
                alert.limit,
                alert.message
            );
        }
    }

    println!(
        "\nPrices captured on {}. Ledger: {}",
        xeloxy_router::usage::PRICES_CAPTURED_ON,
        path.display()
    );
    Ok(())
}

fn skills(paths: &XeloxyPaths) -> anyhow::Result<()> {
    let registry = McpRegistry::load(&paths.mcp_servers_file()).unwrap_or_default();
    let supervisor = McpSupervisor::new(registry, xeloxy_core::EventBus::default());
    let hub = CapabilityHub::new(supervisor, paths.skills_dir());
    let skills = hub.list_skills()?;
    if skills.is_empty() {
        println!("No skills yet. Completed workflows are synthesised into skills automatically.");
        return Ok(());
    }
    for skill in skills {
        println!("• {}\n    {}", skill.name, skill.description);
    }
    Ok(())
}

fn migrate(
    paths: &XeloxyPaths,
    from: &str,
    path: Option<String>,
    apply: bool,
) -> anyhow::Result<()> {
    let Some(source) = xeloxy_migrate::MigrationSource::parse(from) else {
        eprintln!("Unknown source `{from}`. Options: opencode, claude-code, openclaw, hermes, cursor, windsurf, cline, dot, openwork, laya");
        std::process::exit(2);
    };

    let engine = MigrationEngine::discover(paths.clone());
    let plan_path = path.map(std::path::PathBuf::from);
    let plan = engine.plan(source, plan_path.as_deref())?;

    let support = xeloxy_migrate::support_for(source);
    println!("Plan for {} — {} items", source.label(), plan.items.len());
    for (kind, count) in plan.counts() {
        println!("  {:<14} {count}", kind.as_str());
    }
    for warning in &plan.warnings {
        println!("  ! {warning}");
    }
    println!("\nCoverage:");
    println!(
        "  skills {} · memories {} · rules {} · provider keys {} · mcp servers {}",
        support.skills.as_str(),
        support.memories.as_str(),
        support.rules.as_str(),
        support.provider_keys.as_str(),
        support.mcp_servers.as_str()
    );
    for omission in &support.omissions {
        println!("  - {omission}");
    }

    let report = engine.apply(&plan, !apply)?;
    println!(
        "\n{}: imported {}, skipped {}{}",
        if apply { "Applied" } else { "Dry run" },
        report.imported,
        report.skipped,
        if apply {
            ""
        } else {
            " (use --apply to write files)"
        }
    );
    if report.keys_imported > 0 {
        println!(
            "  {} provider key value(s) stored in the OS credential vault",
            report.keys_imported
        );
    }
    if report.reindexed {
        println!("  memory index rebuilt");
    }
    for written in report.written.iter().take(20) {
        println!("  + {written}");
    }
    Ok(())
}

async fn engine_action(action: EngineAction) -> anyhow::Result<()> {
    let config = EngineConfig::default();
    match action {
        EngineAction::Status => {
            println!(
                "binary:   {}",
                config
                    .resolve_binary()
                    .unwrap_or_else(|| "NOT FOUND".into())
            );
            println!("base_url: {}", config.base_url());
            let client = xeloxy_engine::EngineClient::new(config.base_url());
            match client.api_health().await {
                Ok(Some(version)) => println!("health:   AUTHENTICATED (opencode {version})"),
                Ok(None) => println!("health:   responding but not healthy"),
                Err(err) => println!("health:   unreachable or unauthenticated ({err})"),
            }
        }
        EngineAction::Start => {
            let supervisor =
                xeloxy_engine::EngineSupervisor::new(config, xeloxy_core::EventBus::default());
            println!("Starting OpenCode engine…");
            supervisor.start().await?;
            println!("Engine ready at {}", supervisor.base_url());
            tokio::signal::ctrl_c().await?;
            supervisor.stop().await?;
        }
    }
    Ok(())
}

/// Minimal PATH lookup used by doctor.
fn which(name: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for candidate in [dir.join(name), dir.join(format!("{name}.exe"))] {
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// Measure the parts of the runtime that are usually only claimed.
async fn bench(action: BenchAction) -> anyhow::Result<()> {
    match action {
        BenchAction::Classify { bytes, iterations } => {
            let prompt = xeloxy_router::benchmark_prompt(bytes);
            let result = xeloxy_router::benchmark_classifier(&prompt, iterations);

            println!("=== Task classifier ===");
            println!(
                "prompt:   {} bytes, {} iterations",
                result.prompt_bytes, result.iterations
            );
            println!("mean:     {:.1} us", result.mean_us);
            println!("p50:      {:.1} us", result.p50_us);
            println!("p95:      {:.1} us", result.p95_us);
            println!("max:      {:.1} us", result.max_us);
            println!("\nThese figures were measured on this machine, in this build profile.");
        }
        BenchAction::Local { base_url } => {
            println!("=== Local runtime models ===");
            println!("runtime:  {base_url}");
            match xeloxy_router::discover_ollama_models(&base_url).await {
                Ok(models) => {
                    if models.is_empty() {
                        println!("models:   none reported");
                    }
                    for model in &models {
                        let kind = if model.embedding { "embedding" } else { "chat" };
                        println!(
                            "  {:<40} {:>6} MB  {:<12} {}",
                            model.name,
                            model.size_mb(),
                            kind,
                            model.label()
                        );
                    }
                    println!(
                        "\n{} model(s) reported. Nothing was downloaded or installed.",
                        models.len()
                    );
                }
                Err(err) => {
                    println!("models:   could not be read ({err})");
                }
            }
        }
    }
    Ok(())
}

//! The XELOXY desktop shell.
//!
//! A native window around the same local UI server the command line
//! starts. The shell does not reimplement anything: it boots the shared
//! application state, binds the UI server to a free loopback port, and
//! points a webview at that address.
//!
//! The port is chosen by the operating system rather than by a constant,
//! so two copies of XELOXY can run at once and neither has to guess.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use tauri::{WebviewUrl, WebviewWindowBuilder};
use xeloxy_core::{AppConfig, XeloxyPaths};

/// The window title shown in the task bar.
const WINDOW_TITLE: &str = "XELOXY";

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let paths = root_paths();

            // The webview keeps its own profile. Without an explicit
            // folder it lands in the user's local application data on the
            // system drive, which puts part of an installed program back
            // on C:.
            let webview_data = paths.webview_data_dir();
            std::fs::create_dir_all(&webview_data)?;
            tracing::info!(
                target: "xeloxy::desktop",
                "the webview keeps its data in {}",
                webview_data.display()
            );

            // Bind first, so the window knows the address before it opens.
            // Port zero asks the operating system for a free port.
            let listener =
                tauri::async_runtime::block_on(tokio::net::TcpListener::bind(("127.0.0.1", 0)))?;
            let addr = listener.local_addr()?;
            let url = format!("http://{addr}");
            tracing::info!(target: "xeloxy::desktop", "the desktop shell opens {url}");

            // The server runs beside the window for the life of the app.
            tauri::async_runtime::spawn(async move {
                if let Err(err) = run_server(listener, paths).await {
                    tracing::error!(target: "xeloxy::desktop", "the UI server stopped: {err}");
                }
            });

            WebviewWindowBuilder::new(&handle, "main", WebviewUrl::External(url.parse()?))
                .title(WINDOW_TITLE)
                .inner_size(1280.0, 820.0)
                // The narrow layout has to be reachable, so the window is
                // allowed to go below the width the three-column layout
                // needs.
                .min_inner_size(640.0, 480.0)
                .resizable(true)
                .data_directory(webview_data)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|err| anyhow::anyhow!("the desktop shell failed: {err}"))
}

/// Boot the shared state and serve the UI until the window closes.
async fn run_server(listener: tokio::net::TcpListener, paths: XeloxyPaths) -> anyhow::Result<()> {
    paths.ensure()?;
    let config = AppConfig::load(&paths)?;

    let state = xeloxy_ui::state::AppState::bootstrap(paths).await?;
    let shared = Arc::new(state);

    // The engine is the agent that answers. It is optional, and the
    // configuration decides whether it runs.
    if config.engine_enabled {
        let engine = shared.engine.clone();
        let bus = shared.bus.clone();
        // The sidecar's permission queue is carried into the shared gate, so
        // the user sees one kind of approval card whichever engine is running.
        shared.spawn_approval_poller();
        tokio::spawn(async move {
            match engine.start().await {
                Ok(()) => {
                    let supervisor = Arc::clone(&engine);
                    tokio::spawn(async move { supervisor.supervise().await });
                }
                Err(err) => {
                    tracing::warn!(target: "xeloxy::desktop", "the engine did not start: {err}");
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
                tracing::warn!(target: "xeloxy::desktop", "the MCP servers did not start: {err}");
            }
        });
    }

    xeloxy_ui::serve_on(shared, listener).await
}

/// Where the desktop shell keeps its files.
///
/// A desktop app is launched from anywhere, so it cannot use the working
/// directory the way the command line does. It uses the same resolution
/// the command line uses, so both always open the same profile:
///
/// 1. `XELOXY_HOME`, when it is set;
/// 2. the `profile-path.txt` the installer wrote next to the program;
/// 3. the user profile directory.
fn root_paths() -> XeloxyPaths {
    if let Some(home) = std::env::var_os("XELOXY_HOME") {
        if !home.is_empty() {
            return XeloxyPaths::new(std::path::PathBuf::from(home));
        }
    }
    if let Some(path) = xeloxy_core::installed_profile_path() {
        return XeloxyPaths::new(path);
    }
    XeloxyPaths::user_root()
}

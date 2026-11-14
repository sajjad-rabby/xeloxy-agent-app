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

mod window_state;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use xeloxy_core::{AppConfig, XeloxyPaths};

use window_state::{WindowState, DEFAULT_HEIGHT, DEFAULT_WIDTH};

/// The window title shown in the task bar.
const WINDOW_TITLE: &str = "XELOXY";

/// How long the window waits after the last move before it writes where it
/// was. A drag sends a move for every pixel, and the file is written once
/// the person lets go.
const WRITE_AFTER: Duration = Duration::from_millis(600);

/// What the window remembers while it is open.
#[derive(Debug, Clone, Copy)]
struct Remembered {
    /// Counts the changes, so only the last one writes.
    generation: u64,
    /// The size and the place.
    state: WindowState,
}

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
            let paths_for_server = paths.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = run_server(listener, paths_for_server).await {
                    tracing::error!(target: "xeloxy::desktop", "the UI server stopped: {err}");
                }
            });

            let (window, opened) = build_window(&handle, &paths, webview_data, url.parse()?)?;
            remember_the_window(&window, paths, opened);
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|err| anyhow::anyhow!("the desktop shell failed: {err}"))
}

/// Open the window at the size and the place it was left at.
///
/// A place on a screen that is no longer there is dropped: the window
/// opens at the size it had, in the place the system gives it, rather
/// than off the edge of a monitor that was unplugged.
///
/// The state the window was opened with is returned as well, so the file
/// holds what was asked for rather than what the system reported before
/// the window had been laid out.
fn build_window(
    handle: &tauri::AppHandle,
    paths: &XeloxyPaths,
    webview_data: std::path::PathBuf,
    url: tauri::Url,
) -> anyhow::Result<(tauri::WebviewWindow, WindowState)> {
    /* A state written while the window was minimized says nothing about
    where the window should open, so it is not used. */
    let saved = window_state::load(paths).filter(|state| !state.is_minimized());

    let mut builder = WebviewWindowBuilder::new(handle, "main", WebviewUrl::External(url))
        .title(WINDOW_TITLE)
        .inner_size(DEFAULT_WIDTH as f64, DEFAULT_HEIGHT as f64)
        // The narrow layout has to be reachable, so the window is
        // allowed to go below the width the three-column layout
        // needs.
        .min_inner_size(640.0, 480.0)
        .resizable(true)
        .data_directory(webview_data)
        /* The camera and the microphone are asked for in the app's own
        dialog, not by the webview. Without a handler here, WebView2
        puts up its own prompt, which cannot be styled and, on a
        machine where nobody is watching the window, is never
        answered: the request then waits for ever and the camera never
        opens. The app asks first, so the webview is told the
        hardware is available. */
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Camera | PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        });

    let mut opened = WindowState::default();

    if let Some(state) = saved {
        let (width, height) = state.size();
        builder = builder.inner_size(width, height);
        opened.width = width as u32;
        opened.height = height as u32;

        if let Some((x, y)) = state.place() {
            let screens: Vec<window_state::Screen> = handle
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .map(|monitor| window_state::Screen {
                    x: monitor.position().x,
                    y: monitor.position().y,
                    width: monitor.size().width,
                    height: monitor.size().height,
                })
                .collect();
            if window_state::place_is_visible(&screens, x as i32, y as i32) {
                builder = builder.position(x, y);
                opened.x = Some(x as i32);
                opened.y = Some(y as i32);
            } else {
                tracing::info!(
                    target: "xeloxy::desktop",
                    "the place the window was left at is not on a screen any more, so it opens where the system puts it"
                );
            }
        }
    }

    Ok((builder.build()?, opened))
}

/// Keep the window's size and place up to date, and write them down.
///
/// The write waits for the person to stop moving the window, so a drag
/// does not write a file for every pixel it travels.
fn remember_the_window(window: &tauri::WebviewWindow, paths: XeloxyPaths, opened: WindowState) {
    let remembered: Arc<Mutex<Option<Remembered>>> = Arc::new(Mutex::new(Some(Remembered {
        generation: 0,
        state: opened,
    })));

    /* The file exists from the first run, so the window opens where it
    was left even if the app is closed before anything moves it. */
    write_state(&paths, &opened);

    let for_events = Arc::clone(&remembered);
    let paths_for_events = paths.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) => {
            remember(&paths_for_events, &for_events, Some(*position), None);
        }
        WindowEvent::Resized(size) => {
            remember(&paths_for_events, &for_events, None, Some(*size));
        }
        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
            write_now(&paths_for_events, &for_events);
        }
        _ => {}
    });
}

/// Note where the window is now, and arrange for it to be written down.
fn remember(
    paths: &XeloxyPaths,
    remembered: &Arc<Mutex<Option<Remembered>>>,
    position: Option<PhysicalPosition<i32>>,
    size: Option<PhysicalSize<u32>>,
) {
    let generation = {
        let mut guard = remembered.lock().unwrap_or_else(|err| err.into_inner());
        let mut entry = guard.unwrap_or(Remembered {
            generation: 0,
            state: WindowState::default(),
        });
        entry.generation += 1;
        /* A minimized window reports no size and a place far off the
        screen. Keeping that would open the next window at no size
        and nowhere, so the last real size and place are kept. */
        window_state::observe(
            &mut entry.state,
            position.map(|position| (position.x, position.y)),
            size.map(|size| (size.width, size.height)),
        );
        let generation = entry.generation;
        *guard = Some(entry);
        generation
    };

    let paths = paths.clone();
    let remembered = Arc::clone(remembered);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(WRITE_AFTER).await;
        write_if_unchanged(&paths, &remembered, generation);
    });
}

/// Write the state, unless something moved the window again in the
/// meantime. The newer change has its own writer.
fn write_if_unchanged(
    paths: &XeloxyPaths,
    remembered: &Arc<Mutex<Option<Remembered>>>,
    generation: u64,
) {
    let guard = remembered.lock().unwrap_or_else(|err| err.into_inner());
    let Some(entry) = guard.as_ref() else { return };
    if entry.generation != generation {
        return;
    }
    let state = entry.state;
    drop(guard);
    write_state(paths, &state);
}

/// Write the state as it is now.
fn write_now(paths: &XeloxyPaths, remembered: &Arc<Mutex<Option<Remembered>>>) {
    let guard = remembered.lock().unwrap_or_else(|err| err.into_inner());
    let Some(entry) = guard.as_ref() else { return };
    let state = entry.state;
    drop(guard);
    write_state(paths, &state);
}

/// Put the state in the profile directory.
fn write_state(paths: &XeloxyPaths, state: &WindowState) {
    if let Err(err) = window_state::save(paths, state) {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the window state could not be written: {err}"
        );
    }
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

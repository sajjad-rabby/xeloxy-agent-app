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

mod computer;
mod identity;
mod tray;
mod window_state;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{
    Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use xeloxy_core::{AppConfig, XeloxyPaths};
use xeloxy_ui::state::SharedState;

use window_state::{WindowState, DEFAULT_HEIGHT, DEFAULT_WIDTH};

/// The window title shown in the task bar.
const WINDOW_TITLE: &str = "XELOXY";

/// What the app needs to end itself cleanly.
///
/// The engine is a child process that holds the provider keys in its
/// environment and a port of its own, so it is stopped before the app goes.
/// The flag makes the ending happen once: a close of the window and the
/// tray's Quit can both arrive, and the engine must not be stopped twice.
struct Shutdown {
    state: SharedState,
    once: AtomicBool,
}

/// Stop the engine and end the app.
///
/// The app ends either way. A close of the window and the tray's Quit are
/// the same ending, so the notification area is never a way for the app to
/// stay running behind the person's back.
fn shut_down(app: &tauri::AppHandle) {
    let shutdown = app.state::<Shutdown>();
    if shutdown.once.swap(true, Ordering::SeqCst) {
        return;
    }
    let state = Arc::clone(&shutdown.state);
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        state.shut_down().await;
        handle.exit(0);
    });
}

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

    /* Another copy of the app may be on its way out. The engine listens on
    a fixed port, so this copy waits for the old one to let go of it. */
    wait_for_another_copy();

    /* The app says which identity it has before it makes a window, because
    the shell reads the identity when it groups the window and when it
    shows a toast. */
    identity::set_process_identity();

    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let paths = root_paths();
            /* The shell is told where to find the app's name and picture,
            so a toast carries "XELOXY" and the app's own cube rather than
            the name of whatever program started it. */
            identity::register_with_the_shell();
            /* The app's place in the notification area, so it can be found
            when the window is behind something else. */
            tray::build(&handle)?;
            /* A removal asked for this profile. The profile is taken away
            now, before anything opens it, and the app carries on with
            the profile it falls back to. */
            let paths = apply_a_scheduled_delete(paths);

            // The webview keeps its own profile. Without an explicit
            // folder it lands in the user's local application data on the
            // system drive, which puts part of an installed program back
            // on C:.
            let webview_data = paths.webview_data_dir();
            // A reset asked for the window's own cache to be cleared. The
            // window is not using it yet, so it is removed now rather than
            // being pulled out from under a running window.
            clear_a_scheduled_cache_reset(&paths);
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
            /* The gate is shared: the interface opens it when the person
            agrees, and the shell asks it before it lets the webview open
            the hardware. */
            let gate = xeloxy_core::HardwareGate::new();
            let gate_for_server = gate.clone();
            /* The state is built here rather than inside the server task,
            so the window can be handed to it once the window exists. A
            native dialog — the folder picker — belongs to the window
            that asked for it, and the window does not exist yet when the
            server starts. */
            let state =
                tauri::async_runtime::block_on(xeloxy_ui::state::AppState::bootstrap_with_gate(
                    paths_for_server.clone(),
                    gate_for_server,
                ))?;
            let shared = Arc::new(state);
            /* The ending is shared with the tray and with the window's close
             * button, so both stop the engine the same way. */
            app.manage(Shutdown {
                state: Arc::clone(&shared),
                once: AtomicBool::new(false),
            });
            /* The state is managed on its own as well, so the desktop's own
             * commands — the computer controls — can reach the same state
             * the UI server uses. There is one state; it is not a copy. */
            app.manage(Arc::clone(&shared));
            /* The shell knows how to start the app again on another
            profile. The command line has no window to restart, so the
            hook is empty there. */
            tauri::async_runtime::block_on(async {
                *shared.restart.write().await = Some(Arc::new(start_again_on));
            });
            /* The shell listens for the reminders before the watcher starts,
            so a reminder that is already due when the app opens is
            announced rather than missed. */
            watch_for_reminders(&shared);
            let shared_for_server = Arc::clone(&shared);
            tauri::async_runtime::spawn(async move {
                if let Err(err) = run_server(listener, shared_for_server).await {
                    tracing::error!(target: "xeloxy::desktop", "the UI server stopped: {err}");
                }
            });

            let (window, opened) = build_window(&handle, &paths, webview_data, url.parse()?, gate)?;
            remember_the_window(&handle, &window, paths, opened);
            give_the_window_to_the_picker(&window, &shared);
            Ok(())
        })
        /* The computer controls are desktop commands rather than HTTP
         * routes: they act on the native helper, and only the main window
         * is allowed to ask. */
        .invoke_handler(tauri::generate_handler![
            computer::computer_snapshot,
            computer::computer_crew,
            computer::computer_takeover,
            computer::computer_continue,
            computer::computer_stop,
            computer::computer_end_turn,
        ])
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
    gate: xeloxy_core::HardwareGate,
) -> anyhow::Result<(tauri::WebviewWindow, WindowState)> {
    /* A state written while the window was minimized says nothing about
    where the window should open, so it is not used. */
    let saved = window_state::load(paths).filter(|state| !state.is_minimized());

    /* The navigation guard needs its own copy of the address, because the
    permission handler below takes the other one. */
    let nav_url = url.clone();

    let mut builder = WebviewWindowBuilder::new(handle, "main", WebviewUrl::External(url.clone()))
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
        opens.
        The handler answers "yes" only when two things hold: the page
        asking is the app's own page, and the person has already agreed
        in the app. Anything else is refused, so a page that got into
        the webview cannot open the hardware behind the app's back. */
        .on_permission_request(move |webview, kind| {
            let requested = webview.url().ok();
            let allowed = match kind {
                PermissionKind::Camera => {
                    gate.camera_allowed() && is_app_origin(requested.as_ref(), &url)
                }
                PermissionKind::Microphone => {
                    gate.microphone_allowed() && is_app_origin(requested.as_ref(), &url)
                }
                _ => false,
            };
            if allowed {
                PermissionResponse::Allow
            } else {
                PermissionResponse::Deny
            }
        })
        /* The window shows the app's own page and nothing else. A page
        that tried to take the window somewhere else is refused, so the
        app cannot be replaced by a page it does not control. The
        scheme, the host and the port all have to match. */
        .on_navigation(move |target| is_app_origin(Some(target), &nav_url));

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

/// Whether a page asking for hardware is the app's own page.
///
/// The app is served from one loopback address, and the webview only ever
/// shows that address. A page from anywhere else is refused, so a page
/// that found its way into the webview cannot open the camera or the
/// microphone behind the app's back.
///
/// The scheme, the host and the port all have to match. A different port
/// on the same machine is a different origin and is not the app.
fn is_app_origin(requested: Option<&tauri::Url>, app: &tauri::Url) -> bool {
    let Some(requested) = requested else {
        return false;
    };
    requested.scheme() == app.scheme()
        && requested.host_str() == app.host_str()
        && requested.port_or_known_default() == app.port_or_known_default()
}

/// Keep the window's size and place up to date, and write them down.
///
/// The write waits for the person to stop moving the window, so a drag
/// does not write a file for every pixel it travels.
///
/// A close of the window ends the app. The notification area icon is there
/// to find the app while it is open, not to keep it running after it has
/// been closed.
fn remember_the_window(
    handle: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
    paths: XeloxyPaths,
    opened: WindowState,
) {
    let remembered: Arc<Mutex<Option<Remembered>>> = Arc::new(Mutex::new(Some(Remembered {
        generation: 0,
        state: opened,
    })));

    /* The file exists from the first run, so the window opens where it
    was left even if the app is closed before anything moves it. */
    write_state(&paths, &opened);

    let for_events = Arc::clone(&remembered);
    let paths_for_events = paths.clone();
    let handle_for_events = handle.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) => {
            remember(&paths_for_events, &for_events, Some(*position), None);
        }
        WindowEvent::Resized(size) => {
            remember(&paths_for_events, &for_events, None, Some(*size));
        }
        WindowEvent::CloseRequested { .. } => {
            write_now(&paths_for_events, &for_events);
            shut_down(&handle_for_events);
        }
        WindowEvent::Destroyed => {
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

/// Show a reminder as a Windows notification.
///
/// The notification is the shell's own work: the interface shows the alarm
/// box, and the notification is what the person sees when the window is
/// behind something else. A failure to show it is logged and nothing more,
/// because the reminder itself has already been recorded.
///
/// The toast carries the app's own identity, so Windows names it XELOXY
/// and shows the app's cube. Without that, the toast is attributed to
/// whatever program happened to start the app.
fn show_notification(title: &str, kind: &str) {
    let label = if kind == "alarm" { "Alarm" } else { "Reminder" };
    let mut notification = notify_rust::Notification::new();
    notification
        .summary(identity::DISPLAY_NAME)
        .body(&format!("{label}: {title}"))
        .app_id(identity::APP_USER_MODEL_ID);
    if let Err(err) = notification.show() {
        tracing::warn!(target: "xeloxy::desktop", "the notification could not be shown: {err}");
    }
}

/// Listen for the reminders and show each one as a Windows notification.
fn watch_for_reminders(shared: &Arc<xeloxy_ui::state::AppState>) {
    let mut reminders = shared.bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let event = match reminders.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            };
            if let xeloxy_core::AppEvent::Reminder { title, kind, .. } = event {
                show_notification(&title, &kind);
            }
        }
    });
}

/// Hand the window to the state, so a native dialog belongs to it.
///
/// The folder picker opens the folder browser the operating system has.
/// Without an owner that browser can open behind the window that asked for
/// it, which looks broken, so the window's handles are given to the state
/// and the picker uses them as the parent.
fn give_the_window_to_the_picker(
    window: &tauri::WebviewWindow,
    state: &Arc<xeloxy_ui::state::AppState>,
) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(window_handle) = window.window_handle() else {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the window did not give out its handle, so the folder picker opens on its own"
        );
        return;
    };
    /* The handle is kept as a number, because the state is shared between
    the server's threads and the windowing library's own type holds a
    raw pointer in some of its variants. */
    let RawWindowHandle::Win32(handle) = window_handle.as_raw() else {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the window is not a Windows window, so the folder picker opens on its own"
        );
        return;
    };
    let parent = xeloxy_ui::picker::ParentWindow::new(handle.hwnd.get());
    let state = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        let mut slot = state.window.write().await;
        *slot = Some(parent);
    });
}

/// Boot the shared state and serve the UI until the window closes.
async fn run_server(
    listener: tokio::net::TcpListener,
    shared: Arc<xeloxy_ui::state::AppState>,
) -> anyhow::Result<()> {
    let paths = shared.paths.clone();
    paths.ensure()?;
    let config = AppConfig::load(&paths)?;

    // The reminders are local. They fire whether or not the engine is on,
    // because a reminder is a note on this machine and not a request to a
    // model.
    shared.spawn_reminders();

    // Durable follow-ups are local too. Recovery runs before the drainer so
    // an interrupted admission is never sent again without proof.
    shared.spawn_followups();

    // The engine is the agent that answers. It is optional, and the
    // configuration decides whether it runs.
    if config.engine_enabled {
        let engine = shared.engine.clone();
        let bus = shared.bus.clone();
        /* The computer plugin reaches the bridge over loopback, so the
         * sidecar has to be told where the bridge is and how to prove it is
         * allowed in.  The token is handed through the runtime environment
         * and is never written to the configuration file. */
        let bridge_port = listener
            .local_addr()
            .map(|address| address.port())
            .unwrap_or(config.ui_port);
        engine
            .set_runtime_env(shared.computer_bridge.runtime_env(bridge_port))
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

/// Clear the cache when a reset asked for it.
///
/// The reset cannot remove the window's own folder while the window is
/// using it, so it leaves a marker in the profile. The marker is read
/// here, before the window is given the folder, and the folder is removed
/// then.
fn clear_a_scheduled_cache_reset(paths: &XeloxyPaths) {
    let marker = paths.config_dir().join(xeloxy_ui::cache_api::RESET_MARKER);
    if !marker.is_file() {
        return;
    }
    let cache = paths.cache_dir();
    if let Err(err) = std::fs::remove_dir_all(&cache) {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the cache could not be cleared: {err}"
        );
    }
    if let Err(err) = std::fs::remove_file(&marker) {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the reset marker could not be removed: {err}"
        );
    }
    tracing::info!(
        target: "xeloxy::desktop",
        "the cache was cleared because a reset asked for it"
    );
}

/// Remove the profile when a removal asked for it.
///
/// The profile cannot be removed while the app is using it, so the request
/// is left in a marker and the shell carries it out at the next start. The
/// pointer next to the program is taken away as well, so the app does not
/// open the profile that is being removed. The app carries on with the
/// profile it falls back to.
fn apply_a_scheduled_delete(paths: XeloxyPaths) -> XeloxyPaths {
    let marker = xeloxy_ui::profile_data::delete_marker_path(&paths);
    if !marker.is_file() {
        return paths;
    }
    let root = paths.root().to_path_buf();

    if let Some(pointer) = xeloxy_core::profile_pointer_path() {
        if let Ok(raw) = std::fs::read_to_string(&pointer) {
            if raw.trim() == root.to_string_lossy().trim() {
                if let Err(err) = std::fs::remove_file(&pointer) {
                    tracing::warn!(
                        target: "xeloxy::desktop",
                        "the profile pointer could not be removed: {err}"
                    );
                }
            }
        }
    }

    if !xeloxy_ui::profile_data::apply_a_scheduled_delete(&paths) {
        return paths;
    }
    XeloxyPaths::user_root()
}

/// Start the app again on another profile.
///
/// The new copy is started with the profile it is to open, and it waits for
/// this one to go, because the engine listens on a fixed port and this copy
/// still holds it. This copy answers the request first and goes a moment
/// later, so the person is told what happened.
fn start_again_on(profile: String) {
    let Ok(exe) = std::env::current_exe() else {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the program could not be found, so the app has to be started again by hand"
        );
        return;
    };
    let old_pid = std::process::id();
    let mut command = std::process::Command::new(exe);
    command.env("XELOXY_HOME", &profile);
    command.env("XELOXY_WAIT_FOR_PID", old_pid.to_string());
    match command.spawn() {
        Ok(_) => {
            tracing::info!(
                target: "xeloxy::desktop",
                "the app is starting again on {profile}"
            );
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(700)).await;
                std::process::exit(0);
            });
        }
        Err(err) => tracing::warn!(
            target: "xeloxy::desktop",
            "the app could not be started again: {err}"
        ),
    }
}

/// Wait for another copy of the app to go.
///
/// The engine listens on a fixed port, so the copy that is starting waits
/// for the one that is leaving to let go of it.
fn wait_for_another_copy() {
    let Ok(raw) = std::env::var("XELOXY_WAIT_FOR_PID") else {
        return;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        return;
    };
    for _ in 0..300 {
        if !process_is_running(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    tracing::warn!(
        target: "xeloxy::desktop",
        "the other copy of the app is still running after thirty seconds"
    );
}

/// Whether a process is still running.
///
/// The list of tasks is asked for rather than the process itself, so no
/// handle has to be opened on a process this app does not own.
fn process_is_running(pid: u32) -> bool {
    let filter = format!("PID eq {pid}");
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FI", &filter, "/NH", "/FO", "CSV"])
        .output()
    else {
        /* If the list cannot be read, the other copy is assumed to be
        still running, so this one waits rather than fighting for the
        port. */
        return true;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    !text.contains("No tasks") && text.contains(&format!("\"{pid}\""))
}

#[cfg(test)]
mod tests {
    use super::is_app_origin;

    fn url(text: &str) -> tauri::Url {
        text.parse().expect("a valid url")
    }

    #[test]
    fn the_apps_own_page_is_the_apps_own_origin() {
        let app = url("http://127.0.0.1:51234");
        assert!(is_app_origin(Some(&url("http://127.0.0.1:51234")), &app));
    }

    #[test]
    fn a_path_on_the_apps_page_is_still_the_apps_origin() {
        let app = url("http://127.0.0.1:51234");
        assert!(is_app_origin(
            Some(&url("http://127.0.0.1:51234/settings")),
            &app
        ));
    }

    #[test]
    fn another_page_on_the_same_machine_is_refused() {
        let app = url("http://127.0.0.1:51234");
        assert!(!is_app_origin(Some(&url("http://127.0.0.1:51235")), &app));
        assert!(!is_app_origin(Some(&url("http://localhost:51234")), &app));
    }

    #[test]
    fn a_page_from_the_internet_is_refused() {
        let app = url("http://127.0.0.1:51234");
        assert!(!is_app_origin(Some(&url("https://example.com")), &app));
        assert!(!is_app_origin(Some(&url("http://example.com:51234")), &app));
    }

    #[test]
    fn a_page_that_is_not_known_is_refused() {
        let app = url("http://127.0.0.1:51234");
        assert!(!is_app_origin(None, &app));
    }
}

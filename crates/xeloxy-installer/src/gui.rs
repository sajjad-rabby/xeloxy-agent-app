//! The window the person sees when they double-click the installer.
//!
//! The installer has two faces. The command line is for scripts and for
//! the release checks; this window is for a person. It shows the same
//! nine stages the command line prints, one at a time, and it says what
//! it found rather than asking the person to read a log file.
//!
//! The window is deliberately plain. It is a form with two paths, one
//! button and a log, and it does the same work the command line does.

#![cfg(windows)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetStockObject, COLOR_WINDOW, DEFAULT_GUI_FONT, HBRUSH, HGDIOBJ, SYSTEM_FIXED_FONT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The control identifiers.
const ID_INSTALL_DIR: i32 = 1001;
const ID_PROFILE_DIR: i32 = 1002;
const ID_CHANGE_INSTALL: i32 = 1003;
const ID_CHANGE_PROFILE: i32 = 1004;
const ID_INSTALL: i32 = 1005;
const ID_LAUNCH: i32 = 1006;
const ID_CLOSE: i32 = 1007;
const ID_LOG: i32 = 1008;
const ID_STATUS: i32 = 1009;

/// The message the worker thread sends when the log has grown.
const WM_APP_LOG: u32 = WM_APP + 1;
/// The message the worker thread sends when the install has finished.
const WM_APP_DONE: u32 = WM_APP + 2;

/// What the window knows.
#[derive(Default)]
struct UiState {
    install_dir: PathBuf,
    profile_dir: PathBuf,
    payload_dir: PathBuf,
    log: Vec<String>,
    installed: bool,
    failed: bool,
}

/// The one window's state.
///
/// There is only ever one installer window, so the state lives in one
/// place rather than being threaded through the window procedure.
fn state() -> Arc<Mutex<UiState>> {
    static STATE: OnceLock<Arc<Mutex<UiState>>> = OnceLock::new();
    STATE
        .get_or_init(|| Arc::new(Mutex::new(UiState::default())))
        .clone()
}

/// Show the installer window.
pub fn run() -> anyhow::Result<()> {
    unsafe { run_window() }
}

/// Create the window and run the message loop.
unsafe fn run_window() -> anyhow::Result<()> {
    let module = GetModuleHandleW(None)?;
    let hinstance = HINSTANCE(module.0);

    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(window_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: HICON::default(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: w!("XeloxyInstallerWindow"),
    };
    if RegisterClassW(&class) == 0 {
        anyhow::bail!("the installer window could not be registered");
    }

    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("XeloxyInstallerWindow"),
        w!("Install XELOXY"),
        WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        660,
        600,
        HWND::default(),
        HMENU::default(),
        hinstance,
        None,
    );
    if hwnd.0 == 0 {
        anyhow::bail!("the installer window could not be opened");
    }

    build_controls(hwnd);
    let _ = ShowWindow(hwnd, SW_SHOW);

    let mut message = MSG::default();
    while GetMessageW(&mut message, HWND::default(), 0, 0).as_bool() {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    Ok(())
}

/// Put the controls on the window.
unsafe fn build_controls(hwnd: HWND) {
    let font = GetStockObject(DEFAULT_GUI_FONT);
    let fixed = GetStockObject(SYSTEM_FIXED_FONT);

    label(hwnd, "XELOXY — Dream. Plan. Execute.", 0, 20, 16, 600, 24);
    label(
        hwnd,
        "The local agent. Everything runs on this machine.",
        0,
        20,
        42,
        600,
        20,
    );

    label(hwnd, "Program folder", 0, 20, 78, 200, 20);
    let install_edit = edit(hwnd, ID_INSTALL_DIR, 20, 100, 480, 26);
    button(hwnd, "Change…", ID_CHANGE_INSTALL, 510, 98, 110, 30);

    label(hwnd, "Profile folder", 0, 20, 138, 200, 20);
    let profile_edit = edit(hwnd, ID_PROFILE_DIR, 20, 160, 480, 26);
    button(hwnd, "Change…", ID_CHANGE_PROFILE, 510, 158, 110, 30);

    let install_button = button(hwnd, "Install XELOXY", ID_INSTALL, 20, 202, 200, 34);
    let _ = install_button;
    let status = label(hwnd, "", ID_STATUS, 20, 248, 600, 20);
    let _ = status;

    let log = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        w!("LISTBOX"),
        PCWSTR::null(),
        WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | WS_BORDER.0 | WS_VSCROLL.0),
        20,
        274,
        600,
        230,
        hwnd,
        HMENU(ID_LOG as isize),
        HINSTANCE::default(),
        None,
    );
    if log.0 != 0 {
        SendMessageW(log, WM_SETFONT, WPARAM(fixed.0 as usize), LPARAM(1));
    }

    let launch = button(hwnd, "Launch XELOXY", ID_LAUNCH, 20, 516, 170, 32);
    let _ = launch;
    button(hwnd, "Close", ID_CLOSE, 450, 516, 170, 32);

    // The paths start at the defaults the installer uses.
    let defaults = state();
    let (install_dir, profile_dir) = {
        let mut guard = defaults.lock().unwrap_or_else(|error| error.into_inner());
        guard.install_dir = crate::install::default_install_dir();
        guard.profile_dir = crate::install::default_profile_dir();
        guard.payload_dir = crate::default_payload_dir();
        (guard.install_dir.clone(), guard.profile_dir.clone())
    };
    write_edit(hwnd, ID_INSTALL_DIR, &install_dir.to_string_lossy());
    write_edit(hwnd, ID_PROFILE_DIR, &profile_dir.to_string_lossy());

    let _ = (install_edit, profile_edit);
    set_font(hwnd, ID_INSTALL_DIR, font);
    set_font(hwnd, ID_PROFILE_DIR, font);
}

/// A line of text.
unsafe fn label(hwnd: HWND, text: &str, id: i32, x: i32, y: i32, width: i32, height: i32) -> HWND {
    let wide = to_wide(text);
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("STATIC"),
        PCWSTR(wide.as_ptr()),
        WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0),
        x,
        y,
        width,
        height,
        hwnd,
        HMENU(id as isize),
        HINSTANCE::default(),
        None,
    )
}

/// A box the person can type in.
unsafe fn edit(hwnd: HWND, id: i32, x: i32, y: i32, width: i32, height: i32) -> HWND {
    CreateWindowExW(
        WS_EX_CLIENTEDGE,
        w!("EDIT"),
        PCWSTR::null(),
        WINDOW_STYLE(
            WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32,
        ),
        x,
        y,
        width,
        height,
        hwnd,
        HMENU(id as isize),
        HINSTANCE::default(),
        None,
    )
}

/// A button.
unsafe fn button(hwnd: HWND, text: &str, id: i32, x: i32, y: i32, width: i32, height: i32) -> HWND {
    let wide = to_wide(text);
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("BUTTON"),
        PCWSTR(wide.as_ptr()),
        WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0),
        x,
        y,
        width,
        height,
        hwnd,
        HMENU(id as isize),
        HINSTANCE::default(),
        None,
    )
}

/// Give a control the standard font.
unsafe fn set_font(hwnd: HWND, id: i32, font: HGDIOBJ) {
    let control = GetDlgItem(hwnd, id);
    SendMessageW(control, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
}

/// The window procedure.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xffff) as i32;
            match id {
                ID_CHANGE_INSTALL => choose_folder(hwnd, ID_INSTALL_DIR, true),
                ID_CHANGE_PROFILE => choose_folder(hwnd, ID_PROFILE_DIR, false),
                ID_INSTALL => start_install(hwnd),
                ID_LAUNCH => launch(hwnd),
                ID_CLOSE => PostQuitMessage(0),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_LOG => {
            refresh_log(hwnd);
            LRESULT(0)
        }
        WM_APP_DONE => {
            finish(hwnd);
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Let the person choose a folder.
unsafe fn choose_folder(hwnd: HWND, id: i32, is_install: bool) {
    let current = read_edit(hwnd, id);
    let mut dialog = rfd::FileDialog::new();
    dialog = dialog.set_title(if is_install {
        "Choose where XELOXY is installed"
    } else {
        "Choose where the XELOXY profile lives"
    });
    if let Some(parent) = PathBuf::from(&current).parent() {
        if parent.is_dir() {
            dialog = dialog.set_directory(parent);
        }
    }
    let Some(chosen) = dialog.pick_folder() else {
        return;
    };
    write_edit(hwnd, id, &chosen.to_string_lossy());
    let shared = state();
    let mut guard = shared.lock().unwrap_or_else(|error| error.into_inner());
    if is_install {
        guard.install_dir = chosen;
    } else {
        guard.profile_dir = chosen;
    }
}

/// Start the install on a worker thread.
unsafe fn start_install(hwnd: HWND) {
    let install_dir = PathBuf::from(read_edit(hwnd, ID_INSTALL_DIR));
    let profile_dir = PathBuf::from(read_edit(hwnd, ID_PROFILE_DIR));

    let payload_dir = {
        let shared = state();
        let mut guard = shared.lock().unwrap_or_else(|error| error.into_inner());
        guard.install_dir = install_dir.clone();
        guard.profile_dir = profile_dir.clone();
        guard.log.clear();
        guard.installed = false;
        guard.failed = false;
        guard.payload_dir.clone()
    };

    for id in [ID_INSTALL, ID_CHANGE_INSTALL, ID_CHANGE_PROFILE] {
        let _ = EnableWindow(GetDlgItem(hwnd, id), false);
    }
    let _ = EnableWindow(GetDlgItem(hwnd, ID_LAUNCH), false);
    set_status(hwnd, "Installing…");
    refresh_log(hwnd);

    let shared = state();
    let for_log = Arc::clone(&shared);
    let for_done = Arc::clone(&shared);
    std::thread::spawn(move || {
        let mut logger = |line: &str| {
            if let Ok(mut guard) = for_log.lock() {
                guard.log.push(line.to_string());
            }
            let _ = PostMessageW(hwnd, WM_APP_LOG, WPARAM(0), LPARAM(0));
        };
        let result = crate::run_install(install_dir, profile_dir, payload_dir, false, &mut logger);
        if let Ok(mut guard) = for_done.lock() {
            guard.installed = result.is_ok();
            guard.failed = result.is_err();
            if let Err(error) = &result {
                guard.log.push(format!("failed: {error}"));
            }
        }
        let _ = PostMessageW(hwnd, WM_APP_DONE, WPARAM(0), LPARAM(0));
    });
}

/// The install has finished.
unsafe fn finish(hwnd: HWND) {
    let (installed, failed) = {
        let shared = state();
        let guard = shared.lock().unwrap_or_else(|error| error.into_inner());
        (guard.installed, guard.failed)
    };
    for id in [ID_INSTALL, ID_CHANGE_INSTALL, ID_CHANGE_PROFILE] {
        let _ = EnableWindow(GetDlgItem(hwnd, id), true);
    }
    let _ = EnableWindow(GetDlgItem(hwnd, ID_LAUNCH), installed);
    if installed {
        set_status(hwnd, "XELOXY is installed. You can launch it now.");
    } else if failed {
        set_status(hwnd, "The install did not finish. The log above says why.");
    }
    refresh_log(hwnd);
}

/// Start the installed program.
unsafe fn launch(hwnd: HWND) {
    let install_dir = {
        let shared = state();
        let guard = shared.lock().unwrap_or_else(|error| error.into_inner());
        guard.install_dir.clone()
    };
    let program = install_dir.join("xeloxy-desktop.exe");
    if program.is_file() {
        let _ = std::process::Command::new(program).spawn();
        PostQuitMessage(0);
    } else {
        set_status(hwnd, "The program is not where the installer put it.");
    }
}

/// Redraw the log.
unsafe fn refresh_log(hwnd: HWND) {
    let log = GetDlgItem(hwnd, ID_LOG);
    let lines = {
        let shared = state();
        let guard = shared.lock().unwrap_or_else(|error| error.into_inner());
        guard.log.clone()
    };
    SendMessageW(log, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    for line in lines {
        let wide = to_wide(&line);
        SendMessageW(log, LB_ADDSTRING, WPARAM(0), LPARAM(wide.as_ptr() as isize));
    }
    let count = SendMessageW(log, LB_GETCOUNT, WPARAM(0), LPARAM(0)).0 as usize;
    if count > 0 {
        SendMessageW(log, LB_SETTOPINDEX, WPARAM(count - 1), LPARAM(0));
    }
}

/// Write the line under the buttons.
unsafe fn set_status(hwnd: HWND, text: &str) {
    let status = GetDlgItem(hwnd, ID_STATUS);
    write_edit(status, 0, text);
}

/// Read what is in a box.
unsafe fn read_edit(hwnd: HWND, id: i32) -> String {
    let control = if id == 0 { hwnd } else { GetDlgItem(hwnd, id) };
    let mut buffer = vec![0u16; 1024];
    let length = GetWindowTextW(control, &mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

/// Write into a box.
unsafe fn write_edit(hwnd: HWND, id: i32, text: &str) {
    let control = if id == 0 { hwnd } else { GetDlgItem(hwnd, id) };
    let wide = to_wide(text);
    let _ = SetWindowTextW(control, PCWSTR(wide.as_ptr()));
}

/// A string as the operating system wants it.
fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

use super::{CaptureFrame, DispatchOutcome};
use crate::protocol::{
    parse_key_chord, Action, AppInfo, ErrorCode, HelperError, KeyBase, Modifier, NamedKey,
    PhysicalRect, WindowIdentity, WindowInfo,
};
use crate::state::Observation;
use image::{ImageFormat, RgbaImage};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, TRUE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HDC, HGDIOBJ,
    ROP_CODE, SRCCOPY,
};
use windows::Win32::Storage::Xps::PrintWindow;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThreadId, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, VkKeyScanW, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
    MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EnumWindows, GetAncestor, GetForegroundWindow, GetMessageW,
    GetWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, PeekMessageW, PostThreadMessageW, SetForegroundWindow,
    SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx, GA_ROOT, GW_OWNER,
    HC_ACTION, HHOOK, LLKHF_INJECTED, LLMHF_INJECTED, MSG, PM_NOREMOVE, SW_RESTORE, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_QUIT,
};

static HUMAN_INTERRUPTED: AtomicBool = AtomicBool::new(false);
const OWN_INPUT_MARKER: usize = 0x5845_4C4F;

#[derive(Default)]
struct HeldState {
    keys: Vec<VIRTUAL_KEY>,
    buttons: Vec<MOUSE_EVENT_FLAGS>,
}

pub struct Control {
    cancelled: AtomicBool,
    cancel_epoch: AtomicU64,
    held: Mutex<HeldState>,
}

impl Control {
    fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            cancel_epoch: AtomicU64::new(0),
            held: Mutex::new(HeldState::default()),
        }
    }

    fn request_cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_epoch.fetch_add(1, Ordering::SeqCst);
    }

    /// Reset the cancelled flag only if no newer cancel has been requested
    /// since the given epoch was observed. Returns true when the flag was
    /// cleared, false when a cancel is still pending and must not be erased.
    fn reset_cancel(&self, epoch: u64) -> bool {
        if self.cancel_epoch.load(Ordering::SeqCst) == epoch {
            self.cancelled.store(false, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn current_epoch(&self) -> u64 {
        self.cancel_epoch.load(Ordering::SeqCst)
    }
}

pub struct NativePlatform {
    control: Control,
    interruption: InterruptionGuard,
}

impl NativePlatform {
    pub fn new() -> Self {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        Self {
            control: Control::new(),
            interruption: InterruptionGuard::new(),
        }
    }

    pub fn control(&self) -> &Control {
        &self.control
    }

    pub fn list_windows(&self) -> Result<Vec<WindowInfo>, HelperError> {
        let mut windows = Vec::new();
        for hwnd in visible_top_level_windows()? {
            if is_cloaked(hwnd) {
                continue;
            }
            let identity = match identity_for_hwnd(hwnd) {
                Ok(identity) => identity,
                Err(_) => continue,
            };
            let bounds = match window_bounds(hwnd) {
                Ok(bounds) => bounds,
                Err(_) => continue,
            };
            windows.push(WindowInfo {
                target: identity,
                title: window_title(hwnd),
                bounds,
            });
        }
        windows.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.target.hwnd.cmp(&right.target.hwnd))
        });
        Ok(windows)
    }

    pub fn list_apps(&self) -> Result<Vec<AppInfo>, HelperError> {
        let mut apps: HashMap<u32, AppInfo> = HashMap::new();
        for hwnd in visible_top_level_windows()? {
            if is_cloaked(hwnd) {
                continue;
            }
            if unsafe { GetWindow(hwnd, GW_OWNER).0 } != 0 {
                continue;
            }
            let identity = match identity_for_hwnd(hwnd) {
                Ok(identity) => identity,
                Err(_) => continue,
            };
            if apps.contains_key(&identity.pid) {
                continue;
            }
            let executable_path = match executable_path(identity.pid) {
                Ok(path) => path,
                Err(_) => continue,
            };
            apps.insert(
                identity.pid,
                AppInfo {
                    target: identity,
                    title: window_title(hwnd),
                    executable_path,
                },
            );
        }
        let mut apps: Vec<AppInfo> = apps.into_values().collect();
        apps.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.target.pid.cmp(&right.target.pid))
        });
        Ok(apps)
    }

    pub fn focus(&self, target: &WindowIdentity) -> Result<(), HelperError> {
        let hwnd = resolve_target(target)?;
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                return Err(HelperError::new(
                    ErrorCode::DispatchUncertain,
                    "Windows refused to foreground the requested window",
                ));
            }
            if GetForegroundWindow() != hwnd {
                return Err(HelperError::new(
                    ErrorCode::DispatchUncertain,
                    "the requested window did not become foreground",
                ));
            }
            if identity_for_hwnd(hwnd)? != *target {
                return Err(HelperError::new(
                    ErrorCode::TargetUnknown,
                    "the target process changed while the window was being focused",
                ));
            }
        }
        Ok(())
    }

    pub fn capture(&self, target: &WindowIdentity) -> Result<CaptureFrame, HelperError> {
        let hwnd = resolve_target(target)?;
        unsafe {
            if IsIconic(hwnd).as_bool() {
                return Err(HelperError::new(
                    ErrorCode::TargetMoved,
                    "the target window is minimized",
                ));
            }
        }
        let bounds = window_bounds(hwnd)?;
        capture_hwnd(hwnd, target, bounds)
    }

    pub(crate) fn dispatch(
        &self,
        control: &Control,
        target: &WindowIdentity,
        observation: &Observation,
        actions: &[Action],
    ) -> Result<DispatchOutcome, HelperError> {
        if !self.interruption.available() {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "person-interruption detection is unavailable; no input was dispatched",
            )
            .with_detail("may_have_acted", false)
            .with_detail("actions_replayed", false));
        }

        let hwnd = resolve_target(target)?;
        unsafe {
            if IsIconic(hwnd).as_bool() {
                return Err(HelperError::new(
                    ErrorCode::TargetMoved,
                    "the target window is minimized",
                ));
            }
        }
        ensure_foreground(hwnd)?;

        let mut applied = 0usize;
        for action in actions {
            if let Some(error) = stop_error(control, &self.interruption, applied) {
                return Err(error);
            }
            if let Err(mut error) = ensure_geometry(hwnd, observation.bounds) {
                error
                    .details
                    .entry("actions_applied")
                    .or_insert(serde_json::json!(applied));
                error
                    .details
                    .entry("may_have_acted")
                    .or_insert(serde_json::json!(applied > 0));
                error
                    .details
                    .entry("actions_replayed")
                    .or_insert(serde_json::json!(false));
                return Err(error);
            }
            if let Err(mut error) = self.dispatch_action(control, hwnd, observation.bounds, action)
            {
                error
                    .details
                    .entry("actions_applied")
                    .or_insert(serde_json::json!(applied));
                error
                    .details
                    .entry("may_have_acted")
                    .or_insert(serde_json::json!(true));
                error
                    .details
                    .entry("actions_replayed")
                    .or_insert(serde_json::json!(false));
                return Err(error);
            }
            applied += 1;
            if let Some(error) = stop_error(control, &self.interruption, applied) {
                return Err(error);
            }
        }

        Ok(DispatchOutcome {
            actions_applied: applied,
        })
    }

    fn dispatch_action(
        &self,
        control: &Control,
        hwnd: HWND,
        bounds: PhysicalRect,
        action: &Action,
    ) -> Result<(), HelperError> {
        match action {
            Action::Move { x, y } => self.move_relative(control, bounds, *x, *y),
            Action::Click { x, y } => self.click(control, bounds, *x, *y, 1, false),
            Action::DoubleClick { x, y } => self.click(control, bounds, *x, *y, 2, false),
            Action::TripleClick { x, y } => self.click(control, bounds, *x, *y, 3, false),
            Action::RightClick { x, y } => self.click(control, bounds, *x, *y, 1, true),
            Action::Scroll {
                x,
                y,
                delta_x,
                delta_y,
            } => {
                self.move_relative(control, bounds, *x, *y)?;
                self.scroll(control, *delta_x, *delta_y)
            }
            Action::Drag {
                points,
                duration_ms,
            } => self.drag(control, hwnd, bounds, points, *duration_ms),
            Action::Type { text } => self.type_text(control, text),
            Action::Key { key } => {
                let chord = parse_key_chord(key)?;
                self.key_chord(control, &chord)
            }
            Action::Wait { duration_ms } => self.wait(control, *duration_ms),
        }
    }

    fn move_relative(
        &self,
        control: &Control,
        bounds: PhysicalRect,
        x: i32,
        y: i32,
    ) -> Result<(), HelperError> {
        move_mouse(control, bounds.x + x, bounds.y + y)
    }

    fn click(
        &self,
        control: &Control,
        bounds: PhysicalRect,
        x: i32,
        y: i32,
        count: usize,
        right: bool,
    ) -> Result<(), HelperError> {
        self.move_relative(control, bounds, x, y)?;
        for _ in 0..count {
            mouse_button(control, right, true)?;
            mouse_button(control, right, false)?;
        }
        Ok(())
    }

    fn scroll(&self, control: &Control, delta_x: i32, delta_y: i32) -> Result<(), HelperError> {
        let mut inputs = Vec::new();
        if delta_y != 0 {
            inputs.push(mouse_input(0, 0, delta_y as u32, MOUSEEVENTF_WHEEL));
        }
        if delta_x != 0 {
            inputs.push(mouse_input(0, 0, delta_x as u32, MOUSEEVENTF_HWHEEL));
        }
        send_inputs(control, &inputs)
    }

    fn drag(
        &self,
        control: &Control,
        hwnd: HWND,
        bounds: PhysicalRect,
        points: &[crate::protocol::Point],
        duration_ms: u64,
    ) -> Result<(), HelperError> {
        if points.len() < 2 {
            return Err(HelperError::invalid("drag requires at least two points"));
        }
        self.move_relative(control, bounds, points[0].x, points[0].y)?;
        mouse_button(control, false, true)?;

        let segments = points.len().saturating_sub(1);
        let per_segment = (duration_ms / segments as u64).max(1);
        for point in &points[1..] {
            if let Some(error) = stop_error(control, &self.interruption, 0) {
                let _ = mouse_button(control, false, false);
                return Err(error);
            }
            if let Err(error) = ensure_geometry(hwnd, bounds) {
                let _ = mouse_button(control, false, false);
                return Err(error);
            }
            self.move_relative(control, bounds, point.x, point.y)?;
            interruptible_sleep(control, &self.interruption, per_segment)?;
        }
        mouse_button(control, false, false)?;
        Ok(())
    }

    fn type_text(&self, control: &Control, text: &str) -> Result<(), HelperError> {
        for character in text.chars() {
            if let Some(error) = stop_error(control, &self.interruption, 0) {
                return Err(error);
            }
            let mut encoded = [0u16; 2];
            for unit in character.encode_utf16(&mut encoded) {
                send_inputs(control, &unicode_inputs(*unit))?;
            }
        }
        Ok(())
    }

    fn key_chord(
        &self,
        control: &Control,
        chord: &crate::protocol::KeyChord,
    ) -> Result<(), HelperError> {
        let mut modifiers = chord.modifiers.clone();
        let (key_input, key_release, used_keys) = match chord.key {
            KeyBase::Character(character) if modifiers.is_empty() => {
                let mut encoded = [0u16; 2];
                let units: Vec<u16> = character.encode_utf16(&mut encoded).to_vec();
                if units.len() == 1 {
                    (
                        unicode_inputs(units[0])[0],
                        unicode_inputs(units[0])[1],
                        Vec::new(),
                    )
                } else {
                    let mut inputs = Vec::new();
                    for unit in units {
                        inputs.extend(unicode_inputs(unit));
                    }
                    return send_inputs(control, &inputs);
                }
            }
            KeyBase::Character(character) => {
                let scan = unsafe { VkKeyScanW(character as u16) };
                if scan == -1 {
                    return Err(HelperError::unsupported(
                        "key cannot be represented on this layout",
                    ));
                }
                let shift_required = (scan >> 8) & 1 != 0;
                if shift_required && !modifiers.contains(&Modifier::Shift) {
                    modifiers.push(Modifier::Shift);
                }
                let virtual_key = VIRTUAL_KEY((scan & 0xff) as u16);
                (
                    keyboard_input(virtual_key, false),
                    keyboard_input(virtual_key, true),
                    vec![virtual_key],
                )
            }
            KeyBase::Named(named) => {
                let virtual_key = named_virtual_key(named);
                (
                    keyboard_input(virtual_key, false),
                    keyboard_input(virtual_key, true),
                    vec![virtual_key],
                )
            }
            KeyBase::Function(number) => {
                let virtual_key = VIRTUAL_KEY(0x6f + u16::from(number));
                (
                    keyboard_input(virtual_key, false),
                    keyboard_input(virtual_key, true),
                    vec![virtual_key],
                )
            }
        };

        let mut inputs = Vec::new();
        let mut modifier_keys = Vec::new();
        let mut used_keys = used_keys;
        for modifier in modifiers {
            let virtual_key = modifier_virtual_key(modifier);
            modifier_keys.push(virtual_key);
            used_keys.push(virtual_key);
            inputs.push(keyboard_input(virtual_key, false));
        }
        inputs.push(key_input);
        inputs.push(key_release);
        for virtual_key in modifier_keys.iter().rev() {
            inputs.push(keyboard_input(*virtual_key, true));
        }

        let mut held = control
            .held
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for virtual_key in &used_keys {
            if !held.keys.contains(virtual_key) {
                held.keys.push(*virtual_key);
            }
        }
        send_inputs_locked(&mut held, &inputs)?;
        for virtual_key in used_keys {
            held.keys.retain(|held_key| *held_key != virtual_key);
        }
        Ok(())
    }

    fn wait(&self, control: &Control, duration_ms: u64) -> Result<(), HelperError> {
        interruptible_sleep(control, &self.interruption, duration_ms)
    }

    pub fn request_cancel(&self, control: &Control) {
        control.request_cancel();
    }

    pub fn reset_cancel(&self, control: &Control, epoch: u64) -> bool {
        control.reset_cancel(epoch)
    }

    pub fn current_epoch(&self, control: &Control) -> u64 {
        control.current_epoch()
    }

    pub fn release_all(&self, control: &Control) -> bool {
        release_all(control)
    }

    pub fn pause(&self, control: &Control) -> Result<(), HelperError> {
        control.request_cancel();
        let cleanup_ok = release_all(control);
        if !cleanup_ok {
            return Err(HelperError::new(
                ErrorCode::CleanupPending,
                "pause requested but injected keys or buttons could not be released",
            ));
        }
        Ok(())
    }

    pub fn resume(&self, control: &Control) -> Result<(), HelperError> {
        let cleanup_ok = release_all(control);
        if !cleanup_ok {
            return Err(HelperError::new(
                ErrorCode::CleanupPending,
                "resume requested but injected keys or buttons could not be released",
            ));
        }
        Ok(())
    }

    pub fn close(&self, control: &Control) -> bool {
        control.request_cancel();
        release_all(control)
    }

    pub fn interruption_available(&self) -> bool {
        self.interruption.available()
    }
}

impl Default for NativePlatform {
    fn default() -> Self {
        Self::new()
    }
}

fn stop_error(
    control: &Control,
    interruption: &InterruptionGuard,
    applied: usize,
) -> Option<HelperError> {
    if control.is_cancelled() {
        return Some(
            HelperError::new(ErrorCode::Cancelled, "the input batch was cancelled")
                .with_detail("may_have_acted", applied > 0)
                .with_detail("actions_replayed", false)
                .with_detail("actions_applied", applied),
        );
    }
    if interruption.take_interruption() {
        return Some(
            HelperError::new(
                ErrorCode::PersonInterrupted,
                "person mouse or keyboard activity interrupted the input batch",
            )
            .with_detail("may_have_acted", true)
            .with_detail("actions_replayed", false)
            .with_detail("actions_applied", applied),
        );
    }
    None
}

fn interruptible_sleep(
    control: &Control,
    interruption: &InterruptionGuard,
    duration_ms: u64,
) -> Result<(), HelperError> {
    let deadline = std::time::Instant::now() + Duration::from_millis(duration_ms);
    while std::time::Instant::now() < deadline {
        if let Some(error) = stop_error(control, interruption, 0) {
            return Err(error);
        }
        thread::sleep(Duration::from_millis(10.min(duration_ms.max(1))));
    }
    Ok(())
}

fn ensure_geometry(hwnd: HWND, expected: PhysicalRect) -> Result<(), HelperError> {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return Err(HelperError::new(
                ErrorCode::TargetMoved,
                "the target window was minimized during the input batch",
            ));
        }
    }
    let current = window_bounds(hwnd)?;
    if current != expected {
        return Err(HelperError::new(
            ErrorCode::TargetMoved,
            "the target window moved or was resized during the input batch",
        ));
    }
    Ok(())
}

fn ensure_foreground(hwnd: HWND) -> Result<(), HelperError> {
    unsafe {
        if GetForegroundWindow() == hwnd {
            return Ok(());
        }
        if !SetForegroundWindow(hwnd).as_bool() {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "the target window could not be brought to the foreground",
            ));
        }
        if GetForegroundWindow() != hwnd {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "another window remained foreground; no input was dispatched",
            ));
        }
    }
    Ok(())
}

fn resolve_target(target: &WindowIdentity) -> Result<HWND, HelperError> {
    let hwnd_value = target.hwnd_value()?;
    let hwnd = HWND(hwnd_value as isize);
    let current = identity_for_hwnd(hwnd)?;
    if current != *target {
        return Err(HelperError::new(
            ErrorCode::TargetUnknown,
            "the HWND, PID, and process start time do not identify the same process",
        ));
    }
    Ok(hwnd)
}

fn identity_for_hwnd(hwnd: HWND) -> Result<WindowIdentity, HelperError> {
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return Err(HelperError::new(
                ErrorCode::TargetClosed,
                "the target window no longer exists",
            ));
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return Err(HelperError::new(
                ErrorCode::TargetClosed,
                "the target window has no owning process",
            ));
        }
        let start = process_start_time(pid)?;
        Ok(WindowIdentity::new(hwnd.0 as u64, pid, start))
    }
}

fn process_start_time(pid: u32) -> Result<u64, HelperError> {
    unsafe {
        let handle =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|error| {
                HelperError::new(
                    ErrorCode::TargetUnknown,
                    format!("could not query the target process: {error}"),
                )
            })?;
        let handle = ProcessHandle(handle);
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        GetProcessTimes(handle.0, &mut creation, &mut exit, &mut kernel, &mut user).map_err(
            |error| {
                HelperError::new(
                    ErrorCode::TargetUnknown,
                    format!("could not read the target process start time: {error}"),
                )
            },
        )?;
        Ok((u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime))
    }
}

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn executable_path(pid: u32) -> Result<String, HelperError> {
    unsafe {
        let handle =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|error| {
                HelperError::new(
                    ErrorCode::TargetUnknown,
                    format!("could not query an app executable path: {error}"),
                )
            })?;
        let handle = ProcessHandle(handle);
        let mut buffer = vec![0u16; 32_768];
        let mut length = buffer.len() as u32;
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .map_err(|error| {
            HelperError::new(
                ErrorCode::TargetUnknown,
                format!("could not read an app executable path: {error}"),
            )
        })?;
        Ok(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

fn visible_top_level_windows() -> Result<Vec<HWND>, HelperError> {
    unsafe {
        let mut handles = Vec::new();
        EnumWindows(
            Some(enum_windows_callback),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        )
        .map_err(|error| {
            HelperError::new(
                ErrorCode::DispatchUncertain,
                format!("could not enumerate top-level windows: {error}"),
            )
        })?;
        Ok(handles
            .into_iter()
            .filter(|hwnd| IsWindowVisible(*hwnd).as_bool())
            .filter(|hwnd| GetAncestor(*hwnd, GA_ROOT) == *hwnd)
            .collect())
    }
}

unsafe extern "system" fn enum_windows_callback(
    hwnd: HWND,
    parameter: LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let pointer = parameter.0 as *mut Vec<HWND>;
    if !pointer.is_null() {
        (*pointer).push(hwnd);
    }
    TRUE
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0i32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut i32 as *mut std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

fn window_title(hwnd: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd);
        if length <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..copied as usize])
    }
}

fn window_bounds(hwnd: HWND) -> Result<PhysicalRect, HelperError> {
    unsafe {
        let mut rect = RECT::default();
        let dwm = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut std::ffi::c_void,
            std::mem::size_of::<RECT>() as u32,
        );
        if dwm.is_err() {
            GetWindowRect(hwnd, &mut rect).map_err(|error| {
                HelperError::new(
                    ErrorCode::TargetMoved,
                    format!("could not read the target window bounds: {error}"),
                )
            })?;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return Err(HelperError::new(
                ErrorCode::TargetMoved,
                "the target window has no physical capture area",
            ));
        }
        Ok(PhysicalRect {
            x: rect.left,
            y: rect.top,
            width: width as u32,
            height: height as u32,
        })
    }
}

struct GdiResources {
    hwnd: HWND,
    window_dc: HDC,
    memory_dc: HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    previous: HGDIOBJ,
}

impl Drop for GdiResources {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.memory_dc, self.previous);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.memory_dc);
            let _ = ReleaseDC(self.hwnd, self.window_dc);
        }
    }
}

fn capture_hwnd(
    hwnd: HWND,
    target: &WindowIdentity,
    bounds: PhysicalRect,
) -> Result<CaptureFrame, HelperError> {
    unsafe {
        let window_dc = GetDC(hwnd);
        if window_dc.is_invalid() {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "could not obtain the selected window device context",
            ));
        }
        let memory_dc = CreateCompatibleDC(window_dc);
        if memory_dc.is_invalid() {
            let _ = ReleaseDC(hwnd, window_dc);
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "could not create a selected-window capture context",
            ));
        }

        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bounds.width as i32,
                biHeight: -(bounds.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: bounds.width * bounds.height * 4,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(
            memory_dc,
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            HANDLE::default(),
            0,
        ) {
            Ok(bitmap) => bitmap,
            Err(error) => {
                let _ = DeleteDC(memory_dc);
                let _ = ReleaseDC(hwnd, window_dc);
                return Err(HelperError::new(
                    ErrorCode::DispatchUncertain,
                    format!("could not allocate the selected-window capture: {error}"),
                ));
            }
        };
        let previous = SelectObject(memory_dc, bitmap);
        let resources = GdiResources {
            hwnd,
            window_dc,
            memory_dc,
            bitmap,
            previous,
        };

        let printed = PrintWindow(
            hwnd,
            memory_dc,
            windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2),
        );
        if !printed.as_bool() {
            let copied = BitBlt(
                memory_dc,
                0,
                0,
                bounds.width as i32,
                bounds.height as i32,
                window_dc,
                0,
                0,
                ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
            );
            if copied.is_err() {
                drop(resources);
                return Err(HelperError::new(
                    ErrorCode::DispatchUncertain,
                    "the selected window could not be captured",
                ));
            }
        }

        if bits.is_null() {
            drop(resources);
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                "the selected-window capture buffer was empty",
            ));
        }
        let byte_count = bounds.width as usize * bounds.height as usize * 4;
        let bgra = std::slice::from_raw_parts(bits as *const u8, byte_count);
        let mut rgba = Vec::with_capacity(byte_count);
        for pixel in bgra.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }

        let current_identity = identity_for_hwnd(hwnd)?;
        if current_identity != *target {
            drop(resources);
            return Err(HelperError::new(
                ErrorCode::TargetUnknown,
                "the target process changed while the window was being captured",
            ));
        }

        let frame_id = frame_identity(bounds.width, bounds.height, &rgba);
        let image = RgbaImage::from_raw(bounds.width, bounds.height, rgba).ok_or_else(|| {
            HelperError::new(
                ErrorCode::DispatchUncertain,
                "the selected-window pixels had invalid dimensions",
            )
        })?;
        let mut png = Vec::new();
        if let Err(error) = image.write_to(&mut Cursor::new(&mut png), ImageFormat::Png) {
            return Err(HelperError::new(
                ErrorCode::DispatchUncertain,
                format!("could not encode the selected-window PNG: {error}"),
            ));
        }
        drop(resources);

        Ok(CaptureFrame {
            target: target.clone(),
            frame_id,
            bounds,
            width: bounds.width,
            height: bounds.height,
            png,
        })
    }
}

fn frame_identity(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"xeloxy-window-frame-v1\0");
    digest.update(width.to_le_bytes());
    digest.update(height.to_le_bytes());
    digest.update(rgba);
    let bytes = digest.finalize();
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn mouse_input(dx: i32, dy: i32, data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT_MARKER,
            },
        },
    }
}

fn keyboard_input(virtual_key: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: virtual_key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT_MARKER,
            },
        },
    }
}

fn unicode_inputs(unit: u16) -> [INPUT; 2] {
    [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: OWN_INPUT_MARKER,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: OWN_INPUT_MARKER,
                },
            },
        },
    ]
}

fn send_inputs(control: &Control, inputs: &[INPUT]) -> Result<(), HelperError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let mut held = control
        .held
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    send_inputs_locked(&mut held, inputs)
}

fn move_mouse(control: &Control, x: i32, y: i32) -> Result<(), HelperError> {
    unsafe {
        let left = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_XVIRTUALSCREEN,
        );
        let top = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_YVIRTUALSCREEN,
        );
        let width = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_CXVIRTUALSCREEN,
        );
        let height = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_CYVIRTUALSCREEN,
        );
        if width <= 1
            || height <= 1
            || x < left
            || y < top
            || x >= left + width
            || y >= top + height
        {
            return Err(HelperError::new(
                ErrorCode::OutOfBounds,
                "the physical coordinate is outside the virtual desktop",
            ));
        }
        let normalized_x = ((x - left) as i64 * 65_535 / (width as i64 - 1)) as i32;
        let normalized_y = ((y - top) as i64 * 65_535 / (height as i64 - 1)) as i32;
        let flags = MOUSE_EVENT_FLAGS(
            MOUSEEVENTF_MOVE.0 | MOUSEEVENTF_ABSOLUTE.0 | MOUSEEVENTF_VIRTUALDESK.0,
        );
        send_inputs(
            control,
            &[mouse_input(normalized_x, normalized_y, 0, flags)],
        )
    }
}

fn mouse_button(control: &Control, right: bool, down: bool) -> Result<(), HelperError> {
    let (flag, release_flag) = match (right, down) {
        (false, true) => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        (false, false) => (MOUSEEVENTF_LEFTUP, MOUSEEVENTF_LEFTUP),
        (true, true) => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        (true, false) => (MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_RIGHTUP),
    };
    {
        let mut held = control
            .held
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        send_inputs_locked(&mut held, &[mouse_input(0, 0, 0, flag)])?;
        if down {
            if !held.buttons.contains(&release_flag) {
                held.buttons.push(release_flag);
            }
        } else {
            held.buttons.retain(|held_flag| *held_flag != release_flag);
        }
    }
    Ok(())
}

fn send_inputs_locked(_held: &mut HeldState, inputs: &[INPUT]) -> Result<(), HelperError> {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        let error_code = unsafe { windows::Win32::Foundation::GetLastError().0 };
        return Err(HelperError::new(
            ErrorCode::DispatchUncertain,
            format!(
                "SendInput dispatched only {sent} of {} events",
                inputs.len()
            ),
        )
        .with_detail("last_error", error_code));
    }
    Ok(())
}

fn release_all(control: &Control) -> bool {
    // Drain the held set first and attempt each release exactly once. The
    // old loop pushed a failed item back and popped it again, so one failed
    // SendInput spun forever while holding the mutex that cancel, pause and
    // close all need. Failures are put back so a later call can retry them.
    let (keys, buttons) = {
        let mut held = control
            .held
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        (
            std::mem::take(&mut held.keys),
            std::mem::take(&mut held.buttons),
        )
    };
    let mut success = true;
    let mut failed_keys = Vec::new();
    for virtual_key in keys {
        let sent = unsafe {
            SendInput(
                &[keyboard_input(virtual_key, true)],
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        if sent != 1 {
            success = false;
            failed_keys.push(virtual_key);
        }
    }
    let mut failed_buttons = Vec::new();
    for flag in buttons {
        let sent = unsafe {
            SendInput(
                &[mouse_input(0, 0, 0, flag)],
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        if sent != 1 {
            success = false;
            failed_buttons.push(flag);
        }
    }
    if !failed_keys.is_empty() || !failed_buttons.is_empty() {
        let mut held = control
            .held
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        held.keys.extend(failed_keys);
        held.buttons.extend(failed_buttons);
    }
    success
}

fn modifier_virtual_key(modifier: Modifier) -> VIRTUAL_KEY {
    match modifier {
        Modifier::Control => VK_CONTROL,
        Modifier::Alt => VK_MENU,
        Modifier::Shift => VK_SHIFT,
        Modifier::Windows => VK_LWIN,
    }
}

fn named_virtual_key(key: NamedKey) -> VIRTUAL_KEY {
    match key {
        NamedKey::Enter => VIRTUAL_KEY(0x0d),
        NamedKey::Tab => VIRTUAL_KEY(0x09),
        NamedKey::Escape => VIRTUAL_KEY(0x1b),
        NamedKey::Space => VIRTUAL_KEY(0x20),
        NamedKey::Backspace => VIRTUAL_KEY(0x08),
        NamedKey::Delete => VIRTUAL_KEY(0x2e),
        NamedKey::Insert => VIRTUAL_KEY(0x2d),
        NamedKey::Home => VIRTUAL_KEY(0x24),
        NamedKey::End => VIRTUAL_KEY(0x23),
        NamedKey::PageUp => VIRTUAL_KEY(0x21),
        NamedKey::PageDown => VIRTUAL_KEY(0x22),
        NamedKey::Up => VIRTUAL_KEY(0x26),
        NamedKey::Down => VIRTUAL_KEY(0x28),
        NamedKey::Left => VIRTUAL_KEY(0x25),
        NamedKey::Right => VIRTUAL_KEY(0x27),
    }
}

struct InterruptionGuard {
    thread_id: u32,
    available: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl InterruptionGuard {
    fn new() -> Self {
        let available = Arc::new(AtomicBool::new(false));
        let thread_available = Arc::clone(&available);
        let (sender, receiver) = mpsc::channel();
        let join = thread::spawn(move || hook_loop(thread_available, sender));
        let (thread_id, ready) = receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or((0, false));
        if !ready {
            HUMAN_INTERRUPTED.store(false, Ordering::SeqCst);
        }
        Self {
            thread_id,
            available,
            join: Mutex::new(Some(join)),
        }
    }

    fn available(&self) -> bool {
        self.available.load(Ordering::SeqCst)
    }

    fn take_interruption(&self) -> bool {
        HUMAN_INTERRUPTED.swap(false, Ordering::SeqCst)
    }
}

impl Drop for InterruptionGuard {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(join) = self
            .join
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            let _ = join.join();
        }
    }
}

fn hook_loop(available: Arc<AtomicBool>, sender: mpsc::Sender<(u32, bool)>) {
    unsafe {
        let thread_id = GetCurrentThreadId();
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, HWND::default(), 0, 0, PM_NOREMOVE);
        let module = match GetModuleHandleW(PCWSTR::null()) {
            Ok(module) => HINSTANCE(module.0),
            Err(_) => {
                let _ = sender.send((thread_id, false));
                return;
            }
        };
        let mouse_hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_callback), module, 0)
        {
            Ok(hook) => hook,
            Err(_) => {
                let _ = sender.send((thread_id, false));
                return;
            }
        };
        let keyboard_hook =
            match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_callback), module, 0) {
                Ok(hook) => hook,
                Err(_) => {
                    let _ = UnhookWindowsHookEx(mouse_hook);
                    let _ = sender.send((thread_id, false));
                    return;
                }
            };
        available.store(true, Ordering::SeqCst);
        let _ = sender.send((thread_id, true));

        loop {
            let result = GetMessageW(&mut message, HWND::default(), 0, 0);
            if result.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        let _ = UnhookWindowsHookEx(keyboard_hook);
        let _ = UnhookWindowsHookEx(mouse_hook);
    }
}

unsafe extern "system" fn mouse_hook_callback(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 && lparam.0 != 0 {
        let hook = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::MSLLHOOKSTRUCT);
        if hook.flags & LLMHF_INJECTED == 0 {
            HUMAN_INTERRUPTED.store(true, Ordering::SeqCst);
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}

unsafe extern "system" fn keyboard_hook_callback(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 && lparam.0 != 0 {
        let hook = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::KBDLLHOOKSTRUCT);
        if hook.flags.0 & LLKHF_INJECTED.0 == 0 {
            HUMAN_INTERRUPTED.store(true, Ordering::SeqCst);
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}

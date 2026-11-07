//! Test support for code that touches the real Windows credential store.
//!
//! The Windows Credential Manager is one machine-global store. Two test
//! binaries that write and delete credentials at the same time can make
//! the operating system fail one of the calls, even when the credential
//! names differ. Every test that touches the real vault therefore takes
//! the guard in this module first.
//!
//! The guard is a named operating system mutex, so it serializes test
//! binaries as well as tests inside one binary.

use std::sync::{Mutex, MutexGuard, OnceLock};

static VAULT_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

/// The name of the machine-wide mutex.
#[cfg(windows)]
const MUTEX_NAME: &str = "xeloxy-test-vault-guard";

/// A guard that keeps every vault-touching test on this machine
/// serialized.
pub struct VaultGuard {
    _process: MutexGuard<'static, ()>,
    #[cfg(windows)]
    _machine: Option<NamedMutex>,
}

/// Hold this guard for the duration of any test that touches the real
/// credential vault.
pub fn vault_guard() -> VaultGuard {
    let process = VAULT_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    #[cfg(windows)]
    let machine = NamedMutex::acquire(MUTEX_NAME);

    VaultGuard {
        _process: process,
        #[cfg(windows)]
        _machine: machine,
    }
}

/// A named operating system mutex.
#[cfg(windows)]
struct NamedMutex {
    handle: *mut std::ffi::c_void,
}

#[cfg(windows)]
impl NamedMutex {
    /// Acquire the named mutex, waiting for it if another process holds it.
    fn acquire(name: &str) -> Option<Self> {
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "kernel32")]
        extern "system" {
            fn CreateMutexW(
                attributes: *mut std::ffi::c_void,
                initial_owner: i32,
                name: *const u16,
            ) -> *mut std::ffi::c_void;
            fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }

        const WAIT_OBJECT_0: u32 = 0;
        const WAIT_ABANDONED: u32 = 0x80;

        let wide: Vec<u16> = std::ffi::OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // The mutex is created without an initial owner and then waited
        // for, so the caller owns it only when the wait succeeds.
        let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, wide.as_ptr()) };
        if handle.is_null() {
            return None;
        }

        let waited = unsafe { WaitForSingleObject(handle, 120_000) };
        if waited != WAIT_OBJECT_0 && waited != WAIT_ABANDONED {
            unsafe { CloseHandle(handle) };
            return None;
        }

        Some(Self { handle })
    }
}

#[cfg(windows)]
impl Drop for NamedMutex {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        extern "system" {
            fn ReleaseMutex(handle: *mut std::ffi::c_void) -> i32;
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }
        unsafe {
            ReleaseMutex(self.handle);
            CloseHandle(self.handle);
        }
    }
}

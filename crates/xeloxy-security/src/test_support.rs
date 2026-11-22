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

use crate::vault::CredentialVault;

static VAULT_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

/// A vault that writes to the real Windows credential manager under a name
/// only this test uses, and removes every credential it created when the
/// last copy of it is dropped.
///
/// The Windows credential manager is one machine-global store. A test that
/// writes to it and does not clean up leaves the entry behind for good, so
/// the test suite would slowly fill the person's credential store with
/// entries that mean nothing. This vault removes its own entries when the
/// test finishes, whether the test remembered to do it or not.
///
/// The index directory has to live inside the test's own temporary
/// directory, so the caller passes it in.
pub fn test_vault(tag: &str, index_dir: impl Into<std::path::PathBuf>) -> CredentialVault {
    let prefix = format!("XELOXY-TEST-{tag}-{}/", uuid::Uuid::new_v4().simple());
    CredentialVault::with_cleanup(prefix, index_dir)
}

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

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::vault::CredentialKind;

    /// A test vault takes its credentials with it when it goes.
    ///
    /// The Windows credential manager is machine-global and cannot be
    /// emptied by deleting a profile, so a test that leaves an entry behind
    /// leaves it behind for good. The vault removes its own entries.
    #[test]
    fn a_test_vault_removes_its_credentials_when_it_is_dropped() {
        let _guard = vault_guard();
        let dir = tempfile::tempdir().expect("a temporary directory");
        let name = "provider/example";

        let prefix = {
            let vault = test_vault("cleanup", dir.path());
            let target = vault.target_for(name);
            let prefix = target
                .strip_suffix(name)
                .expect("the target ends with the name")
                .to_string();
            vault
                .store(name, "a-test-value", CredentialKind::ProviderApiKey)
                .expect("the credential is stored");
            assert!(
                vault.contains(name),
                "the credential is there while the vault is alive"
            );
            prefix
        };

        let check = CredentialVault::with_prefix_and_index_dir(prefix, dir.path());
        assert!(
            !check.contains(name),
            "the credential must not outlive the test vault"
        );
    }
}

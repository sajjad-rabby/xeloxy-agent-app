//! Windows Credential Manager backed secret store.
//!
//! XELOXY never writes a secret to disk, to a JSON file, to a log line or to
//! frontend state. Provider API keys, OAuth refresh tokens and the OpenCode
//! server password live in the OS credential vault and are only ever handed to
//! the process that needs them.
//!
//! The implementation talks to `advapi32!CredWriteW` / `CredReadW` /
//! `CredDeleteW` directly. That keeps the dependency surface tiny (no
//! `windows` crate, no C toolchain) while still using the real OS vault.

#[cfg(windows)]
use std::ptr;

use serde::{Deserialize, Serialize};

/// Errors raised by the credential vault.
#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("credential store is not available on this platform")]
    UnsupportedPlatform,

    #[error("credential `{name}` was not found in the vault")]
    NotFound { name: String },

    #[error("windows credential api failed: {0}")]
    Api(String),

    #[error("credential payload is not valid utf-8")]
    NotUtf8,

    #[error("credential payload is not a text secret")]
    NotText,
}

/// Decode a credential blob into the text it holds.
///
/// XELOXY writes UTF-8, but the credential manager stores whatever bytes it
/// is given. A credential that was added by hand with `cmdkey` arrives as a
/// UTF-16LE string, so every ASCII character is followed by a NUL byte.
/// Reading that as UTF-8 succeeds and produces a value with NUL bytes in it,
/// and the operating system refuses to put such a value in a child process's
/// environment. The wide form is decoded here instead, so the secret stays
/// usable.
#[cfg(any(windows, test))]
fn decode_blob(bytes: &[u8]) -> Result<String, VaultError> {
    if !bytes.contains(&0) {
        return String::from_utf8(bytes.to_vec()).map_err(|_| VaultError::NotUtf8);
    }
    decode_utf16le_ascii(bytes).ok_or(VaultError::NotText)
}

/// Decode a UTF-16LE blob whose characters are all ASCII.
///
/// The shape is checked strictly: an even number of bytes, a NUL after every
/// character, and no character outside printable ASCII. A blob that does not
/// match is left alone rather than guessed at.
#[cfg(any(windows, test))]
fn decode_utf16le_ascii(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut value = String::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let low = bytes[index];
        let high = bytes[index + 1];
        if high != 0 {
            return None;
        }
        if !matches!(low, 0x09 | 0x0a | 0x0d | 0x20..=0x7e) {
            return None;
        }
        value.push(low as char);
        index += 2;
    }
    Some(value)
}

/// A secret read back from the vault.
///
/// The inner value is deliberately *not* `Debug`-printed: `Debug` is
/// implemented manually so that a stray `{:?}` in a log statement cannot leak
/// the secret.
pub struct Secret {
    name: String,
    value: String,
}

impl Secret {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    /// The credential name (never secret).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Borrow the secret value.
    pub fn expose(&self) -> &str {
        &self.value
    }

    /// Consume the secret and take ownership of the value.
    ///
    /// The value is moved out with `mem::take` so the `Drop` scrub does not
    /// wipe the string the caller asked for.
    pub fn into_value(mut self) -> String {
        std::mem::take(&mut self.value)
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secret")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .finish()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // Best-effort scrub of the heap copy. Not a guarantee (the allocator may
        // have copied it), but it removes the obvious long-lived copy.
        unsafe {
            let bytes = self.value.as_bytes_mut();
            for byte in bytes.iter_mut() {
                std::ptr::write_volatile(byte, 0);
            }
        }
    }
}

/// Metadata describing a stored credential.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialInfo {
    pub name: String,
    pub target: String,
    pub kind: CredentialKind,
    pub updated: chrono::DateTime<chrono::Utc>,
}

/// What a credential is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialKind {
    /// A provider API key (NVIDIA, OpenAI, Anthropic, ...).
    ProviderApiKey,
    /// An OAuth access/refresh token pair for a connector.
    OAuthToken,
    /// The HTTP Basic password for the local OpenCode server.
    ServerPassword,
    /// Anything else the user stored by hand.
    Generic,
}

impl CredentialKind {
    /// Stable identifier used in the API and the audit log.
    pub fn as_str(&self) -> &'static str {
        match self {
            CredentialKind::ProviderApiKey => "provider_api_key",
            CredentialKind::OAuthToken => "oauth_token",
            CredentialKind::ServerPassword => "server_password",
            CredentialKind::Generic => "generic",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "provider_api_key" => CredentialKind::ProviderApiKey,
            "oauth_token" => CredentialKind::OAuthToken,
            "server_password" => CredentialKind::ServerPassword,
            _ => CredentialKind::Generic,
        }
    }

    /// Parse a credential kind from its stable identifier.
    pub fn parse(value: &str) -> Self {
        Self::from_str(value)
    }
}

// ---------------------------------------------------------------------------
// Win32 Credential Manager FFI
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod ffi {
    use super::*;
    use std::ffi::c_void;

    pub const CRED_TYPE_GENERIC: u32 = 1;
    pub const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
    pub const CREDENTIAL_TYPE: u32 = 1; // CRED_TYPE_GENERIC

    #[repr(C)]
    pub struct Credential {
        pub flags: u32,
        pub type_: u32,
        pub target_name: *mut u16,
        pub comment: *mut u16,
        pub last_written: i64,
        pub credential_blob_size: u32,
        pub credential_blob: *mut u8,
        pub persist: u32,
        pub attribute_count: u32,
        pub attributes: *mut c_void,
        pub target_alias: *mut u16,
        pub user_name: *mut u16,
    }

    impl Default for Credential {
        fn default() -> Self {
            Self {
                flags: 0,
                type_: CREDENTIAL_TYPE,
                target_name: ptr::null_mut(),
                comment: ptr::null_mut(),
                last_written: 0,
                credential_blob_size: 0,
                credential_blob: ptr::null_mut(),
                persist: CRED_PERSIST_LOCAL_MACHINE,
                attribute_count: 0,
                attributes: ptr::null_mut(),
                target_alias: ptr::null_mut(),
                user_name: ptr::null_mut(),
            }
        }
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
        pub fn CredReadW(
            target: *const u16,
            type_: u32,
            flags: u32,
            credential: *mut *mut Credential,
        ) -> i32;
        pub fn CredDeleteW(target: *const u16, type_: u32, flags: u32) -> i32;
        pub fn CredFree(buffer: *mut c_void);
    }

    /// Convert a Rust string into a NUL-terminated UTF-16 buffer.
    pub fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Read a NUL-terminated UTF-16 buffer back into a Rust string.
    #[allow(dead_code)]
    pub fn from_wide(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    /// Last error text for a Win32 call.
    pub fn last_error() -> String {
        let code = std::io::Error::last_os_error();
        format!("{code}")
    }
}

/// The OS-native credential vault.
///
/// The vault is a handle onto a shared inner state, so every copy of it
/// points at the same prefix, the same index and the same list of stored
/// names. That is what lets a test vault remove its credentials when the
/// last copy of it goes away.
#[derive(Debug, Clone)]
pub struct CredentialVault {
    inner: std::sync::Arc<VaultInner>,
}

/// The state every copy of a vault shares.
#[derive(Debug)]
struct VaultInner {
    /// Prefix applied to every target name so XELOXY entries are grouped and
    /// easy to identify (and revoke) in the Windows credential manager UI.
    prefix: String,
    /// Where the name-only index is written.
    ///
    /// The index holds credential *names*, never secrets, but it is still
    /// part of the profile, so it follows the profile root rather than
    /// landing in a fixed location on the system drive.
    #[cfg(windows)]
    index_dir: Option<std::path::PathBuf>,
    /// The names this vault has stored.
    ///
    /// The Windows credential manager cannot be enumerated without another
    /// Win32 call, so the vault keeps its own list of the names it wrote.
    /// A test vault uses that list to remove what it created.
    #[cfg(windows)]
    stored: std::sync::Mutex<Vec<String>>,
    /// Whether every credential this vault stored is removed when the last
    /// copy of the vault is dropped.
    ///
    /// Only a test vault sets this. A production vault keeps its
    /// credentials, because the person who connected a provider expects the
    /// key to still be there next time.
    #[cfg(windows)]
    cleanup_on_drop: bool,
}

impl Default for CredentialVault {
    fn default() -> Self {
        Self::new()
    }
}

impl CredentialVault {
    /// Create a vault that stores entries under `XELOXY/<name>`.
    ///
    /// The name index is written to the profile root, so it lands beside
    /// the rest of the profile rather than on the system drive.
    pub fn new() -> Self {
        Self::with_prefix_and_index_dir("XELOXY/", xeloxy_core::default_profile_root())
    }

    /// Create a vault with a custom target prefix.
    pub fn with_prefix(prefix: impl Into<String>) -> Self {
        Self::with_prefix_and_index_dir(prefix, xeloxy_core::default_profile_root())
    }

    /// Create a vault whose name index lives in the given directory.
    ///
    /// The secrets themselves always live in the Windows credential
    /// manager. Only the list of names is written here.
    pub fn with_index_dir(dir: impl Into<std::path::PathBuf>) -> Self {
        Self::with_prefix_and_index_dir("XELOXY/", dir)
    }

    /// Create a vault with a custom target prefix whose name index lives
    /// in the given directory.
    ///
    /// Tests use this so that neither the credential names nor the index
    /// file ever touch the real profile.
    pub fn with_prefix_and_index_dir(
        prefix: impl Into<String>,
        dir: impl Into<std::path::PathBuf>,
    ) -> Self {
        // The index directory only exists on Windows, where the vault is.
        #[cfg(not(windows))]
        let _ = dir;
        Self {
            inner: std::sync::Arc::new(VaultInner {
                prefix: prefix.into(),
                #[cfg(windows)]
                index_dir: Some(dir.into()),
                #[cfg(windows)]
                stored: std::sync::Mutex::new(Vec::new()),
                #[cfg(windows)]
                cleanup_on_drop: false,
            }),
        }
    }

    /// Create a vault that removes every credential it stored when the last
    /// copy of it is dropped.
    ///
    /// The Windows credential manager is one machine-global store, so a
    /// test that writes to it has to clean up after itself. This vault
    /// does that on its own, which means the cleanup happens when the test
    /// finishes rather than when the test remembers to call something.
    #[cfg(feature = "test-support")]
    pub(crate) fn with_cleanup(
        prefix: impl Into<String>,
        dir: impl Into<std::path::PathBuf>,
    ) -> Self {
        // The index directory only exists on Windows, where the vault is.
        #[cfg(not(windows))]
        let _ = dir;
        Self {
            inner: std::sync::Arc::new(VaultInner {
                prefix: prefix.into(),
                #[cfg(windows)]
                index_dir: Some(dir.into()),
                #[cfg(windows)]
                stored: std::sync::Mutex::new(Vec::new()),
                #[cfg(windows)]
                cleanup_on_drop: true,
            }),
        }
    }

    /// The full credential-manager target for a logical name.
    pub fn target_for(&self, name: &str) -> String {
        format!("{}{}", self.inner.prefix, name)
    }

    /// Store (or replace) a secret.
    pub fn store(
        &self,
        name: &str,
        value: &str,
        kind: CredentialKind,
    ) -> Result<CredentialInfo, VaultError> {
        #[cfg(not(windows))]
        {
            let _ = (name, value, kind);
            Err(VaultError::UnsupportedPlatform)
        }

        #[cfg(windows)]
        {
            let target = self.target_for(name);
            let mut target_w = ffi::wide(&target);
            let mut user_w = ffi::wide("xeloxy");
            let mut blob = value.as_bytes().to_vec();

            let credential = ffi::Credential {
                target_name: target_w.as_mut_ptr(),
                user_name: user_w.as_mut_ptr(),
                credential_blob: blob.as_mut_ptr(),
                credential_blob_size: blob.len() as u32,
                persist: ffi::CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };

            let ok = unsafe { ffi::CredWriteW(&credential, 0) };
            if ok == 0 {
                return Err(VaultError::Api(ffi::last_error()));
            }

            /* The name is remembered so a test vault can remove what it
             * wrote, and so the name-only index mirrors the vault. */
            self.inner.remember_stored(name);
            self.remember_name(name);

            Ok(CredentialInfo {
                name: name.to_string(),
                target,
                kind,
                updated: chrono::Utc::now(),
            })
        }
    }

    /// Read a secret back.
    pub fn load(&self, name: &str) -> Result<Secret, VaultError> {
        #[cfg(not(windows))]
        {
            let _ = name;
            Err(VaultError::UnsupportedPlatform)
        }

        #[cfg(windows)]
        {
            use std::ffi::c_void;

            let target = self.target_for(name);
            let target_w = ffi::wide(&target);
            let mut out: *mut ffi::Credential = ptr::null_mut();

            let ok =
                unsafe { ffi::CredReadW(target_w.as_ptr(), ffi::CRED_TYPE_GENERIC, 0, &mut out) };
            if ok == 0 {
                return Err(VaultError::NotFound {
                    name: name.to_string(),
                });
            }

            let credential = unsafe { &*out };
            let slice = unsafe {
                std::slice::from_raw_parts(
                    credential.credential_blob,
                    credential.credential_blob_size as usize,
                )
            };
            /* The blob is freed before the value is handed back, and also
             * before an error is returned, so the secret does not stay in the
             * process memory longer than it has to. */
            let value = match decode_blob(slice) {
                Ok(value) => value,
                Err(err) => {
                    unsafe { ffi::CredFree(out as *mut c_void) };
                    return Err(err);
                }
            };

            unsafe { ffi::CredFree(out as *mut c_void) };

            Ok(Secret::new(name, value))
        }
    }

    /// Delete a secret. Returns `true` when something was removed.
    pub fn delete(&self, name: &str) -> Result<bool, VaultError> {
        #[cfg(not(windows))]
        {
            let _ = name;
            Err(VaultError::UnsupportedPlatform)
        }

        #[cfg(windows)]
        {
            let target = self.target_for(name);
            let target_w = ffi::wide(&target);
            let ok = unsafe { ffi::CredDeleteW(target_w.as_ptr(), ffi::CRED_TYPE_GENERIC, 0) };
            if ok == 0 {
                return Ok(false);
            }
            self.inner.forget_stored(name);
            self.forget_name(name);
            Ok(true)
        }
    }

    /// Whether a secret exists (without reading it).
    pub fn contains(&self, name: &str) -> bool {
        self.load(name).is_ok()
    }

    /// List the logical names of every XELOXY credential in the vault.
    ///
    /// Only names are returned — never values.
    pub fn list(&self) -> Vec<String> {
        #[cfg(not(windows))]
        {
            Vec::new()
        }

        #[cfg(windows)]
        {
            // Enumerating the vault requires CredEnumerateW, which is not
            // exposed here. Instead we track the names XELOXY knows about in a
            // side index file that contains *names only*.
            self.index_names()
        }
    }

    /// Read the name-only index that mirrors the vault contents.
    #[cfg(windows)]
    fn index_names(&self) -> Vec<String> {
        let Some(path) = self.index_path() else {
            return Vec::new();
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Path of the name-only index file.
    #[cfg(windows)]
    fn index_path(&self) -> Option<std::path::PathBuf> {
        match &self.inner.index_dir {
            Some(dir) => Some(dir.join("vault-index.txt")),
            None => dirs::data_dir().map(|dir| dir.join("xeloxy").join("vault-index.txt")),
        }
    }

    /// Record a credential *name* in the name-only index.
    pub fn remember_name(&self, name: &str) {
        #[cfg(windows)]
        {
            let Some(path) = self.index_path() else {
                return;
            };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut names = self.index_names();
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
                names.sort();
            }
            let joined = names.join("\n");
            let _ = std::fs::write(path, joined);
        }
        #[cfg(not(windows))]
        {
            let _ = name;
        }
    }

    /// Forget a credential name in the index.
    pub fn forget_name(&self, name: &str) {
        #[cfg(windows)]
        {
            let Some(path) = self.index_path() else {
                return;
            };
            let mut names = self.index_names();
            names.retain(|n| n != name);
            let _ = std::fs::write(path, names.join("\n"));
        }
        #[cfg(not(windows))]
        {
            let _ = name;
        }
    }
}

#[cfg(windows)]
impl VaultInner {
    /// Record a name this vault has written.
    fn remember_stored(&self, name: &str) {
        let Ok(mut stored) = self.stored.lock() else {
            return;
        };
        if !stored.iter().any(|n| n == name) {
            stored.push(name.to_string());
        }
    }

    /// Forget a name this vault no longer holds.
    fn forget_stored(&self, name: &str) {
        let Ok(mut stored) = self.stored.lock() else {
            return;
        };
        stored.retain(|n| n != name);
    }

    /// The names this vault has written.
    fn stored_names(&self) -> Vec<String> {
        self.stored
            .lock()
            .map(|stored| stored.clone())
            .unwrap_or_default()
    }
}

impl Drop for VaultInner {
    fn drop(&mut self) {
        /* A test vault removes what it wrote, so the machine-wide
         * credential store does not fill up with test entries. */
        #[cfg(windows)]
        if self.cleanup_on_drop {
            for name in self.stored_names() {
                let target = format!("{}{}", self.prefix, name);
                let target_w = ffi::wide(&target);
                unsafe { ffi::CredDeleteW(target_w.as_ptr(), ffi::CRED_TYPE_GENERIC, 0) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault that is isolated from the real profile and from the real
    /// credential namespace.
    ///
    /// Every run gets its own random target prefix and its own temporary
    /// index directory, so a test can never write into the user's profile
    /// index and two test binaries can never collide on a credential name.
    /// The guard removes every credential it created when it is dropped.
    struct IsolatedVault {
        vault: CredentialVault,
        dir: tempfile::TempDir,
        stored: std::cell::RefCell<Vec<String>>,
    }

    impl IsolatedVault {
        fn new(tag: &str) -> Self {
            let prefix = format!("XELOXY-TEST-{tag}-{}/", uuid::Uuid::new_v4().simple());
            let dir = tempfile::tempdir().expect("a temporary index directory");
            let vault = CredentialVault::with_prefix_and_index_dir(&prefix, dir.path());
            Self {
                vault,
                dir,
                stored: std::cell::RefCell::new(Vec::new()),
            }
        }

        /// Store a secret and remember it so the guard can clean it up.
        #[cfg(windows)]
        fn store(&self, name: &str, value: &str, kind: CredentialKind) -> CredentialInfo {
            let info = self
                .vault
                .store(name, value, kind)
                .expect("store should succeed on windows");
            self.stored.borrow_mut().push(name.to_string());
            info
        }
    }

    impl Drop for IsolatedVault {
        fn drop(&mut self) {
            // Best effort: remove every credential this run created. The
            // temporary index directory is removed by `TempDir` itself.
            let mut names = self.stored.borrow_mut().clone();
            names.extend(self.vault.list());
            names.sort();
            names.dedup();
            for name in names {
                let _ = self.vault.delete(&name);
            }
        }
    }

    #[test]
    fn secret_debug_never_leaks_the_value() {
        let secret = Secret::new("nvidia", "nvapi-super-secret-value");
        let rendered = format!("{secret:?}");
        assert!(!rendered.contains("super-secret"));
        assert!(rendered.contains("redacted"));
    }

    #[test]
    fn a_utf8_blob_is_read_as_it_is() {
        let value = decode_blob(b"nvapi-plain-value").expect("utf-8 should decode");
        assert_eq!(value, "nvapi-plain-value");
    }

    #[test]
    fn a_utf16le_blob_is_read_as_the_text_it_holds() {
        // The shape `cmdkey` writes: every ASCII character followed by a NUL.
        let wide: Vec<u8> = "nvapi-wide-value"
            .chars()
            .flat_map(|character| [character as u8, 0])
            .collect();
        let value = decode_blob(&wide).expect("utf-16le should decode");
        assert_eq!(value, "nvapi-wide-value");
        assert!(!value.contains('\0'));
    }

    #[test]
    fn a_blob_that_is_neither_text_form_is_refused() {
        let err = decode_blob(&[0x00, 0x01, 0x02, 0x00]).unwrap_err();
        assert!(matches!(err, VaultError::NotText));
    }

    #[test]
    fn an_odd_length_wide_blob_is_refused() {
        let err = decode_blob(&[0x41, 0x00, 0x42]).unwrap_err();
        assert!(matches!(err, VaultError::NotText));
    }

    #[test]
    fn target_names_are_namespaced() {
        let isolated = IsolatedVault::new("target");
        let target = isolated.vault.target_for("nvidia");
        assert!(
            target.ends_with("/nvidia"),
            "the name must be namespaced: {target}"
        );
        assert!(
            target.starts_with("XELOXY-TEST-target-"),
            "the prefix must be applied: {target}"
        );

        let custom = CredentialVault::with_prefix_and_index_dir("Other/", isolated.dir.path());
        assert_eq!(custom.target_for("x"), "Other/x");
    }

    #[cfg(windows)]
    #[test]
    fn store_load_delete_round_trip() {
        // The credential manager is machine-global, so this test is
        // serialized against every other vault-touching test.
        let _guard = crate::test_support::vault_guard();
        let isolated = IsolatedVault::new("roundtrip");
        let vault = &isolated.vault;
        let name = format!("test-{}", uuid::Uuid::new_v4());
        let value = format!("value-{}", uuid::Uuid::new_v4());

        let info = isolated.store(&name, &value, CredentialKind::ProviderApiKey);
        assert_eq!(info.kind, CredentialKind::ProviderApiKey);

        let loaded = vault.load(&name).expect("load should succeed");
        assert_eq!(loaded.expose(), value);

        assert!(
            vault
                .delete(&name)
                .unwrap_or_else(|e| panic!("delete failed: {e}")),
            "the credential must be removable"
        );
        assert!(vault.load(&name).is_err());
    }

    /// A secret can be read more than once.
    ///
    /// The blob the credential manager hands over is freed before the value
    /// is returned, and the stored credential has to survive that.
    #[cfg(windows)]
    #[test]
    fn a_secret_can_be_read_more_than_once() {
        let _guard = crate::test_support::vault_guard();
        let isolated = IsolatedVault::new("reread");
        let vault = &isolated.vault;
        let name = format!("test-{}", uuid::Uuid::new_v4());
        let value = format!("value-{}", uuid::Uuid::new_v4());

        isolated.store(&name, &value, CredentialKind::ProviderApiKey);
        for _ in 0..3 {
            let loaded = vault.load(&name).expect("load should succeed");
            assert_eq!(loaded.expose(), value);
        }
    }

    #[cfg(windows)]
    #[test]
    fn missing_credential_reports_not_found() {
        let isolated = IsolatedVault::new("missing");
        let err = isolated.vault.load("definitely-not-here").unwrap_err();
        assert!(matches!(err, VaultError::NotFound { .. }));
    }

    #[cfg(windows)]
    #[test]
    fn the_name_index_stays_in_the_given_directory() {
        let isolated = IsolatedVault::new("index");
        isolated.vault.remember_name("provider/example");
        let index = isolated.dir.path().join("vault-index.txt");
        assert!(index.exists(), "the index must live in the given directory");
        let text = std::fs::read_to_string(&index).expect("index");
        assert_eq!(text.lines().collect::<Vec<_>>(), vec!["provider/example"]);
    }
}

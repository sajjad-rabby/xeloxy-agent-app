# Final consolidated report

This is the closure report for the XELOXY 0.1.0 release, the private source
upload, the removal of the old install and the new professional Windows setup.
It states what was actually done and what remains open.

## 1. Existing release closure

| | |
| --- | --- |
| Branch | `wip/phase0-2026-11-07` |
| Final commit | `42d4c83061eebf2d6ca5da4f41db445b627b27a1` |
| Release folder | `E:\XELOXY-Rust\release\0.1.0` |
| Engine | OpenCode V2 2.0.26, Windows x64 |

The final gates passed: fmt clean, clippy clean with `-D warnings`, 1123 tests
passing with none failing and two ignored, a clean release build, `cargo audit`
with no vulnerability and eight accepted warnings, the bill of materials
checked against the lock file, the staged secret scan clean, the screen crawler
at 20 screens with nothing wrong, the visual comparison at 8 screens with no
difference, and all four release checksums verified.

Two defects were found and fixed during closure. The supervisor watch loop
could start a new engine after the app had stopped the old one, leaving an
orphaned child with provider keys in its environment. A fresh profile could
start locked because the local password lives in a machine-wide vault entry.
Both have regression tests. A new dependency advisory in `cookie` 0.18.2 was
closed by moving to 0.18.3.

The four required reports were written: `FINAL_INSTALLER_TEST_REPORT.md`,
`FINAL_RELEASE_REPORT.md`, `BUILD_STATUS.md` and `LICENSE_NOTE.md`.
`RELEASE_STATUS.md` was brought up to date. The audit register holds 68
findings, none blocked.

## 2. GitHub

| | |
| --- | --- |
| Account | `sajjad-rabby` |
| Repository | `xeloxy-agent-app` |
| URL | https://github.com/sajjad-rabby/xeloxy-agent-app |
| Visibility | Private, verified through the API |
| Branch pushed | `wip/phase0-2026-11-07` |
| Remote head | `42d4c83061eebf2d6ca5da4f41db445b627b27a1`, matching local |

The token was supplied at `D:\Xeloxy\private`, inspected by name and metadata
only, and used through standard input and a short-lived helper. It was never
printed, placed in a URL, a command-line argument, git config, a commit or a
document. Git Credential Manager stored it in the Windows credential store.
The token was checked against the tracked files after the push and was not
found. The four directive files remain untracked and were not pushed. The
history review found only shapeless test fixtures and redaction patterns.

## 3. Existing installation removal

The production install at `E:\XELOXY-Rust\app` was uninstalled through its own
uninstaller. All program files were removed. No application or engine process
remains. The profile at `E:\XELOXY-Rust\profile` was preserved with 22 files.

A complete backup was written to
`E:\XELOXY-Rust\backups\profile-20261124-015754` with a SHA-256 manifest. All
22 original files were verified against the backup. The staging test install
was also removed, along with its registry entry and shortcuts. The machine is
clean for a manual install. The six real credential entries, including the
rotated NVIDIA key, were left untouched. The test password was removed.

## 4. New installer

| | |
| --- | --- |
| Framework | NSIS 3.13 with Modern UI 2, verified against the official SHA-256 |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.0-x64.exe` |
| Size | 95,207,247 bytes |
| SHA-256 | `47369edfd39bd9bd91f016e9757604c954ef5941e65ff6470b0e2f99dd619c05` |
| Identity | XELOXY 0.1.0, Symcora, `com.xeloxy.desktop` |

The wizard has a welcome page, an informational notice, component selection,
a program folder page, a separate user data folder page, real extraction
progress and a completion page that can launch the app. NSIS owns the wizard,
the shortcuts, the Installed Apps entry and the uninstaller. The tested Rust
installer CLI owns the file work, the manifest, the engine deployment and the
profile pointer. The install is per user and needs no administrator rights.

The payload is the four verified release files, including OpenCode V2 2.0.26.
The build checks every hash before packing. WebView2 is detected and reported;
it is not downloaded. No unrelated tool is installed. No service, task or
startup entry is created.

Gumroad is the storefront and delivery channel. The setup is a complete
installer, not a bootstrapper. The wizard has no licence key prompt, by owner
approval, because Gumroad already delivers only to purchasers. A separate
`gumroad-check` helper verifies keys through the official API with
`increment_uses_count=false`, refuses refunded, disputed and inactive
subscriptions, reads the key from standard input and has five passing tests.
It is a developer tool, not part of the customer setup.

## 5. Test evidence

The setup was tested in `E:\XELOXY-Rust\installer-staging` with a temporary
profile. Fresh install, payload integrity, program folder, user data pointer,
Start Menu shortcut, Installed Apps entry, first launch, unlocked fresh
profile, engine readiness at version 2.0.26, a real chat answer through the
Rig engine in 449 ms, clean shutdown with no orphaned engine, upgrade with a
marker file preserved, uninstall with no program files or registry entry left,
uninstaller self-removal and profile preservation all passed.

Not tested: WebView2 missing, dependency download failure, offline install,
Desktop shortcut, paths with spaces, another drive, a non-administrator
account, a clean Windows machine, forced upgrade failure and rollback, and a
live Gumroad purchase. These are recorded as NOT TESTED, not as passed.

## 6. Remaining blockers

- **Unsigned installer.** No publicly trusted certificate was available. The
  only free warning-free route is the Microsoft Store, which does not fit
  Gumroad delivery. SignPath Foundation is free but needs a public repository
  and an OSI-approved licence. Self-signed does not help. Windows SmartScreen
  will warn on a first download, and no reputation is claimed.
- **Avatar portrait rights.** Commercial redistribution rights are
  unverified. The portrait and renderer are unchanged and must not ship
  publicly until the rights are confirmed.
- **User-dependent tests.** A live Gumroad purchase, a clean Windows machine,
  WebView2 missing, camera and microphone hardware, Arc A380, Slack live
  authentication and a Kiri container test need the person or other hardware.
- **User decisions.** Background reminder service and startup entry, and the
  historical NVIDIA fixture in git history still need explicit approval.
  C: cleanup was approved and executed on 2026-11-24. The temporary harnesses
  and the dev fallback profile were removed, the OpenWork sidecar and all six
  real credentials were left alone, and the production profile and its backup
  were verified intact. The before and after counts are in
  `docs/C_CLEANUP.md`.

The product is not declared commercially ready while the signing certificate
and the avatar rights remain unresolved. The engineering work is complete and
the machine is ready for the manual install and live test.

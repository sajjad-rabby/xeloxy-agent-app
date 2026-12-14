# Installer dependency manifest

This lists what the customer setup carries, what it checks for and what it
never installs. It is the dependency and payload manifest for the installer.
`0.1.0` is the published release; `0.1.1` has been built and verified
locally but has not been signed or published. The `0.1.1` hashes are in
`E:\XELOXY-Rust\release\0.1.1\checksums.txt`, and the setup's own hash is in
`E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe.sha256`.

## Bundled in the shipped 0.1.0 setup

The shipped `0.1.0` setup carried four payload files:

| File | Role |
| --- | --- |
| `xeloxy.exe` | XELOXY control plane and UI server |
| `xeloxy-desktop.exe` | Native desktop shell (WebView2 window) |
| `xeloxy-installer.exe` | NSIS customer setup |
| `engine/opencode2.exe` | The OpenCode V2 engine sidecar |

The engine is the Windows x64 build of OpenCode V2 2.0.26 from
`@opencode/cli-windows-x64@2.0.26`. No OpenCode V1 build and no sidecar from
another application is shipped.

The hashes below are the last shipped release, `0.1.0`, recorded in
`checksums.txt`; they are not `0.1.1` hashes.

| File | Size | SHA-256 |
| --- | ---: | --- |
| `xeloxy.exe` | 27,346,944 | `b829d4fffb8f624f893fd513da45a5353c8e85dbadba8ba560d9cca705595d61` |
| `xeloxy-desktop.exe` | 34,070,528 | `626351f915733def7a15f79d2c4bb834adcab05432a20ba781c62d4eb3f7aa2e` |
| `xeloxy-installer.exe` | 1,150,464 | `70d2980d28b77c4a6dadcddf25388c3e450fcb37b921fdaaa220bae42d8cbe4b` |
| `engine/opencode2.exe` | 212,567,080 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |

## The 0.1.1 payload

The `0.1.1` release and installer scripts define a larger payload, and that
payload has now been built and verified:

| Item | Role and required location |
| --- | --- |
| `xeloxy.exe` | XELOXY control plane and UI server; installed beside the desktop shell |
| `xeloxy-desktop.exe` | Native desktop shell (WebView2 window) |
| `xeloxy-installer.exe` | Installer helper run by the NSIS setup |
| `xeloxy-computer.exe` | Native Windows computer helper; installed beside the application executables |
| `engine/opencode2.exe` | The pinned OpenCode V2 engine sidecar |
| `plugins/xeloxy-computer/` | The OpenCode computer plugin, copied recursively with its root `index.ts`, `package.json` and `src/` sources |

`packaging/windows/build-release.ps1` builds the helper with the other release
programs, copies the plugin directory into `plugins/xeloxy-computer/`, and
writes hashes for the staged files. The Rust installer requires the four
XELOXY executables and the plugin directory; it installs the engine when the
payload contains it. The production adapter looks for
`xeloxy-computer.exe` beside the application executable, while
`engine_config` searches for the plugin beside the program and then through
bounded development-tree ancestor paths.

The release was built and verified:

- `packaging/windows/build-release.ps1` staged
  `E:\XELOXY-Rust\release\0.1.1\` with all 14 payload files and recorded
  each one's hash in `checksums.txt`.
- `packaging/windows/verify-release-layout.ps1` confirmed that the helper
  sits where `default_helper_path()` looks for it and that the plugin sits
  where `engine_config` names it, and the pinned OpenCode engine loaded that
  exact plugin folder in an isolated profile.
- `installer/nsis/build.ps1` checked every payload file against
  `checksums.txt` before packing, and produced
  `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe`
  (96,961,519 bytes, SHA-256
  `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4`).
- `packaging/windows/verify-installer.ps1` passed 27 checks in an isolated
  staging folder: fresh install, payload and hash checks, the Apps &
  Features entry, the Start Menu group, an upgrade that kept the profile,
  and an uninstall that removed the program files, the plugin folder, the
  registry entry and the Start Menu group while preserving the profile.

The setup has not been signed or published. The published `0.1.0` artifacts
are unchanged.

## Checked on the machine

The Rust installer reports these during its nine stages. It does not install
them.

| Dependency | What happens |
| --- | --- |
| WebView2 runtime | Detected through the Edge Update registration. If present and compatible, the install continues. |
| Node.js | Reported if found. It is not required for the shipped engine. |
| Git | Reported if found. It is not required for the shipped engine. |
| Python and uv | Reported if found. Nothing is installed. |
| Kiri | Reported if present. It is optional and the endpoint is probed. |
| Provider credentials | No provider is written by the installer. Providers are connected in the app. |

## WebView2 when it is missing

The current setup detects WebView2 and reports it. It does not download the
Evergreen Bootstrapper. That path is recorded as not implemented rather than
claimed as working. A customer machine without WebView2 is therefore a known
limitation of this release, not a tested success.

## Never installed automatically

Ollama, Python, Git, Docker, Kiri, REA, unrelated desktop applications, background services,
scheduled tasks and startup entries are all left alone. The setup does not
switch engines or install a different provider.

## Source of the payload

The `0.1.0` payload came from `E:\XELOXY-Rust\release\0.1.0`, the release
folder whose hashes are recorded in `checksums.txt` and `RELEASE.md`. The
source state for the `0.1.0` application binaries is recorded in
`docs/BUILD_STATUS.md`.

The `0.1.1` payload contract in the working tree
(`E:\Xeloxy Agent APP`, branch `wip/phase0-2026-11-07`) would be staged by
`packaging/windows/build-release.ps1` and packed by `installer/nsis/build.ps1`.
The engine remains a verified third-party binary (OpenCode V2 2.0.26, Windows
x64) and is not built from this repository. Its `0.1.1` checksums are not
recorded here because the release build has not happened.

## Integrity

The setup verifies the payload before packing. The Rust installer verifies the
files again when it reads the payload, and refuses a package whose engine is
not an OpenCode V2 build. The installed manifest records the files and their
hashes. The source-tree `0.1.1` scripts extend the staged checksum list to
the helper and every plugin file, but that path has not been exercised as a
release build.

The customer setup is published with a separate
`XELOXY-Setup-0.1.0-x64.exe.sha256` sidecar. Its SHA-256 is
`1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722`.
The setup itself is not code signed; see
`docs/WINDOWS_CODE_SIGNING_OPTIONS.md`.

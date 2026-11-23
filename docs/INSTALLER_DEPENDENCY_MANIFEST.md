# Installer dependency manifest

This lists what the customer setup carries, what it checks for and what it
never installs. It is the inventory for the 0.1.0 release.

## Bundled in the setup

| File | Size | SHA-256 |
| --- | --- | --- |
| `xeloxy.exe` | 27,147,776 | `d510aff0c6ce372a69049440bf339300ff838cff18389c3f91a219f848219ee1` |
| `xeloxy-desktop.exe` | 33,857,536 | `b11f7c27033bd1dd2390e89cc575c58df4e4549edf0070c35a5cc4c8068d8835` |
| `xeloxy-installer.exe` | 1,149,440 | `92573c2697ef2886fbe5aa09e06a44dabd238d3130518d4a673bbea17f1a0056` |
| `engine/opencode2.exe` | 212,567,080 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |

The build script verifies all four against `checksums.txt` before packing. The
engine is the Windows x64 build of OpenCode V2 2.0.26 from
`@opencode/cli-windows-x64@2.0.26`. No OpenCode V1 build and no sidecar from
another application is shipped.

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

Ollama, Python, Git, Docker, Kiri, REA, OpenWork, background services,
scheduled tasks and startup entries are all left alone. The setup does not
switch engines or install a different provider.

## Source of the payload

The payload comes from `E:\XELOXY-Rust\release\0.1.0`, the published release
folder whose hashes are recorded in `checksums.txt` and `RELEASE.md`. The
source commit for the application binaries is recorded in `BUILD_STATUS.md`.
The engine is a verified third-party binary and is not built from this
repository.

## Integrity

The setup verifies the payload before packing. The Rust installer verifies
the files again when it reads the payload, and refuses a package whose engine
is not an OpenCode V2 build. The installed manifest records the files and
their hashes. The setup itself is not code signed; see
`docs/WINDOWS_CODE_SIGNING_OPTIONS.md`.

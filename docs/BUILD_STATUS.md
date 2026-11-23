# Build status

This is the build record for the current release. It states the environment,
the commands that were run and the results on the final source commit. It
does not carry forward test numbers from an earlier build as evidence for a
newer one.

## Environment

| | |
| --- | --- |
| Source repository | `E:\Xeloxy Agent APP` |
| Branch | `wip/phase0-2026-11-07` |
| Final source commit | `96325ac11f8cb5990e022caaaad4c85fdc44c6f8` |
| Rust toolchain | 1.99.1 |
| `RUSTUP_HOME` | `E:\Rust\rustup` |
| `CARGO_HOME` | `E:\Rust\cargo` |
| MinGW bin directory | `E:\Rust\mingw64\mingw64\bin` |
| Target | Windows x64, release profile |

The Cargo environment is set on every call. The MinGW bin directory is
placed on `PATH` ahead of the Cargo bin directory so the Windows linker is
the one that is used.

## Commands and results on the final commit

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | 1117 passed, 0 failed, 2 ignored |
| `cargo build --release --workspace` | clean |
| `cargo audit` | no vulnerability, eight accepted warnings |
| `python tools/security/make-sbom.py --check` | 900 packages, 34 direct dependencies, files match the lock file |
| `E:\XELOXY-Rust\work\scan-staged-secrets.ps1` | `SECRET_SCAN_CLEAN rules=12` |

The two ignored tests were already ignored before this work. No failing test
was suppressed and no result was invented.

## What changed in the final build

The final commit changed the engine supervisor and the dependency lock file.

The supervisor now refuses to start once it has been stopped. The flag goes
up before the stop takes the lifecycle lock, a start refuses to run once it
is set, and the watch loop gives up instead of waiting out its backoff and
starting a new engine. Two tests cover it.

The lock file moved `cookie` from 0.18.2 to 0.18.3 to close
RUSTSEC-2026-0594. The crate is pulled in by Tauri and Wry. The bill of
materials and both notice files were regenerated from the new lock file and
checked.

## Build outputs

| File | Size | SHA-256 |
| --- | --- | --- |
| `xeloxy.exe` | 27,136,000 | `e7360a9f3f65abac9edc1c325a0d3b4f1e8b402f2a2f12b44678eb0f4e0e9733` |
| `xeloxy-desktop.exe` | 33,857,024 | `e5090efd53896711ea9befed81870577ed1b665caf87ff043fde476293cc6b25` |
| `xeloxy-installer.exe` | 1,149,440 | `92573c2697ef2886fbe5aa09e06a44dabd238d3130518d4a673bbea17f1a0056` |

The engine is not built from this repository. It is the verified Windows x64
build of OpenCode V2 2.0.26, with SHA-256
`e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088`.

The four files were copied into `E:\XELOXY-Rust\release\0.1.0` and their
hashes were recomputed from the copied files. All four matched
`checksums.txt`.

## Earlier builds

The release work was committed in reviewed steps. The earlier commits are
kept in the history and are not rewritten:

| Commit | Subject |
| --- | --- |
| `09273e0` | `fix(release): ship the engine and close the last audit finding` |
| `d3000b6` | `docs(plan): record the release engine and the installer` |
| `b807b4b` | `fix(release): report the shipped engine in the dependency check` |
| `89a74fd` | `docs(plan): record the dependency check fix and the release source` |
| `96325ac` | `fix(release): keep a stopped engine stopped and update the cookie crate` |

The test numbers in the earlier records describe the build at the time. They
are not evidence for the final commit.

## Not built here

- A signed installer. No publicly trusted certificate was available.
- An MSIX package. It needs a signing identity and Store registration.
- A macOS or Linux build. The release is Windows x64 only.

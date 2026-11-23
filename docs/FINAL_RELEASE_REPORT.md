# Final release report

This is the closure record for the XELOXY 0.1.0 release. It states the exact
source, the build evidence, the artifact hashes and the limits that remain.
It does not claim commercial readiness while a release blocker is open.

## The release

| | |
| --- | --- |
| Product | XELOXY |
| Version | 0.1.0 |
| Publisher | Symcora |
| Windows identity | `com.xeloxy.desktop` |
| Repository | `E:\Xeloxy Agent APP` |
| Branch | `wip/phase0-2026-11-07` |
| Source commit | `96325ac11f8cb5990e022caaaad4c85fdc44c6f8` |
| Commit subject | `fix(release): keep a stopped engine stopped and update the cookie crate` |
| Release folder | `E:\XELOXY-Rust\release\0.1.0` |

## Artifacts

| File | Size | SHA-256 |
| --- | --- | --- |
| `xeloxy.exe` | 27,136,000 | `e7360a9f3f65abac9edc1c325a0d3b4f1e8b402f2a2f12b44678eb0f4e0e9733` |
| `xeloxy-desktop.exe` | 33,857,024 | `e5090efd53896711ea9befed81870577ed1b665caf87ff043fde476293cc6b25` |
| `xeloxy-installer.exe` | 1,149,440 | `92573c2697ef2886fbe5aa09e06a44dabd238d3130518d4a673bbea17f1a0056` |
| `engine/opencode2.exe` | 212,567,080 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |

All four hashes were recomputed from the files in the release folder and
matched `checksums.txt`. The engine is the Windows x64 build from
`@opencode/cli-windows-x64@2.0.26`, version 2.0.26. The package tarball had
the shasum `e9c1999cb34ab0b4b863fc6e9a6245706443cb39`.

## Gates on the source commit

| Gate | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | 1117 passed, 0 failed, 2 ignored |
| `cargo build --release --workspace` | clean |
| `cargo audit` | no vulnerability, eight accepted warnings |
| `python tools/security/make-sbom.py --check` | 900 packages, 34 direct dependencies, files match the lock file |
| Staged secret scan | `SECRET_SCAN_CLEAN rules=12` |
| UI smoke test | 44 of 44 |
| Screen crawler | 20 screens, nothing wrong |
| Visual comparison | 8 screens, all within tolerance, no difference |
| Production CDP exposure | port 9222 closed on an ordinary launch |
| Release checksums | all four verified |

The visual comparison used the approved baseline in `docs/visual/v2e-type`.
The baseline was not changed to hide a difference.

## What the gates found and what was done

The final gate found a fault in the engine supervisor. The watch loop
restarts the engine when it dies unexpectedly, waiting out a backoff delay
first. A stop that landed during that delay was undone, leaving a child
process behind with the provider keys in its environment. A stopped
supervisor now stays stopped. Two tests cover it:
`a_stopped_supervisor_does_not_start_again` and
`the_watch_loop_gives_up_after_a_stop`.

A new dependency advisory appeared while the gate was running:
RUSTSEC-2026-0594 in `cookie` 0.18.2, pulled in by Tauri and Wry. The fixed
release 0.18.3 is in the same version range, so the lock file was moved to
it. The bill of materials and both notice files were regenerated and
checked. The eight warnings that were already accepted are unchanged: seven
crates that are no longer maintained and one unsound crate that cannot be
reached past the pinned version of its parent.

## Production verification

The installed program at `E:\XELOXY-Rust\app` was launched with the rotated
NVIDIA key. The engine reached `model_ready` from the installed binary with
version `2.0.26`, all four readiness rungs true, and two providers
connected. A real question was answered through the Rig engine in 619 ms.
An ordinary launch with no development arguments left port 9222 closed. A
close request left no application process and no engine process.

The credential manager entry for the NVIDIA key was compared with the
rotated key file by hash and the two match. The value, the file contents and
the full fingerprint are not recorded here or anywhere in the repository.

## Implemented and tested

- The release carries its own OpenCode V2 engine, and the installer names it
  in the profile configuration.
- The installer is a window with nine reported stages, and it can replace
  itself and uninstall itself.
- The uninstall preserves the profile by default.
- The engine resolver prefers an explicit path over `PATH`.
- A credential written as UTF-16LE by another tool is read correctly.
- A stopped supervisor stays stopped.
- The production install answers real questions with the rotated key and
  opens no debug port.

## Not tested

- A clean Windows machine with no WebView2 runtime.
- A dependency download failure or an offline install.
- A Gumroad license key. This release has no license step.
- An installation path with spaces or on another drive.
- A genuinely non-administrator account.
- The camera and microphone against real hardware.
- Arc A380 hardware validation.

## Blocked or awaiting the person

- The installer is unsigned. No publicly trusted certificate was available.
- The avatar portrait redistribution rights are unresolved.
- A live Kiri container test, Slack live authentication, and the background
  reminder service and startup entry each need the person.
- The historical NVIDIA-shaped fixture removal is an irreversible history
  change and needs the person's decision.
- C: cleanup needs the person's explicit approval.

## Accepted limitations

- The OpenCode engine path can hit the free usage limit of OpenCode Zen,
  which answers 502 with `AI.Error.QuotaExceeded`. The Rig path uses the
  provider key directly and is not affected.
- The local API has no authentication. It listens on loopback, checks the
  host and origin exactly, and sits behind the profile lock. The reasoning
  is in `docs/FINAL_SECURITY_AUDIT.md`.
- The two engine paths do not share the same tool set. The approval gate
  sits inside the tool-running path, so the first tool call will ask.

## Gate decision

The engineering gates are green, the release artifacts are verified, and the
installed application is working with the rotated key. The product is not
declared commercially ready while the signing certificate and the avatar
rights remain unresolved.

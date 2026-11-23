# XELOXY release status

This is the release gate record required by V2-F8. It describes the product
as it is, states the signing position honestly, and records what is verified
and what still needs the person. Detailed build history is in
`BUILD_STATUS.md`; the security findings are in `FINAL_SECURITY_AUDIT.md`;
the installed build evidence is in `FINAL_INSTALLER_TEST_REPORT.md` and
`FINAL_RELEASE_REPORT.md`.

## Product

XELOXY is a local-first AI agent desktop application for Windows. It runs a
Rust control plane, a local UI server, and OpenCode V2 or Rig as the answer
engine. Conversations, the board, automations, skills and settings are kept
in the profile on the approved E: drive. Provider keys live in the Windows
credential vault, never in a config file or the browser.

## The release

| | |
| --- | --- |
| Version | 0.1.0 |
| Source commit | `96325ac11f8cb5990e022caaaad4c85fdc44c6f8` |
| Branch | `wip/phase0-2026-11-07` |
| Release folder | `E:\XELOXY-Rust\release\0.1.0` |
| Engine | OpenCode V2 2.0.26, Windows x64 |

## Verified in this release

- The full gate passes on the final source commit: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` with 1117 passing and none failing,
  `cargo build --release --workspace`, `cargo audit` with no vulnerability,
  the UI smoke test at 44 of 44, the crawler at 20 screens, and the visual
  comparison at 8 screens with no difference against the approved baseline.
- The secret scan on every staged diff reports `SECRET_SCAN_CLEAN rules=12`.
- The bill of materials and both notice files match the lock file: 900
  packages and 34 direct dependencies. A new advisory in `cookie` 0.18.2 was
  closed by moving to 0.18.3.
- The security register holds 68 findings: no Critical, 10 High, 19 Medium,
  26 Low and 13 Informational. 51 are fixed and tested, 3 are mitigated with
  evidence, 14 are accepted with the reason written down, and none is
  blocked. The last finding was a supervisor watch loop that could restart
  the engine after the app had stopped it; it is fixed and covered by two
  tests.
- All discovered skills have an explicit disposition in
  `docs/SKILL_MIGRATION_REPORT.md`.
- The installer ran all nine stages, installed the program, preserved the
  profile, upgraded in place, uninstalled cleanly and left the profile
  unchanged. The installed application served the UI, reported
  `model_ready`, and answered a live chat through the real engine.
- The NVIDIA provider key was rotated. The credential manager entry was
  compared with the new key file by hash and the two match. The production
  engine reached `model_ready` with the rotated key and answered a real
  question through the Rig engine in 619 ms. The value is not recorded.
- The production launch exposes no debugging port. An ordinary launch with
  no development arguments left port 9222 closed. A close request left no
  application process and no engine process.
- All four release artifact hashes were recomputed from the files in the
  release folder and matched `checksums.txt`.

## Signing and identity

The installer is **unsigned**. No code-signing certificate was available, so
no publisher signature is claimed and no SmartScreen reputation is claimed.
The executable carries the correct ProductName, publisher (Symcora),
copyright (Sajjad Rabby) and version metadata. Tauri derives FileDescription
from productName, so it reads "XELOXY" rather than the longer "XELOXY
Desktop", which is recorded as a minor deviation. The AppUserModelID is
`com.xeloxy.desktop`.

## Release blockers still open

These need the person and are not resolved by development work:

- The avatar portrait redistribution rights are unverified. The avatar is
  unchanged and must not ship commercially until the rights are confirmed.
- No code-signing certificate is available; the installer ships unsigned.
- The physical webcam and microphone test needs the person present. The
  consent paths and the capture routes are implemented and tested in code.
- Arc A380 hardware validation needs the person present.
- A live Kiri container test needs Kiri running with the person present;
  detection is verified against the running Kiri on this machine.
- Slack live authentication needs the person's credentials.
- A Windows background reminder service and a startup entry each need
  explicit approval before creation.
- The historical NVIDIA-shaped fixture removal is an irreversible git
  history change and needs the person's decision.
- C: cleanup follows a successful E: install and reinstall, which are
  verified; the cleanup itself still needs the person's go-ahead.

## Gate decision

The engineering gates are green, the release artifacts are verified, and the
installed application is working with the rotated key. The product is **not**
declared commercially ready while the avatar rights and the signing
certificate remain unresolved. Those are the two hard blockers; the remaining
items are user-dependent tests and approvals that are tracked on the
Needs-user list.

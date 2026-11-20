# XELOXY release status

This is the release gate record required by V2-F8. It describes the product
as it is, states the signing position honestly, and records what is verified
and what still needs the person. Detailed build history is in
`BUILD_STATUS.md`; the security findings are in `SECURITY_AUDIT.md`; the
installed build evidence is in `INSTALLED_BUILD_EVIDENCE.md`.

## Product

XELOXY is a local-first AI agent desktop application for Windows. It runs a
Rust control plane, a local UI server, and OpenCode V2 or Rig as the answer
engine. Conversations, the board, automations, skills and settings are kept
in the profile on the approved E: drive. Provider keys live in the Windows
credential vault, never in a config file or the browser.

## Verified in this release

- The full gate passes: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo build --release --workspace`, the UI smoke
  test (42 checks), the crawler (21 screens) and the visual comparison
  (8 screens against the approved refined baseline).
- The secret scan on every staged diff reports `SECRET_SCAN_CLEAN rules=12`.
- The backend security audit found no critical or high issue. The one medium
  finding, a missing Origin and Host check, was fixed and verified with a
  live 403 response. Three low findings are documented with justification.
- All 336 discovered OpenWork skills have an explicit disposition in
  `docs/SKILL_MIGRATION_REPORT.md`; 281 were migrated into the personal
  profile with SHA-256 manifests and verified through both engines.
- A CycloneDX SBOM of 907 Rust packages and grouped third-party notices are
  in `docs/sbom.cdx.json` and `docs/THIRD_PARTY_NOTICES.md`.
- The installer ran all nine stages, installed the program to
  `E:\XELOXY-Rust\app`, preserved the profile, uninstalled cleanly and
  reinstalled. The installed application served the UI, reported
  `model_ready`, and answered a live chat through the real engine.
- The production launch exposes no debugging port. The process tree shows
  `xeloxy-desktop.exe` owning the managed `opencode2.exe` child, with
  WebView2 helpers left visible.

## Signing and identity

The installer is **unsigned**. No code-signing certificate was available, so
no publisher signature is claimed. The executable carries the correct
ProductName, publisher (Symcora), copyright (Sajjad Rabby) and version
metadata; Tauri derives FileDescription from productName, so it reads
"XELOXY" rather than the longer "XELOXY Desktop", which is recorded as a
minor deviation. The AppUserModelID is `com.xeloxy.desktop`.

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
- C: cleanup follows a successful E: install and reinstall, which are now
  verified; the cleanup itself still needs the person's go-ahead.

## Gate decision

The engineering gates are green and the installed application is verified.
The product is **not** declared commercially ready while the avatar rights
and the signing certificate remain unresolved. Those are the two hard
blockers; the remaining items are user-dependent tests and approvals that
are tracked on the Needs-user list.

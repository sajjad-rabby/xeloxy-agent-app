# XELOXY release status

This is the release gate record for XELOXY 0.1.0. It states what was
verified, the accepted unsigned-distribution position, the disclosed asset
question, and the tests that remain dependent on a person or other hardware.

> The branch named below is the branch the release was built on. It was
> consolidated into `main` on 2026-12-14; the record keeps the branch as it
> was, because the record says what was built and where it was built from.

## Product

XELOXY is a local-first AI agent desktop application for Windows. It runs a
Rust control plane, a local UI server, and OpenCode V2 or Rig as the answer
engine. Conversations, the board, automations, skills and settings are kept in
the profile on the approved E: drive. Provider keys live in the Windows
credential vault, never in a config file or the browser.

## The release

| | |
| --- | --- |
| Version | 0.1.0 |
| Commit at release build | `5e09539bffac4aeb3653e29799047833e713e94a` |
| Branch | `wip/phase0-2026-11-07` |
| Application release folder | `E:\XELOXY-Rust\release\0.1.0` |
| Customer setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.0-x64.exe` |
| Setup SHA-256 | `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722` |
| Engine | OpenCode V2 2.0.26, Windows x64 |
| Publisher | Symcora |
| Windows identity | `com.xeloxy.desktop` |
| Distribution | Gumroad product `58qyfyoDxE0RXPGeQQoGaA==` |
| Landing page | `https://nerdalpha.gumroad.com/l/xeloxy-agent-app` |
| Publication status | Published as XELOXY at $0 |

The release binaries include reviewed working-tree changes that are not yet
committed. No automatic commit or push was made.

## Verified in this release

- The full source gate passes: formatting is clean, Clippy is clean with
  `-D warnings`, the workspace suite reports 1,126 passed, 0 failed and 2
  ignored, the release build is clean, the local audit reports zero
  vulnerabilities, the SBOM and notices match the lock file (900 packages and
  34 direct dependencies), and the secret scan reports
  `SECRET_SCAN_CLEAN rules=12`.
- Workspace registration, stable ID, canonical path, persistence, rail and
  file-tree access, UI rename/remove, session binding/history, and absence of
  uncaught JavaScript exceptions passed 18 of 18 checks in the installed
  desktop application.
- The workspace migration backs up the closed `tasks.redb` before changing
  it. The temporary reproduction created
  `E:\XELOXY-Rust\profile-migration-repro\config\backups\tasks-1795520300622.redb`
  with SHA-256
  `aa29f1a577362dc64f46cc7db07b8ffd30ee2a68570e59e3198f10b51f0bd09a`,
  then set `workspaces_migrated=true`. The temporary reproduction profile and
  its logs were removed after the hash evidence was recorded.
- An ordinary migration-reproduction launch left port 9222 closed and logged no
  `os error 33`, panic or failed shutdown.
- The final NSIS setup installed successfully into a fresh isolated folder.
  All four deployed payload hashes matched `checksums.txt`; the profile
  pointer, `XELOXY / 0.1.0 / Symcora` registry identity and Start Menu shortcut
  were present.
- The installed application restored two provider credentials and reached
  `model_ready` with the bundled OpenCode 2.0.26 engine.
- A real installed-WebView chat returned `SMOKE OK` in 922 ms through the
  NVIDIA-backed Rig engine. The API and the closed `tasks.redb` both showed
  two persisted messages with one assistant reply.
- A normal window close stopped the desktop application and its OpenCode
  sidecar, closed the CDP port, and left no shutdown error in the logs.
- The Gumroad setup and all three XELOXY executables were checked and are
  `NotSigned`. The bundled OpenCode engine retains its upstream Anomaly
  Innovations Authenticode signature.
- The four application hashes and the customer setup hash were recomputed from
  the files on disk. The setup sidecar names the exact final setup hash.
- Gumroad product `58qyfyoDxE0RXPGeQQoGaA==` is published as XELOXY at $0.
  The live landing page shows the two customer files as EXE and SHA256, the
  unsigned-installer warning wording and the avatar-rights disclosure. No
  licence-key prompt is visible.
- The setup and sidecar were downloaded again from Gumroad's signed seller
  URLs. The remote setup was 95,241,129 bytes with SHA-256
  `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722`;
  the 93-byte remote sidecar contained the exact expected hash and filename.
- The final isolated test installation was uninstalled successfully. Its
  HKCU uninstall entry and Start Menu shortcuts are gone, and the disposable
  QA profiles, logs, staging copies and scratch downloads were removed. The
  QA-only local-password credential was removed after no real profile
  referenced it; provider and MCP credentials were preserved.

An earlier installed chat attempt through OpenCode automatic routing hit a
Gemini free-tier quota error and persisted no assistant reply. It is recorded
as a failed attempt, not as passing evidence. The passing chat used the
explicit Rig route with `nvidia-nim/nemotron-3.5-lightning`.

## Signing and identity

The installer is **unsigned**. This is the accepted distribution state for
this Gumroad release, not a code-signing claim and not a release blocker.
Windows may show **Unknown publisher** because the file has no Authenticode
publisher signature, and it may separately show **Windows protected your PC**
or SmartScreen because the downloaded file has no trusted signature or
established Windows reputation. The customer notice and release notes explain
both warnings and direct the customer to verify the SHA-256 before choosing
**More info → Run anyway**. No SmartScreen reputation is claimed.

The executable carries the correct ProductName, publisher (Symcora), copyright
(Sajjad Rabby) and version metadata. The AppUserModelID is
`com.xeloxy.desktop`.

## Avatar-rights disclosure

The original portrait remains unchanged and is included in the release. Its
redistribution rights are not verified or cleared by the software licence,
the dependency licences, the SBOM or the third-party notices. The Gumroad
release notes disclose this and make no clearance claim. A written statement
from the rights holder remains outstanding.

## User-dependent or not exercised

- A live customer purchase and download through Gumroad.
- A clean Windows machine with no WebView2 runtime.
- Physical webcam and microphone hardware.
- Arc A380 hardware validation.
- A live Kiri container test.
- Live Slack authentication.
- A Windows background reminder service and a startup entry; each needs
  explicit approval before creation.
- Removal of the historical NVIDIA-shaped fixture; that is an irreversible Git
  history change and needs the person's decision.

## Gate decision

The engineering gates are green, the final customer setup is verified, the
installed application is working, the Gumroad publication and its two files
were read back and independently downloaded, and the unsigned-warning and
avatar-rights disclosures are accurate. XELOXY 0.1.0 is published for Gumroad
distribution on that basis. The release does not claim a public signature,
SmartScreen reputation, cleared portrait rights, or completion of the
user-dependent checks listed above.

## 0.1.1 built and verified locally

The workspace package version is `0.1.1` (`Cargo.toml`, `[workspace.package]`),
on branch `wip/phase0-2026-11-07`. The `0.1.1` release has been built and
verified locally. It has **not** been shipped, signed or published, and the
published `0.1.0` artifacts are unchanged.

### 0.1.1 artifacts

| Artifact | Path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe` | 96,977,630 bytes | `708b19f9c6a264d71f1e188917b4b662cea39dfd9c47c11a4953f2c4e2a8d49e` |
| Sidecar | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe.sha256` | 93 bytes | — |
| Release folder | `E:\XELOXY-Rust\release\0.1.1\` | 14 files | `checksums.txt` records each one |

The release folder holds `xeloxy.exe`, `xeloxy-desktop.exe`,
`xeloxy-installer.exe`, `xeloxy-computer.exe`, the pinned engine at
`engine/opencode2.exe`, the OpenCode computer plugin at
`plugins/xeloxy-computer/`, `checksums.txt` and `RELEASE.md`.

The published `0.1.0` setup is untouched: `XELOXY-Setup-0.1.0-x64.exe` is
still 95,241,129 bytes with SHA-256
`1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722`.

### 0.1.1 release checks that ran

- `packaging/windows/build-release.ps1` staged the release folder and
  recorded the checksums.
- `packaging/windows/verify-release-layout.ps1` confirmed both runtime
  lookups: the helper sits beside the executable as
  `default_helper_path()` resolves it, and the plugin sits at
  `plugins/xeloxy-computer` with `index.ts` as its root entry. The pinned
  OpenCode engine 2.0.26 loaded that exact folder in an isolated profile,
  and the engine's own log recorded the load.
- `installer/nsis/build.ps1` verified all 14 payload files against
  `checksums.txt` and built the setup with NSIS 3.13.
- `packaging/windows/verify-installer.ps1` ran 27 checks in an isolated
  staging folder: fresh install, payload and hash checks, the Apps &
  Features entry, the Start Menu group, an upgrade that kept the profile,
  and an uninstall that removed the program files, the plugin folder, the
  registry entry and the Start Menu group while preserving the profile.
  All 27 passed.

The live profile was not used as a test target, and XELOXY was not installed
on this machine before the check.

The work that is implemented and unit-tested in the working tree and prepared
for `0.1.1`:

- Native helper (`crates/xeloxy-computer/`): newline-delimited JSON over
  stdin/stdout, typed commands, one retained source PNG per observation,
  exact-pixel rectangular zoom crop (`CropRect::MIN_EDGE = 8`, checked-add
  containment), stable window identity (`HWND + PID + process start time`),
  one helper process per native lease reaped only after stdin EOF and a
  confirmed child exit.
- Broker (`crates/xeloxy-ui/src/computer_broker.rs`): grants, leases, focus,
  observations, generations, receipts, handoff and cleanup state; bounded image
  store (8 MiB per image, 64 MiB total) with `ImageSnapshot` metadata on
  receipts and fenced `claim_image`; FIFO observation eviction, orphan image
  cleanup, re-checked claim ownership; `AdapterCleanupResult` with
  `terminated` and `cleanup_confirmed` (a lease is released only when both are
  true); `AdapterError` with `actions_replayed` and `AdapterRecovery`
  (`Clean` / `NativeSession(id)` / `Unknown`).
- Production NDJSON adapter (`crates/xeloxy-ui/src/computer_ndjson_adapter.rs`):
  bounded request (1 MiB) and response (16 MiB) lines, 8 MiB decoded PNG,
  request-id-correlated responses across worker threads, full `ComputerAdapter`
  trait mapping, batch `input` dispatch, discovery via a transient helper's
  `apps` command with reap, and `shutdown_all()`.
- Authenticated bridge (`crates/xeloxy-ui/src/computer_bridge.rs`): fresh
  per-launch bearer token, constant-time SHA-256 comparison returning `401`
  before any broker state is touched, strict operation envelopes, bounded
  `parentID` ancestry verification (`MAX_ANCESTRY_DEPTH = 4`) against the
  persisted engine-session binding, one lease per conversation, `POST
  /v1/computer/calls` authenticated by the bearer token with the Host loopback
  check still applying.
- OpenCode V2 plugin (`plugins/xeloxy-computer/`): seven tools
  (`computer_discover`, `computer_open`, `computer_observe`, `computer_act`,
  `computer_zoom`, `computer_status`, `computer_close`), strict argument
  validation, trusted scope forwarded as a hint only, bearer values passed
  solely through `EngineConfig.runtime_env` and redacted from plugin output.
- OpenCode plugin registration (`crates/xeloxy-ui/src/engine_config.rs`):
  the sidecar configuration receives one absolute, forward-slash plugin
  directory under the `plugin` key. The engine loads a root `index.ts`,
  `index.js` or `server.js` entry, ignores the package `exports` field and
  handles encoded spaces and non-ASCII path characters. The plugin module is
  imported eagerly; its lazy `setup()` is the functional load observation when
  a session is created. `GET /api/plugin` does not list local file plugins and
  is not a load check.
- Engine-session binding (`crates/xeloxy-ui/src/chat.rs`,
  `crates/xeloxy-tasks/src/store.rs`): one engine session per conversation per
  engine, binding a second session replaces the first reverse binding, the
  first-turn binding is persisted before prompt dispatch, and child sessions
  inherit conversation authority through the verified ancestry.
- Dependency inventory: the current `Cargo.lock` resolves 902 registry
  packages and 37 direct crates. `docs/THIRD_PARTY_NOTICES.md` was refreshed
  from that graph, and the root notice now includes the direct `image`,
  `object` and `iced-x86` entries. This is source-tree inventory, not a
  release SBOM or a release-gate result.

The 717 focused working-tree checks recorded in `docs/BUILD_STATUS.md` passed.
They cover the native helper, broker, bridge, NDJSON adapter, engine-session
binding, plugin, desktop IPC commands, frontend computer controls, the
disassembler, the queue and subagent slices. They do not replace the full
workspace gate.

The desktop IPC commands (`crates/xeloxy-desktop/src/computer.rs`) and the
frontend computer controls (`crates/xeloxy-ui/src/assets/modules/computer.js`)
are implemented. The six Tauri commands are restricted to the `main` webview,
answer in typed DTOs, and never carry a native identity or a credential; the
four-button cluster stays hidden in a plain browser tab. A live desktop check
against a real native helper has not run yet.

What the `0.1.1` gate still has to do: exercise the native helper and the
authenticated bridge on a live Windows desktop with a real window under
control, and run the application from an installed layout. The payload was
built and verified and the plugin load was proved against the pinned engine,
but the takeover controls themselves have not been driven against a running
Windows application.

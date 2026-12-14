# Build status

This is the build record for the XELOXY 0.1.0 release. It states the exact
source state, commands and results for the artifacts that were published. It
does not carry test counts from an older build forward as evidence for a newer
one.

> The branch named below is the branch the release was built on. It was
> consolidated into `main` on 2026-12-14; the record keeps the branch as it
> was, because the record says what was built and where it was built from.

## Environment

| | |
| --- | --- |
| Source repository | `E:\Xeloxy Agent APP` |
| Branch | `wip/phase0-2026-11-07` |
| Commit at release build | `5e09539bffac4aeb3653e29799047833e713e94a` |
| Release source diff SHA-256 | `0b58711d5777f4c12650692de1660b578c65e8747430bb8206a8ddc829631a41` |
| Rust toolchain | 1.99.1 |
| `RUSTUP_HOME` | `E:\Rust\rustup` |
| `CARGO_HOME` | `E:\Rust\cargo` |
| MinGW bin directory | `E:\Rust\mingw64\mingw64\bin` |
| Target | Windows x64, release profile |

The release binaries include the reviewed, uncommitted workspace-lifecycle and
migration-backup changes present in the working tree. The diff digest above
covers the five changed Rust source and test files; the full working-tree diff
also contains regenerated third-party notices and the SBOM. No commit or push
was made for this release.

## Commands and results

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | 1,126 passed, 0 failed, 2 ignored |
| `cargo build --release --workspace` | clean |
| `cargo audit` | zero vulnerabilities; eight accepted warnings |
| `python tools/security/make-sbom.py --check` | 900 packages, 34 direct dependencies; files match the lock file |
| Secret scan over the staged release changes | `SECRET_SCAN_CLEAN rules=12` |

The two ignored tests were already ignored before this work. No failing test
was suppressed and no result was invented.

## Application release outputs

| File | Size | SHA-256 |
| --- | ---: | --- |
| `xeloxy.exe` | 27,346,944 | `b829d4fffb8f624f893fd513da45a5353c8e85dbadba8ba560d9cca705595d61` |
| `xeloxy-desktop.exe` | 34,070,528 | `626351f915733def7a15f79d2c4bb834adcab05432a20ba781c62d4eb3f7aa2e` |
| `xeloxy-installer.exe` | 1,150,464 | `70d2980d28b77c4a6dadcddf25388c3e450fcb37b921fdaaa220bae42d8cbe4b` |
| `engine/opencode2.exe` | 212,567,080 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |

The engine is the verified Windows x64 build of OpenCode V2 2.0.26. The four
files are in `E:\XELOXY-Rust\release\0.1.0`, and their hashes match
`checksums.txt`.

## Customer setup

The customer-facing artifact is the NSIS 3.13 setup:

| File | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.0-x64.exe` | 95,241,129 | `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722` |
| `XELOXY-Setup-0.1.0-x64.exe.sha256` | 93 | checksum sidecar for the setup |

The build verifies the four application payload hashes against
`checksums.txt` before packing. The final setup was installed silently into a
fresh isolated directory. All four installed payload hashes, the profile
pointer, the `XELOXY / 0.1.0 / Symcora` registry identity and the Start Menu
shortcut were verified.

The setup and all three XELOXY executables are `NotSigned`. The bundled
OpenCode engine retains its upstream Anomaly Innovations Authenticode
signature. The setup notice explains both **Unknown publisher** and
SmartScreen without claiming either that the setup is signed or that it has
SmartScreen reputation.

The setup and sidecar were published together as one release and were
downloaded again afterwards; the published setup matched the local size and
SHA-256 exactly, and the published 93-byte sidecar contained the exact
expected hash and setup filename.

## Release changes

The final release work implemented the authoritative workspace lifecycle:

- `/api/settings/workspaces` is authoritative; `/api/workspaces` remains a
  compatibility delegate.
- Workspace registration, rename, removal, stable UUIDs and canonical paths
  persist across restart.
- The frontend uses the named workspace endpoint and updates the rail and file
  tree after lifecycle changes.
- `tasks.redb` is backed up while closed before the one-time workspace
  migration can change it.
- Windows sharing-violation regressions are covered by new lifecycle and
  migration-backup tests.

## 0.1.1

The workspace package version is `0.1.1` (`Cargo.toml`, `[workspace.package]`).
The `0.1.1` release build has happened, and both of the repository's release
gates passed against it — see the evidence at the end of this section. The
setup is not code signed.

0.1.1 adds the local computer-takeover and crew foundation:

- Native helper (`crates/xeloxy-computer/`): typed command deserialization,
  canonical rectangular zoom (`Command::Zoom { source_frame_id, rect }`),
  `CropRect::MIN_EDGE = 8` with checked-add containment, exact-pixel cropping
  in `crop.rs`, one retained source PNG per observation that zoom crops without
  re-capturing or consuming, one helper process per native lease reaped only
  after stdin EOF and a confirmed child exit.
- Broker (`crates/xeloxy-ui/src/computer_broker.rs`): grants, leases, focus,
  observations, generations, receipts, handoff and cleanup state; bounded image
  store (8 MiB per image, 64 MiB total) keyed by broker-generated `ImageId`;
  receipts carry `ImageSnapshot` metadata only and bytes are claimed through
  fenced `claim_image`; true FIFO observation eviction, orphan image cleanup,
  re-checked claim ownership; `AdapterCleanupResult` with `terminated` and
  `cleanup_confirmed`, a lease released only when both are true;
  `AdapterError` with `actions_replayed` and `AdapterRecovery`
  (`Clean` / `NativeSession(id)` / `Unknown`).
- Production NDJSON adapter (`crates/xeloxy-ui/src/computer_ndjson_adapter.rs`):
  bounded request (1 MiB) and response (16 MiB) lines, 8 MiB decoded PNG, responses
  correlated by request id across worker threads, full `ComputerAdapter` trait
  mapping, batch `input` dispatch, discovery via a transient helper's `apps`
  command with reap, and `shutdown_all()`.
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
- Desktop IPC commands (`crates/xeloxy-desktop/src/computer.rs`): six Tauri
  commands (`computer_snapshot`, `computer_crew`, `computer_takeover`,
  `computer_continue`, `computer_stop`, `computer_end_turn`) restricted to the
  webview labelled `main`. The conversation is the only thing the interface
  names; the engine session, the lease and the native identity are resolved on
  the desktop side. The answers are typed DTOs (`available`, `code`,
  `message`) and never carry a native session id, a bearer token, a provider
  key or a raw adapter error. A conversation with no engine session answers
  `not_available`, and the stop answer keeps `cleanup_confirmed` and
  `cleanup_pending` apart.
- Frontend computer controls
  (`crates/xeloxy-ui/src/assets/modules/computer.js`, with the cluster in
  `crates/xeloxy-ui/src/assets/modules/components/composer.js`): one quiet
  rail above the composer with four real buttons (`Take over`, `Give back`,
  `End agent turn`, `End computer session`). The cluster stays hidden and
  silent in a plain browser tab, where there is no desktop shell to ask.
- Dependency inventory: the current `Cargo.lock` resolves 902 registry
  packages and 37 direct crates. `docs/THIRD_PARTY_NOTICES.md` was refreshed
  from that graph, and the root notice now includes the direct `image`,
  `object` and `iced-x86` entries. This is source-tree inventory, not a
  release SBOM or a release-gate result.

The full source gate, run on a clean build with no cached artifacts and
`RUSTFLAGS="-D warnings"`, passed with the pinned toolchain:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` | 1,347 passed, 0 failed, 2 ignored, across 53 test binaries |

Focused working-tree verification passed:

| Command | Result |
| --- | --- |
| `cargo test -p xeloxy-computer` | 45 passed, 0 failed |
| `cargo test -p xeloxy-tasks` | 85 passed, 0 failed |
| `cargo test -p xeloxy-disasm` | 9 passed, 0 failed |
| `cargo test -p xeloxy-installer` | 54 passed, 0 failed |
| `cargo test -p xeloxy-desktop` | 21 passed, 0 failed |
| `cargo test -p xeloxy-ui --lib` | 337 passed, 0 failed |
| `cargo test -p xeloxy-engine` | 69 passed, 0 failed |
| `cargo test -p xeloxy-ui --test computer_broker --test computer_bridge --test computer_shutdown --test engine_session_binding --test disassembler --test followups --test subagent_routes` | 57 passed, 0 failed |
| `cargo test -p xeloxy-ui computer_ndjson_adapter` | 12 passed, 0 failed |
| `node --test test/plugin.test.ts` in `plugins/xeloxy-computer` | 9 passed, 0 failed |
| `node --test tools/ui-smoke/*.test.mjs` | 31 passed, 0 failed |

These 717 focused checks are not the full workspace gate.

Desktop IPC commands (`crates/xeloxy-desktop/src/computer.rs`) and the
frontend computer controls (`crates/xeloxy-ui/src/assets/modules/computer.js`)
are implemented. The six Tauri commands are restricted to the `main` webview,
answer in typed DTOs, and never carry a native identity or a credential; the
four-button cluster stays hidden in a plain browser tab. A live desktop check
against a real native helper has not run yet.

The `0.1.1` release has been built and verified locally:

| Artifact | Path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe` | 96,977,630 bytes | `708b19f9c6a264d71f1e188917b4b662cea39dfd9c47c11a4953f2c4e2a8d49e` |
| Sidecar | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe.sha256` | 93 bytes | — |
| Release folder | `E:\XELOXY-Rust\release\0.1.1\` | 16 files (14 payload files plus `checksums.txt` and `RELEASE.md`) | `checksums.txt` records each payload file |

`packaging/windows/verify-release-layout.ps1` proved both runtime lookups
against the pinned OpenCode engine, and `packaging/windows/verify-installer.ps1`
passed 27 install, upgrade and uninstall checks in an isolated staging
folder. The setup has not been signed, shipped or published, and the
published `0.1.0` artifacts are unchanged.

The setup was rebuilt on 2026-11-27, after the interface fix that made the
account menu's **Settings** entry and the workspace row's **New session**
entry open their screens. Both had awaited a save and changed the view
without drawing it, so the click did nothing until something else redrew the
page. The earlier `0.1.1` setup carried that defect and was withdrawn; the
hash above is the rebuilt one.

## Not built here

- A signed installer. A publicly trusted certificate was not available, and
  signing is not a release blocker for this GitHub Releases distribution.
- An MSIX package or Microsoft Store release.
- A macOS or Linux build. The release is Windows x64 only.

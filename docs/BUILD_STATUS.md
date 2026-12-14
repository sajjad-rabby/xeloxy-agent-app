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
| `python tools/security/make-sbom.py --check` | 902 packages, 37 direct dependencies; files match the lock file |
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
| `cargo test --workspace --no-fail-fast` | 1,350 passed, 0 failed, 2 ignored, across 53 test binaries |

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
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe` | 96,961,519 bytes | `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4` |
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

## 0.1.2-beta.1 — superseded

The workspace package version is `0.1.2-beta.1` (`Cargo.toml`,
`[workspace.package]`), and the desktop and plugin manifests carry the same
version. This is a **beta**: it is published so that people can test it, and
`0.1.1` stays the stable release on the releases page.

### Source state

| | |
| --- | --- |
| Source repository | `E:\Xeloxy Agent APP` |
| Branch | `main` |
| Commit at release build | `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b` |
| Tag `v0.1.2-beta.1` points at | `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b` |
| Rust toolchain | 1.100.1 (`rust-toolchain.toml`), MSVC host pinned by `tools/ci/install-toolchain.ps1` |
| `RUSTUP_HOME` | `E:\Rust\rustup` |
| `CARGO_HOME` | `E:\Rust\cargo` |
| Target | Windows x64, release profile |

The tag sits directly on the build commit. The commits after the tag changed
shipped runtime code — the engine lookup, in the 0.1.2-beta.2 release — and
the packaging. The binary does **not** correspond to the tagged source — see
[The staging defect](#the-staging-defect) below.

The release was built from the commit that repaired the repository's
credential gate. The repair changed no shipped runtime code, and that was
proved rather than assumed: the fourteen payload files were rebuilt from the
tagged commit and every one of them is **byte-identical** to the build staged
before the tag.

> **This was later found to be false, and the record above is corrected
> below.** The "byte-identical" result was an artifact of a packaging defect,
> not evidence that the repair changed no runtime code. See
> [The staging defect](#the-staging-defect) below.

### The staging defect

The release staging script read `<repository>\target\release`, while the
build it ran wrote to `CARGO_TARGET_DIR`. On this build machine those were
two different folders, so the script copied the **0.1.1** programs into the
0.1.2-beta.1 release and recorded their checksums as if they were the
beta's own.

The evidence, read back from the published release folder and compared with
both target folders:

| Program | 0.1.1 release | 0.1.2-beta.1 release | What cargo had built |
| --- | --- | --- | --- |
| `xeloxy.exe` | `C9ECDEC4F87C…` | `C9ECDEC4F87C…` | `FD1DD3BDAEB0…` |
| `xeloxy-desktop.exe` | `5D851C4D0798…` | `5D851C4D0798…` | `87E6F01D81A8…` |
| `xeloxy-installer.exe` | `8D76A88D3184…` | `8D76A88D3184…` | `35A5F7E00670…` |
| `xeloxy-computer.exe` | `9BCAF41B793D…` | `9BCAF41B793D…` | `7E36F77DEDC4…` |

So the published beta.1 setup carried the 0.1.1 programs. The
"byte-identical" rebuild result was true and meaningless: both stagings read
the same stale folder. The source was correct — the tagged commit passed CI,
and every change listed under "What changed in 0.1.2-beta.1" was in it — but
none of it was in the setup that was published.

The defect is fixed in the 0.1.2-beta.2 release:

- `packaging/windows/cargo-target.ps1` resolves one target directory, from
  `CARGO_TARGET_DIR` when it is set and `<repository>/target` otherwise.
- `packaging/windows/build-release.ps1` passes that directory to cargo with
  `--target-dir` and reads the programs back from the same place.
- The staging refuses a program that does not carry the version it claims,
  and records the commit and the state of the tracked files in the release
  evidence.
- `packaging/windows/test-cargo-target.ps1` proves all of that, and CI runs
  it.

The 0.1.1 release is unaffected: its programs are the 0.1.1 build, and the
0.1.1 release folder holds exactly those files.

### Commands and results

The full source gate, run on a clean build with no cached artifacts and
`RUSTFLAGS="-D warnings"`, passed with the pinned toolchain:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` | 1,345 passed, 0 failed, 2 ignored, across 53 test binaries |
| `node --test tools/ui-smoke/*.test.mjs` | 39 passed, 0 failed |
| `node --test test/plugin.test.ts` in `plugins/xeloxy-computer` | 9 passed, 0 failed |
| `python tools/security/make-sbom.py --check` | 902 packages, 37 direct dependencies; files match the lock file |
| `tools/security/scan-staged-secrets.ps1` over the whole tree | 594 tracked files read, 0 findings |
| `tools/security/test-scan-staged-secrets.ps1` | 19 of 19 checks passed |

The two ignored tests were already ignored before this work. No failing test
was suppressed and no result was invented.

### Continuous integration

The tagged commit was verified by the repository's own CI before the tag was
cut.

| | |
| --- | --- |
| Workflow run | 13 (`49305243254`) |
| Commit | `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b` |
| Branch | `main` |
| Result | `success` |
| Run URL | `https://github.com/sajjad-rabby/xeloxy-agent-app/actions/runs/49305243254` |

All three jobs passed: `fmt, clippy and test`, `interface unit tests` and
`computer plugin`. The Rust job additionally ran **Check the secret scanner
still works** and **Scan the tree for credentials**; both succeeded. That run
was the first to include them, and the credential scan is now part of every
build.

### Release outputs

| Artifact | Path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.1-x64.exe` | 96,978,112 bytes | `21d9333e6b3869cd0d8d6d165869580afe900884c315e173a5ccc9c9c92d35cd` |
| Sidecar | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.1-x64.exe.sha256` | 100 bytes | — |
| Release folder | `E:\XELOXY-Rust\release\0.1.2-beta.1\` | 16 files (14 payload files plus `checksums.txt` and `RELEASE.md`) | `checksums.txt` records each payload file |

The bundled engine is the pinned OpenCode V2 2.0.26 build,
`e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088`, byte for
byte the one 0.1.0 and 0.1.1 shipped.

### Release checks that ran

- `packaging/windows/build-release.ps1` staged the release folder and recorded
  the checksums of all fourteen payload files.
- The payload was compared against the build staged before the tag: all
  fourteen files identical.
- `packaging/windows/verify-release-layout.ps1` passed: the native helper was
  found beside the program, the plugin resolved at
  `plugins/xeloxy-computer` with `index.ts` as its root entry, the shipped
  engine imported the release plugin, the shipped program named the release
  plugin, and the engine the program started saw it.
- `packaging/windows/verify-installer.ps1` passed **27 checks, 0 failed**: a
  fresh install, an upgrade over the same folder, and an uninstall. The
  install carried all five program files and the plugin with their exact
  recorded SHA-256 values, the profile pointer named the isolated profile, the
  Start Menu group existed, the upgrade kept the profile, and the uninstall
  removed the program files, the registry entry and the Start Menu group while
  preserving the profile.
- The setup's SHA-256 was recomputed from the file on disk and matches its
  sidecar.

### Published release

| | |
| --- | --- |
| Release id | 481758099 |
| Tag | `v0.1.2-beta.1` → `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b` |
| Draft | false |
| Prerelease | true |
| Published | 2026-12-14 14:17:25 UTC |
| Release page | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.2-beta.1` |

The release was published and then checked from outside the account, with no
credential of any kind:

- The unauthenticated release page returned HTTP 200 and carried the setup's
  name and its SHA-256.
- Both assets were downloaded without signing in. The downloaded setup is
  96,978,112 bytes and hashes to
  `21d9333e6b3869cd0d8d6d165869580afe900884c315e173a5ccc9c9c92d35cd` — the
  recorded value, and byte for byte the file the installer suite had
  exercised.
- The tag was read back from the repository and points at the build commit.

The release is marked as a prerelease, so `0.1.1` remains the release the
releases page offers as **Latest**.

### What changed in 0.1.2-beta.1

- The workspace, desktop and plugin versions were bumped to `0.1.2-beta.1`,
  and the packaging, installer, verification and checksum scripts now accept
  a pre-release version instead of only `1.2.3`.
- The comparative and reverse-engineering research kept in the repository was
  removed, and the documents that described it were rewritten to describe
  XELOXY's own contract without referring to another product. The desktop
  takeover contract is now recorded in `docs/DESKTOP_TAKEOVER.md`.
- The migration importer supports eight platforms: OpenCode, Claude Code,
  OpenClaw, Cursor, Windsurf, Cline, Dot and Laya. The YAML config reader,
  which only the removed research sources reached, was removed; the
  JSON-with-comments reader that the remaining OpenCode source needs was moved
  into its own module.
- The repository's credential gate was repaired. It had been testing whether a
  file existed by asking `git cat-file` for it and looking at the *output*;
  that command prints nothing, so every file was skipped and the gate passed
  on anything. The existence check now uses the exit code, the gate takes a
  `-Repository` parameter, a self-test plants one credential of each family in
  a throwaway repository and proves the gate still refuses them, and CI runs
  both the self-test and a whole-tree scan.

### Not exercised in release QA

A clean Windows machine without WebView2, physical webcam and microphone
hardware, a live desktop check against a real native helper, Arc A380
hardware, Kiri and live Slack authentication were not exercised. They are
recorded as not tested rather than passed.

The setup is **not code signed**. The release states that disclosure plainly
and claims no public signature, SmartScreen reputation, cleared portrait
rights or Microsoft Store distribution.

## 0.1.2-beta.2

The workspace package version is `0.1.2-beta.2` (`Cargo.toml`,
`[workspace.package]`), and the desktop and plugin manifests carry the same
version. This is a **beta**: it is published so that people can test it, and
`0.1.1` stays the stable release on the releases page.

### Source state

| | |
| --- | --- |
| Source repository | `E:\Xeloxy Agent APP` |
| Branch | `main` |
| Commit at release build | `6773bbdfbb0ac30748b356b739735d11c7751949` |
| Tag `v0.1.2-beta.2` points at | `6773bbdfbb0ac30748b356b739735d11c7751949` |
| Tracked files at build | clean |
| Cargo target directory | `C:\Users\Sajjad\AppData\Local\Temp\opencode\xeloxy_ci_target8` |
| Rust toolchain | 1.100.1 (`rust-toolchain.toml`), MSVC host pinned by `tools/ci/install-toolchain.ps1` |
| `RUSTUP_HOME` | `E:\Rust\rustup` |
| `CARGO_HOME` | `E:\Rust\cargo` |
| Target | Windows x64, release profile |

The tag sits directly on the build commit. Every commit after the tag changes
only files that are **not part of the shipped payload**: this repository's
README and documents, the repository's own gates, and a `#[cfg(test)]` doc
comment in `crates/xeloxy-connectors/src/lib.rs`.

The release proves what it can prove, and claims nothing beyond it:

- The build and the copy resolved the **same** target directory, and the
  release evidence records that directory.
- Every one of the four application programs was checked to carry the string
  `0.1.2-beta.2`. A program from another build cannot pass that check.
- Each staged file was compared with the built file by SHA-256 and was
  byte-for-byte identical.

The MSVC toolchain is **not bit-reproducible**, so "byte-identical to a
rebuild of the tag" is not a claim that can be made here, and is not made.
Two clean builds of the tagged commit, into two separate target directories,
produced four programs that differ from each other in all four cases. The
differences are build metadata only: the PE `TimeDateStamp` and three linker
copies of it in `.rdata`, plus the 16-byte CodeView debug GUID - 24 bytes in
each of the two large programs. The `.text` section, which holds the compiled
code, was byte-for-byte identical in every comparison, as were `.data`,
`.pdata`, `.reloc` and `.rsrc`.

The shipped programs are the build of the tagged source. They are not a
byte-for-byte rebuild of it, and this record does not say that they are.

#### The reproducibility evidence

Two clean builds of the tagged commit, each into its own target directory,
produced these four programs. Every one of them differs from the other:

| Program | Size | Build A | Build B |
| --- | ---: | --- | --- |
| `xeloxy.exe` | 30,270,464 bytes | `F2DE57C6FB66B0AD16D2382984B0E377287800B27FD69BD5496943E2F6EC3026` | `7F57B738230069B5BDFFB3CC1AF5A6A5C084B84BC721A0D17672DD5A3DF729DD` |
| `xeloxy-desktop.exe` | 37,309,440 bytes | `4350091F03644CCA54B55B326E55253C9C35CD2C9E7AB3BBDC76471A9A4B5272` | `7DF2FE77B140A53A359404A1F9EAA89B86D1484EE4591B19C818C970C5C4E28D` |
| `xeloxy-installer.exe` | 1,174,016 bytes | `796360115509CE901E81C26CB1A8ECBAF1CF14FB72A47597955678B8081F0D18` | `6CC9791E3A5B2076435F9D0A46402769ADA178A9733F253C50C58F63C9AB5579` |
| `xeloxy-computer.exe` | 1,054,720 bytes | `E2E15E1B48409A8D6376E12EFEA851456D894848B89582F2ABBB564C372B36DA` | `8EA24FD3BA7221D365B6C1132C0936CD956B778C3F32AF571DFB1EB672215C8B` |

So the toolchain is not bit-reproducible, and a rebuild cannot be
byte-compared with the shipped file.

Comparing the staged program with a rebuild of the same source narrows the
difference down to what it actually is. In `xeloxy.exe`, 24 bytes of
30,270,464 differ; in `xeloxy-desktop.exe`, 24 bytes of 37,309,440 differ. In
both, the `.text` section, which holds the compiled code, is byte-for-byte
identical, and so are `.data`, `.pdata`, `.reloc` and `.rsrc`. The differing
bytes are:

| What | Detail |
| --- | --- |
| PE `TimeDateStamp` | `0x6B20029C` in the staged `xeloxy.exe`, `0x6B20171B` in the rebuild |
| Linker metadata | the same timestamp copied into three 28-byte-stride records in `.rdata` |
| CodeView debug GUID | `00000072-00F2-0008-9EBF724F7EC2EFF2` in the staged program, `000000DE-009F-001C-A1A8BCCE4A01436C` in the rebuild |

None of the differing bytes is code. What differs is the build stamp the
linker writes into every program it links.

### Commands and results

The full source gate, run on the pinned toolchain with
`RUSTFLAGS="-D warnings"`, passed:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` | 1,351 passed, 0 failed, 2 ignored, across 53 test binaries |
| `node --test tools/ui-smoke/*.test.mjs` | 39 passed, 0 failed |
| `node --test test/plugin.test.ts` in `plugins/xeloxy-computer` | 9 passed, 0 failed |
| `python tools/security/make-sbom.py --check` | 902 packages, 37 direct dependencies; files match the lock file |
| `tools/security/scan-staged-secrets.ps1` over the whole tree | 596 tracked files read, 0 findings |
| `tools/security/test-scan-staged-secrets.ps1` | 19 of 19 checks passed |
| `packaging/windows/test-cargo-target.ps1` | 13 of 13 checks passed |

The two ignored tests were already ignored before this work. No failing test
was suppressed and no result was invented.

### Continuous integration

The tagged commit was verified by the repository's own CI before the tag was
cut.

| | |
| --- | --- |
| Workflow run | 16 (`49323386881`) |
| Commit | `6773bbdfbb0ac30748b356b739735d11c7751949` |
| Branch | `main` |
| Result | `success` |
| Run URL | `https://github.com/sajjad-rabby/xeloxy-agent-app/actions/runs/49323386881` |

All three jobs passed: `fmt, clippy and test`, `interface unit tests` and
`computer plugin`. The Rust job additionally ran **Check the secret scanner
still works**, **Check the release staging still finds the built program** and
**Scan the tree for credentials**; all three succeeded. The staging check is
the one that would have caught the defect that made beta.1 unusable, and it
now runs on every push.

### Release outputs

| Artifact | Path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.2-x64.exe` | 96,976,231 bytes | `436fd20890c8107e9222f0e492973dab344a26f8c4c5dd8762cf005b48d5dca2` |
| Sidecar | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.2-x64.exe.sha256` | 100 bytes | — |
| Release folder | `E:\XELOXY-Rust\release\0.1.2-beta.2\` | 16 files (14 payload files plus `checksums.txt` and `RELEASE.md`) | `checksums.txt` records each payload file |

The bundled engine is the pinned OpenCode V2 2.0.26 build,
`e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088`, byte for
byte the one 0.1.0, 0.1.1 and beta.1 shipped. The engine did not change; the
application around it did.

### Release checks that ran

- `packaging/windows/build-release.ps1` staged the release folder from the
  directory cargo built into, and recorded the checksums of all fourteen
  payload files. It refuses to stage a program that does not carry the
  release version.
- The staged payload was compared with the beta.1 payload. All four
  application programs are **different** files, which is the first release in
  which that is true of a beta: beta.1's payload was the 0.1.1 programs.
- `packaging/windows/verify-release-layout.ps1` passed: the native helper was
  found beside the program, the plugin resolved at
  `plugins/xeloxy-computer` with `index.ts` as its root entry, the shipped
  engine imported the release plugin, the shipped program named the release
  plugin, and the engine the program started saw it.
- `packaging/windows/verify-installer.ps1` passed **27 checks, 0 failed**: a
  fresh install, an upgrade over the same folder, and an uninstall. The
  install carried all five program files and the plugin with their exact
  recorded SHA-256 values, the profile pointer named the isolated profile, the
  Start Menu group existed, the upgrade kept the profile, and the uninstall
  removed the program files, the registry entry and the Start Menu group while
  preserving the profile.
- The setup's SHA-256 was recomputed from the file on disk and matches its
  sidecar.
- The staged native helper was run: `xeloxy-computer --version` printed
  `xeloxy-computer 0.1.2-beta.2`, and `--check` still answered with the
  health response.

### Published release

| | |
| --- | --- |
| Release id | 481893182 |
| Tag | `v0.1.2-beta.2` → `6773bbdfbb0ac30748b356b739735d11c7751949` |
| Draft | false |
| Prerelease | true |
| Release page | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.2-beta.2` |

The release was published and then checked from outside the account, with no
credential of any kind:

- The unauthenticated release page returned HTTP 200 and carried the setup's
  name and its SHA-256.
- Both assets were downloaded without signing in. The downloaded setup is
  96,976,231 bytes and hashes to
  `436fd20890c8107e9222f0e492973dab344a26f8c4c5dd8762cf005b48d5dca2` — the
  recorded value, and byte for byte the file the installer suite had
  exercised.
- The tag was read back from the repository and points at the build commit.

The release is marked as a prerelease, so `0.1.1` remains the release the
releases page offers as **Latest**.

### What changed in 0.1.2-beta.2

- **The engine lookup names no other product.** It used to know the exact
  folder one particular desktop application installs into, and to read one
  environment variable that particular application published. It now finds
  both by shape: any program folder under the local application data
  directory that holds a `resources\sidecars` engine, and any application
  there that installed the engine as an npm package. `XELOXY_OPENCODE_BIN`
  remains the override for an engine anywhere else.
- **The release staging reads the folder cargo built into.**
  `packaging/windows/cargo-target.ps1` resolves one target directory, from
  `CARGO_TARGET_DIR` when it is set and `<repository>/target` otherwise, and
  the build, the copy and the portable build, the local install and the two
  launchers all use it.
- **The release gate holds every program to the version.** The native helper
  gained a `--version` flag, so all four shipped programs now carry the
  version they claim, and the staging refuses any that do not.
- **`packaging/windows/test-cargo-target.ps1`** proves all of the above, and
  CI runs it on every push.

### Not exercised in release QA

A clean Windows machine without WebView2, physical webcam and microphone
hardware, a live desktop check against a real native helper, Arc A380
hardware, Kiri and live Slack authentication were not exercised. They are
recorded as not tested rather than passed.

The setup is **not code signed**. The release states that disclosure plainly
and claims no public signature, SmartScreen reputation, cleared portrait
rights or Microsoft Store distribution.

## Not built here

- A signed installer. A publicly trusted certificate was not available, and
  signing is not a release blocker for this GitHub Releases distribution.
- An MSIX package or Microsoft Store release.
- A macOS or Linux build. The release is Windows x64 only.

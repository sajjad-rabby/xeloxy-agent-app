# XELOXY release status

This is the release gate record for XELOXY. It holds three records: the
superseded **0.1.0** release, the stable **0.1.1** release, and the current
**0.1.2-beta.1** beta. Each states what was verified, the accepted
unsigned-distribution position, the disclosed asset question, and the tests
that remain dependent on a person or other hardware.

`0.1.1` is the stable release and remains the one the releases page offers as
**Latest**. `0.1.2-beta.1` is published as a prerelease for people who want
to test the current build.

> The branch named below is the branch the 0.1.0 release was built on. It was
> consolidated into `main` on 2026-12-14; the record keeps the branch as it
> was, because the record says what was built and where it was built from.

## Product

XELOXY is a local-first AI agent desktop application for Windows. It runs a
Rust control plane, a local UI server, and OpenCode V2 or Rig as the answer
engine. Conversations, the board, automations, skills and settings are kept in
the profile on the approved E: drive. Provider keys live in the Windows
credential vault, never in a config file or the browser.

## The 0.1.0 release — superseded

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
| Status | Superseded by 0.1.1. The artifacts are unchanged on disk. |

0.1.0 was delivered through a commercial storefront that has since been
retired; the live channel is GitHub Releases, and 0.1.1 is the release that
is published there. The full 0.1.0 closure report is preserved in the
repository's Git history.

The release binaries include reviewed working-tree changes that are not yet
committed. No automatic commit or push was made.

## Verified in this release

- The full source gate passes: formatting is clean, Clippy is clean with
  `-D warnings`, the workspace suite reports 1,126 passed, 0 failed and 2
  ignored, the release build is clean, the local audit reports zero
  vulnerabilities, the SBOM and notices match the lock file (902 packages and
  37 direct dependencies), and the secret scan reports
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
- The setup and all three XELOXY executables were checked and are
  `NotSigned`. The bundled OpenCode engine retains its upstream Anomaly
  Innovations Authenticode signature.
- The four application hashes and the customer setup hash were recomputed from
  the files on disk. The setup sidecar names the exact final setup hash.
- The 0.1.0 setup and sidecar were published and downloaded again, and the
  remote setup was 95,241,129 bytes with SHA-256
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
this release, not a code-signing claim and not a release blocker.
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
the dependency licences, the SBOM or the third-party notices. The release
notes disclose this and make no clearance claim. A written statement from the
rights holder remains outstanding.

## User-dependent or not exercised

- A clean Windows machine with no WebView2 runtime.
- Physical webcam and microphone hardware.
- Arc A380 hardware validation.
- A live Kiri container test.
- Live Slack authentication.
- A Windows background reminder service and a startup entry; each needs
  explicit approval before creation.

Resolved after this record was written: the historical NVIDIA-shaped
fixture was removed from the working tree and the full Git history was
rewritten on 2026-12-14, with the commit subjects and both baseline tags
preserved. The repository is public and the published history contains no
credential-shaped literal.

## Gate decision

The engineering gates are green, the final customer setup is verified, the
installed application is working, and the unsigned-warning and avatar-rights
disclosures are accurate. XELOXY 0.1.0 was delivered on that basis. The
release does not claim a public signature, SmartScreen reputation, cleared
portrait rights, or completion of the user-dependent checks listed above.

## The 0.1.1 release — current

The workspace package version is `0.1.1` (`Cargo.toml`, `[workspace.package]`).
The `0.1.1` release has been built, verified, committed and published as a
GitHub Release. It is **not** code signed, and the `0.1.0` artifacts are
unchanged.

### 0.1.1 release identity

| | |
| --- | --- |
| Version | 0.1.1 |
| Release branch | `main` |
| Commit at release build | `e3dcc9c43cc95427fcb4a125a71016e30756e786` |
| Tag `v0.1.1` points at | `ee783d3b0892782a45c9f700f2fa27d01dcc4a8a` |
| Application release folder | `E:\XELOXY-Rust\release\0.1.1` |
| Customer setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe` |
| Setup size | 96,961,519 bytes |
| Setup SHA-256 | `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4` |
| Engine | OpenCode V2 2.0.26, Windows x64 (same pinned build as 0.1.0) |
| Publisher | Symcora |
| Windows identity | `XELOXY / 0.1.1 / Symcora` |
| Distribution | GitHub Release `v0.1.1` |
| Release page | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.1` |
| Published | 2026-12-14 11:36:57 UTC |
| Release id | 481546156 |

The setup was built from commit `e3dcc9c`. The tag `v0.1.1` points at
`ee783d3`, three commits later, and every one of those commits changes only
files under `docs/` — so **no shipped runtime code differs** and the binary
is the build of the tagged source.

"Byte-for-byte identical to a rebuild of the tag" is not a claim that can be
made for this toolchain, and is not made here. Two clean builds of the same
commit produce programs that differ from each other by build metadata only:
the PE `TimeDateStamp`, three linker copies of it in `.rdata`, and the 16-byte
CodeView debug GUID. The `.text` section, which holds the compiled code, was
byte-for-byte identical in every comparison.

The tag's commit hash is written here rather than in the tagged commit,
because a commit cannot contain its own hash.

That was arranged deliberately. An earlier build of this release was made from
`d52a052`, and the repository then moved: the CI toolchain was pinned, the
storefront purchase was removed, and eight tests that had been asserting
facts about the machine that ran them were rewritten to assert rules about the
code instead. One of those eight was a real fault — the session store in
`crates/xeloxy-ui/src/sessions.rs` compared two paths as strings, so a profile
folder reached through an 8.3 short name or through a junction was not
recognised as the profile root, and a conversation with no workspace was
reported as bound to one. The release was rebuilt from the corrected source
rather than published with that fix missing.

The bundled engine is the pinned OpenCode V2 2.0.26 build, byte for byte the
one 0.1.0 shipped.

### 0.1.1 continuous integration

The tag commit was verified by the repository's own CI before the tag was
cut: `fmt, clippy and test`, `interface unit tests` and `computer plugin`
all passed on the GitHub runner.

| | |
| --- | --- |
| Workflow run | 11 (`49271988619`) |
| Commit | `e3dcc9c43cc95427fcb4a125a71016e30756e786` |
| Branch | `main` |
| Result | `success` |
| Run URL | `https://github.com/sajjad-rabby/xeloxy-agent-app/actions/runs/49271988619` |

The `fmt, clippy and test` job installs the pinned MSVC toolchain through
`tools/ci/install-toolchain.ps1`, which is the same script a contributor
runs.

The Rust job runs `cargo test --workspace --no-fail-fast`, so one failing
test does not hide the rest of the suite behind it.

### 0.1.1 artifacts

| Artifact | Path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe` | 96,961,519 bytes | `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4` |
| Sidecar | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.1-x64.exe.sha256` | 93 bytes | — |
| Release folder | `E:\XELOXY-Rust\release\0.1.1\` | 14 files | `checksums.txt` records each one |

The release folder holds `xeloxy.exe`, `xeloxy-desktop.exe`,
`xeloxy-installer.exe`, `xeloxy-computer.exe`, the pinned engine at
`engine/opencode2.exe`, the OpenCode computer plugin at
`plugins/xeloxy-computer/`, `checksums.txt` and `RELEASE.md`.

The published `0.1.0` setup is untouched: `XELOXY-Setup-0.1.0-x64.exe` is
still 95,241,129 bytes with SHA-256
`1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722`.

### 0.1.1 release assets

| Asset | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.1-x64.exe` | 96,961,519 bytes | `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4` |
| `XELOXY-Setup-0.1.1-x64.exe.sha256` | 93 bytes | checksum sidecar for the setup |

The release was published and then checked from outside the account, with no
credential of any kind:

- The unauthenticated release page returned HTTP 200 and carried the setup's
  name and its SHA-256.
- Both assets were downloaded without signing in. The downloaded setup is
  96,961,519 bytes and hashes to
  `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4` —
  the recorded value, and byte for byte the file that the installer suite
  had exercised.
- The tag was read back from the repository and points at
  `ee783d3b0892782a45c9f700f2fa27d01dcc4a8a`.

The release folder on the build machine is `E:\XELOXY-Rust\release\0.1.1\`
and holds 16 files: the 14 payload files that `checksums.txt` records, plus
`checksums.txt` and `RELEASE.md` themselves.

### 0.1.1 release checks that ran

- The source gate, on a clean build with no cached artifacts and
  `RUSTFLAGS="-D warnings"`: `cargo fmt --all -- --check` clean,
  `cargo clippy --workspace --all-targets -- -D warnings` clean,
  `cargo test --workspace` reporting **1,350 passed, 0 failed, 2 ignored**
  across 53 test binaries, with no warning anywhere in the output.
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

The work in `0.1.1`:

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

### 0.1.1 not exercised

The native helper and the authenticated bridge have **not** been driven
against a running Windows application with a real window under control, and
the application has not been run from an installed layout. The payload was
built and verified and the plugin load was proved against the pinned engine,
but the takeover controls themselves have not been exercised on a live
desktop.

The 0.1.0 installed-workspace QA — 18 of 18 checks and an installed WebView
chat returning `SMOKE OK` through the Rig engine — was recorded against
0.1.0. It has not been re-run against the 0.1.1 setup.

A clean Windows machine without WebView2, physical webcam and microphone
hardware, Arc A380 hardware, Kiri and live Slack authentication remain
untested, exactly as they were for 0.1.0.

### 0.1.1 gate decision

The source gate is green, the staged release resolves both runtime lookups
against the pinned engine, the installer suite passed all 27 checks, the
setup's SHA-256 was recomputed from the file on disk and matches its
sidecar, and the setup is unsigned with the disclosure stated. XELOXY
0.1.1 is published on GitHub Releases on that basis. The release does not
claim a public signature, SmartScreen reputation, cleared portrait rights, a
live-desktop exercise of the takeover controls, or completion of the
user-dependent checks listed above.

## The 0.1.2-beta.1 release — superseded

The workspace package version is `0.1.2-beta.1` (`Cargo.toml`,
`[workspace.package]`), and the desktop and plugin manifests carry the same
version. This release has been built, verified, committed and published as a
GitHub Release.

It is marked as a **prerelease**, so `0.1.1` remains the release the releases
page offers as **Latest**. The beta is published so that people can test it.

### 0.1.2-beta.1 release identity

| | |
| --- | --- |
| Version | 0.1.2-beta.1 |
| Release branch | `main` |
| Commit at release build | `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b` |
| Tag `v0.1.2-beta.1` points at | `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b` |
| Application release folder | `E:\XELOXY-Rust\release\0.1.2-beta.1` |
| Customer setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.1-x64.exe` |
| Setup size | 96,978,112 bytes |
| Setup SHA-256 | `21d9333e6b3869cd0d8d6d165869580afe900884c315e173a5ccc9c9c92d35cd` |
| Engine | OpenCode V2 2.0.26, Windows x64 (same pinned build as 0.1.0 and 0.1.1) |
| Publisher | Symcora |
| Windows identity | `XELOXY / 0.1.2-beta.1 / Symcora` |
| Distribution | GitHub Release `v0.1.2-beta.1` |
| Release page | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.2-beta.1` |
| Published | 2026-12-14 14:17:25 UTC |
| Release id | 481758099 |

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

### 0.1.2-beta.1 continuous integration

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

### 0.1.2-beta.1 artifacts

| Artifact | Path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.1-x64.exe` | 96,978,112 bytes | `21d9333e6b3869cd0d8d6d165869580afe900884c315e173a5ccc9c9c92d35cd` |
| Sidecar | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.2-beta.1-x64.exe.sha256` | 100 bytes | — |
| Release folder | `E:\XELOXY-Rust\release\0.1.2-beta.1\` | 16 files | `checksums.txt` records each one |

The release folder holds `xeloxy.exe`, `xeloxy-desktop.exe`,
`xeloxy-installer.exe`, `xeloxy-computer.exe`, the pinned engine at
`engine/opencode2.exe`, the OpenCode computer plugin at
`plugins/xeloxy-computer/`, `checksums.txt` and `RELEASE.md`.

The published `0.1.1` setup is untouched, and so is `0.1.0`.

### 0.1.2-beta.1 release assets

| Asset | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.2-beta.1-x64.exe` | 96,978,112 bytes | `21d9333e6b3869cd0d8d6d165869580afe900884c315e173a5ccc9c9c92d35cd` |
| `XELOXY-Setup-0.1.2-beta.1-x64.exe.sha256` | 100 bytes | checksum sidecar for the setup |

The release was published and then checked from outside the account, with no
credential of any kind:

- The unauthenticated release page returned HTTP 200 and carried the setup's
  name and its SHA-256.
- Both assets were downloaded without signing in. The downloaded setup is
  96,978,112 bytes and hashes to
  `21d9333e6b3869cd0d8d6d165869580afe900884c315e173a5ccc9c9c92d35cd` — the
  recorded value, and byte for byte the file the installer suite had
  exercised.
- The tag was read back from the repository and points at
  `c91e34870405006e2d87eb1c65b0ee2e81d4bb9b`.
- `0.1.1` is still the non-prerelease release, so it remains **Latest**.

### 0.1.2-beta.1 release checks that ran

- The source gate, on a clean build with no cached artifacts and
  `RUSTFLAGS="-D warnings"`: `cargo fmt --all -- --check` clean,
  `cargo clippy --workspace --all-targets -- -D warnings` clean,
  `cargo test --workspace --no-fail-fast` reporting **1,345 passed, 0 failed,
  2 ignored** across 53 test binaries, with no warning anywhere in the output.
- `node --test tools/ui-smoke/*.test.mjs`: 39 passed, 0 failed.
- `node --test test/plugin.test.ts` in `plugins/xeloxy-computer`: 9 passed,
  0 failed.
- `python tools/security/make-sbom.py --check`: 902 packages, 37 direct
  dependencies; the files match the lock file.
- `tools/security/scan-staged-secrets.ps1` over the whole tree: 594 tracked
  files read, 0 findings.
- `tools/security/test-scan-staged-secrets.ps1`: 19 of 19 checks passed.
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

### 0.1.2-beta.1 not exercised

A clean Windows machine without WebView2, physical webcam and microphone
hardware, a live desktop check against a real native helper, Arc A380
hardware, Kiri and live Slack authentication were not exercised. They are
recorded as not tested rather than passed.

The setup is **not code signed**, and the release says so on its own page.

### 0.1.2-beta.1 gate decision

The source gate was green, the tagged commit passed CI, the staged release
resolved both runtime lookups against the pinned engine, the installer suite
passed all 27 checks, the setup's SHA-256 was recomputed from the file on
disk and matched its sidecar, and the setup is unsigned with the disclosure
stated. XELOXY 0.1.2-beta.1 was published on GitHub Releases on that basis,
as a prerelease, with 0.1.1 remaining the stable release.

**The gate was not sound.** The checks above were all true, and none of them
could tell that the setup carried the 0.1.1 programs: the staging read a
different folder from the one cargo built into. The claim that the rebuilt
payload was byte-identical was an artifact of that defect. The release was
therefore **superseded rather than deleted**, its body now says so plainly,
and `0.1.2-beta.2` was published in its place with the staging fixed and
the version guard in place.

The release does not claim a public signature, SmartScreen reputation,
cleared portrait rights, a live-desktop exercise of the takeover controls, or
completion of the user-dependent checks listed above.

## The 0.1.2-beta.2 release — current beta

XELOXY 0.1.2-beta.2 is the release to install. It is a prerelease: `0.1.1`
stays the release the releases page offers as **Latest**.

It is the first beta whose setup actually contains the code its tag points
at. `0.1.2-beta.1` was staged from the previous build by a packaging defect,
and it was superseded rather than deleted so that the record stays intact.

### 0.1.2-beta.2 release identity

| | |
| --- | --- |
| Version | `0.1.2-beta.2` |
| Tag | `v0.1.2-beta.2` → `6773bbdfbb0ac30748b356b739735d11c7751949` |
| Release id | 481893182 |
| Draft | false |
| Prerelease | true |
| Release page | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.2-beta.2` |
| Licence | MIT (`LICENSE`) |

The tag sits directly on the build commit. Every commit after the tag changes
only files that are **not part of the shipped payload**: this repository's
README and documents, the repository's own gates, and a `#[cfg(test)]` doc
comment in `crates/xeloxy-connectors/src/lib.rs`.

The release proves what it can prove: the build and the copy resolved the same
target directory, every one of the four application programs was checked to
carry the string `0.1.2-beta.2`, and each staged file was compared with the
built file by SHA-256 and was byte-for-byte identical.

The MSVC toolchain is **not bit-reproducible**, so the binary cannot be
described as byte-identical to a rebuild of the tag, and is not. Two clean
builds of the tagged commit produced four programs that differ from each
other in all four cases, by build metadata only: the PE `TimeDateStamp`,
three linker copies of it in `.rdata`, and the 16-byte CodeView debug GUID.
The `.text` section, which holds the compiled code, was byte-for-byte
identical, as were `.data`, `.pdata`, `.reloc` and `.rsrc`.

The shipped programs are the build of the tagged source, not a byte-for-byte
rebuild of it.

The full evidence is in `docs/BUILD_STATUS.md`: the hashes of two clean builds
of the tagged commit, and the byte-level comparison of the staged program
against a rebuild of the same source.

### 0.1.2-beta.2 continuous integration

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
**Scan the tree for credentials**; all three succeeded.

The staging check is the one that would have caught the defect that made
beta.1 unusable. It now runs on every push.

### 0.1.2-beta.2 artifacts

| Artifact | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.2-beta.2-x64.exe` | 96,976,231 bytes | `436fd20890c8107e9222f0e492973dab344a26f8c4c5dd8762cf005b48d5dca2` |
| `XELOXY-Setup-0.1.2-beta.2-x64.exe.sha256` | 100 bytes | — |

The release folder is `E:\XELOXY-Rust\release\0.1.2-beta.2\`: fourteen
payload files plus `checksums.txt` and `RELEASE.md`. `RELEASE.md` records
the commit, the state of the tracked files, and the cargo target directory
the build wrote to.

The bundled engine is the pinned OpenCode V2 2.0.26 build,
`e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088`, byte for
byte the one 0.1.0, 0.1.1 and beta.1 shipped. The engine did not change; the
application around it did.

### 0.1.2-beta.2 release assets

| Asset | Size | Download |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.2-beta.2-x64.exe` | 96,976,231 bytes | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/download/v0.1.2-beta.2/XELOXY-Setup-0.1.2-beta.2-x64.exe` |
| `XELOXY-Setup-0.1.2-beta.2-x64.exe.sha256` | 100 bytes | `https://github.com/sajjad-rabby/xeloxy-agent-app/releases/download/v0.1.2-beta.2/XELOXY-Setup-0.1.2-beta.2-x64.exe.sha256` |

### 0.1.2-beta.2 release checks that ran

- The full source gate passed on the pinned toolchain with
  `RUSTFLAGS="-D warnings"`: formatting clean, Clippy clean, and the
  workspace suite at **1,351 passed, 0 failed, 2 ignored** across 53 test
  binaries.
- The interface unit tests passed 39 of 39, and the computer plugin's own
  suite passed 9 of 9.
- The software bill of materials was regenerated for this version and matches
  the lock file: 902 packages, 37 direct dependencies.
- The whole tracked tree was scanned for credentials: 596 files tracked, 595
  read, 0 findings. The scanner's own self-test passed 19 of 19 checks.
- The packaging self-test passed 13 of 13 checks, and the whole-tree scan and
  the staging check ran on the GitHub runner too.
- `packaging/windows/build-release.ps1` staged the payload from the directory
  cargo built into, and refused to stage any program that does not carry the
  release version.
- The staged payload was compared with the beta.1 payload. All four
  application programs are **different** files, which is the first release in
  which that is true of a beta.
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
- The release was then checked from outside the account, with no credential:
  the unauthenticated release page returned HTTP 200 and carried the setup's
  name and its SHA-256; both assets downloaded without signing in; the
  downloaded setup is 96,976,231 bytes and hashes to
  `436fd20890c8107e9222f0e492973dab344a26f8c4c5dd8762cf005b48d5dca2`; and the
  tag was read back from the repository and points at the build commit.

### 0.1.2-beta.2 not exercised

A clean Windows machine without WebView2, physical webcam and microphone
hardware, a live desktop check against a real native helper, Arc A380
hardware, Kiri and live Slack authentication were not exercised. They are
recorded as not tested rather than passed.

The setup is **not code signed**, and the release says so on its own page.

### 0.1.2-beta.2 gate decision

The source gate was green, the tagged commit passed CI, the staged release
resolved both runtime lookups against the pinned engine, every staged program
carried the release version, the installer suite passed all 27 checks, the
setup's SHA-256 was recomputed from the file on disk and matched its sidecar,
and the setup is unsigned with the disclosure stated. XELOXY 0.1.2-beta.2 is
published on GitHub Releases on that basis, as a prerelease, with 0.1.1
remaining the stable release.

Unlike beta.1, this gate could tell that the payload was the build it
claimed to be. The release does not claim a public signature, SmartScreen
reputation, cleared portrait rights, a live-desktop exercise of the takeover
controls, or completion of the user-dependent checks listed above.

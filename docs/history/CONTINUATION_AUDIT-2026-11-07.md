# CONTINUATION_AUDIT.md

**Date:** 2026-11-07
**Scope:** Phase 0 of `XELOXY_FINAL.txt` — state reconciliation before further code edits.
**Method:** read-only inspection plus two non-mutating probes (a throwaway HTTP server on
port 4199 with its own profile at `E:\XELOXY-Rust\probe-profile`, stopped afterwards, and
`xeloxy.exe doctor`). No source files were edited during Phase 0 itself.

> A record of 2026-11-07. The paths it names have since moved: the folder
> reorganization of 2026-11-27 put the release tree at
> `E:\XELOXY-Rust\{release,tools,secrets}` and the scratch area, including the
> `probe-profile` and the `profile-*` folders, under
> `E:\Xeloxy Agent APP\.local`. The installed program and profile moved to
> `%LOCALAPPDATA%\Programs\XELOXY` and `%LOCALAPPDATA%\XELOXY`. See
> [`docs/DEVELOPMENT_LAYOUT.md`](../DEVELOPMENT_LAYOUT.md).

---

## 1. Verified baseline

| Item | Result | Evidence |
|---|---|---|
| Repo | `E:\Xeloxy Agent APP`, branch `master` @ `46f81c6` | `git status`, `git log --oneline -3` |
| Safety branch/tag | `backup/pre-upgrade` branch + tags `backup/pre-upgrade-46f81c6`, `baseline/pre-upgrade` exist | `git branch -a`, `git tag` |
| Approved avatar commit | `ad423ee` (nano-cube female face) exists; working-tree diff vs it is only the intended cube-budget plumbing + planet-sphere/strips removal | `git show ad423ee --stat`, `git diff ad423ee -- crates/xeloxy-ui/src/assets/avatar/nanocube.js` |
| Workspace | 18 crates, tauri 2.12.5, identifier `com.xeloxy.desktop` | `cargo metadata --no-deps`, `tauri.conf.json` |
| **Real test count** | **591 passed across 33 test binaries, 0 failed, 0 ignored, 0 compile errors** (586 at Phase 0; +5 from the Phase 1 isolation and pointer tests) | `cargo test --workspace` full output |
| Clippy | clean (`cargo clippy --workspace --all-targets`) | run output |
| fmt | clean (`cargo fmt --all`) | run output |
| MSVC linker | `E:\Game\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\link.exe` FOUND | filesystem check |
| REA | `E:\Game Factory Installation\tools\rea\scripts\rea.mjs` FOUND (run with `node`; do not reinstall) | filesystem check |
| Ghidra | FOUND; needs `JAVA_HOME=D:\Software Installation\java\jdk-21` (JDK 21 FOUND) | filesystem check |
| Rust homes | `E:\Rust\rustup`, `E:\Rust\cargo` FOUND | filesystem check |
| Windows SDK | 10.0.18362.0 FOUND | filesystem check |
| Desktop shell | Tauri v2.12.5 (`crates/xeloxy-desktop`), NOT Electron | `Cargo.toml`, source |
| Legacy tree | `E:\Xeloxy` untouched except files listed in §3 | timestamp audit below |
| Directive | `XELOXY_FINAL.txt` read in full (889 lines) | two reads covering 1–889 |

### 1a. Dependency graph

18 workspace crates, 25 unique external dependencies. Internal edges:

| Crate | Depends on (workspace) |
|---|---|
| `xeloxy-core` | — (leaf; the only crate with no internal dependency) |
| `xeloxy-hal` | core |
| `xeloxy-router` | core |
| `xeloxy-py` | core |
| `xeloxy-installer` | core |
| `xeloxy-security` | core |
| `xeloxy-engine` | core, security |
| `xeloxy-mcp` | core, security |
| `xeloxy-tasks` | core, security |
| `xeloxy-connectors` | core, security |
| `xeloxy-workspace` | core, security, tasks |
| `xeloxy-memory` | core, security, mcp |
| `xeloxy-migrate` | core, memory, security, mcp |
| `xeloxy-voice` | core, router |
| `xeloxy-vision` | core, router, security |
| `xeloxy-ui` | connectors, core, engine, hal, mcp, memory, migrate, py, router, tasks, vision, voice |
| `xeloxy-desktop` | core, ui |
| `xeloxy` (CLI) | core, engine, hal, mcp, memory, migrate, py, router, ui, voice |

Direct external dependencies of the four root crates: `xeloxy-core` → chrono, dirs,
once_cell, serde, serde_json, thiserror, tokio, tracing, uuid, tempfile · `xeloxy` →
anyhow, clap, serde, serde_json, tokio, tracing, tracing-subscriber · `xeloxy-desktop` →
anyhow, tauri, tokio, tracing, tracing-subscriber, tauri-build · `xeloxy-installer` →
anyhow, clap, dirs, serde, serde_json, tempfile.

### 1b. OpenCode binary / supervisor check

| Item | Result |
|---|---|
| Resolved binary | `C:\Users\Sajjad\AppData\Local\Programs\@<desktop agent app>\resources\sidecars\opencode.exe` (179,793,448 bytes, modified 2026-10-13 05:52:34) |
| On PATH | yes — `Get-Command opencode` resolves to the same sidecar |
| Resolution order | `config.binary` → `XELOXY_OPENCODE_BIN` → `opencode.exe` on PATH → `opencode.cmd` via the command interpreter (Windows only) → the installed sidecar of another desktop agent application |
| Supervisor outcome (live) | child pid 18108 on port 52986; `api_authenticated: true`, `http_reachable: true`, `process_started: true`, `model_ready: true`; `server_version: "unknown"`; `prompt_transport: v2` |
| Caveat | `model_ready` here is the R9 defect — `provider_connected: false` and `active_model: null` at the same time |

### 1c. Live MCP / Kanban endpoint check

| Endpoint | Result |
|---|---|
| `GET /api/mcp/servers` | 200 — `{"running":[],"servers":[],"transports":[{"id":"stdio","label":"Local process (stdio)"},{"id":"http","label":"Cloud endpoint (HTTP)"},{"id":"sse","label":"Cloud endpoint (SSE)"}]}` |
| `GET /api/mcp/status` | 404 — no such route; the live route is `/api/mcp/servers` |
| `GET /api/board` | 200 — 4 columns (backlog, progress, review, done), 0 cards |

### 1d. Diff stats

| Range | Result |
|---|---|
| `master...wip/phase0-2026-11-07` | 45 files changed, 4,687 insertions(+), 137 deletions(-) |
| `fe25922` phase 0 | 36 files changed, 4,363 insertions(+), 108 deletions(-) |
| `29e4f01` vault isolation | 12 files changed, 274 insertions(+), 29 deletions(-) |
| `4c1731b` profile pointer | 3 files changed, 62 insertions(+), 12 deletions(-) |

## 2. Completed work carried into this session (all uncommitted, in the working tree)

1. **Profile-path resolution** (`crates/xeloxy-core/src/paths.rs`, `lib.rs`):
   `XeloxyPaths::discover_default()` order = `XELOXY_HOME` → `profile-path.txt`
   (new `PROFILE_POINTER`, read by `installed_profile_path()`) → cwd/`.xeloxy`;
   new `default_profile_root()` export. Desktop shell `root_paths()` uses the same order.
2. **CredentialVault follows the profile** (`crates/xeloxy-security/src/vault.rs`, `lib.rs`):
   added `index_dir: Option<PathBuf>` + `with_index_dir(dir)`; `new()`/`with_prefix()`
   resolve `xeloxy_core::default_profile_root()`; `index_path()` prefers `index_dir`;
   `SecurityContext::new(data_dir)` uses `with_index_dir(data_dir)`.
3. **Installer** (`crates/xeloxy-installer/src/{main.rs,install.rs,windows.rs}`):
   writes `profile-path.txt` next to the program and removes it on uninstall;
   stray `/c` removed from the `reg add` argument list; Start-Menu shortcut,
   `DisplayIcon` and the "Done" message now prefer `XELOXY Desktop.exe` over the CLI.
4. **Earlier-session work still in place:** PowerShell console-flash fixes via
   `.hide_console()` in hal (gpu.rs, ollama.rs, desktop.rs), workspace git.rs, voice
   discovery.rs, security exec.rs; `/api/hal` uses `xeloxy_hal::cached_profile()`;
   engine readiness UI label map + `Failed` on resolve/spawn errors; custom MCP API
   (`mcp_api.rs`, `NetworkChoice`, 8 tests) with live refusals verified; Kanban board
   (`board.rs` redb BoardStore, 8 tests; `board_api.rs`; drag/drop UI); avatar
   minimize/expand + expanded chat panel in app.js; `.corner-badge` removed;
   branding "XELOXY Agent Engine".

## 3. Deviations already committed (disclosed, per the user's corrections)

1. **Code edits were made before Phase 0 started.** The edits in §2 predate the
   directive's "audit before editing" instruction. They are uncommitted working-tree
   changes, listed above, and will be committed under phase discipline.
2. **The old C: install was removed before the new E: install passed smoke tests**
   (contrary to §19.D). What actually happened, with evidence:
   - Profile data was migrated FIRST: `C:\Users\Sajjad\AppData\Roaming\xeloxy`
     (vault-index.txt + config/xeloxy.json) copied to `E:\Xeloxy\profile` before removal.
   - `C:\Users\Sajjad\AppData\Local\XELOXY` removed via its own uninstaller (exit 0);
     `HKCU\...\Uninstall\XELOXY` registry entry removed; old webview cache removed.
   - No user data was lost: everything is now backed up at
     `E:\XELOXY-Rust\backups\2026-11-07-profile-migration\`
     (`profile-from-c-drive\` + `legacy-tree-files-added-by-this-session\`).
3. **Five files + one directory were added to the legacy `E:\Xeloxy` tree** by the
   first install run (before the directive arrived). Evidence: CreationTime
   11/7/2026 08:07:05 for `install-manifest.json`, `profile-path.txt`, `XELOXY.exe`,
   `XELOXY Desktop.exe`, `xeloxy-installer.exe`; directory `E:\Xeloxy\profile` created
   11/7 07:46:47 and filled by the app run (board.redb created 08:31:09). Everything
   else in `E:\Xeloxy` is dated 10/15/2026 = pre-existing. All five files are backed
   up. Removal is gated on the user's Phase 1 procedure (evidence list → confirm →
   backup → delete only listed files → record).

## 4. Regressions / defects found (Phase 0 findings)

| # | Finding | Evidence | Fix phase |
|---|---|---|---|
| R1 | **Blank avatar stage root cause still unconfirmed.** `resolveCubeBudget(0)` → `createNanoCubeAvatar` returns `null` → blank stage is a real risk on CPU-only machines, but on THIS machine doctor reports tier `full`, cube budget 110000, Arc A380 Vulkan exercised, so zero-budget is not the cause here. Module graph verified complete: importmap `three → /assets/vendor/three.module.js` (vendored, embedded), all addon/shader files present, route `/assets/vendor/three/addons/{*path}` exists. | `xeloxy.exe doctor`; live probe below | 2a |
| R2 | **WebView2 profile writes to C:** `WebviewWindowBuilder` has no `.data_directory()`, so the WebView2 user-data folder lands in `C:\Users\Sajjad\AppData\Local\com.xeloxy.desktop` (recreated 11/07 08:31:09 after deletion — matches board.redb creation time, proving the installed app ran). | filesystem timestamps; `tauri.conf.json` | 1b |
| R3 | **Installer defaults are wrong:** `default_install_dir()`/`default_profile_dir()` and `packaging/windows/install.ps1` currently point at `E:\Xeloxy Agent`; the directive §2 requires `E:\XELOXY-Rust\app` + `E:\XELOXY-Rust\profile`. | installer source | 1b |
| R4 | **Release binaries are stale:** `xeloxy.exe paths` still resolves cwd/`.xeloxy` because the release build predates the paths.rs change. | `xeloxy.exe paths` output ("source: the working directory (.xeloxy)") | 1b |
| R5 | **Vault test isolation is incomplete.** `SlackTokenStore` test `save_load_delete_round_trip` and the migrate test that imports `XELOXY_TEST_MIGRATION_KEY` call `remember_name`, which now writes `vault-index.txt` into the REAL profile root (because `with_prefix`/`new()` resolve the profile root). Production paths are correct; tests need `with_index_dir(tempdir)`. | call-site audit: `slack/store.rs:119,167`, `migrate/apply.rs:514`, `tests.rs:613` | 1 |
| R6 | **Smoke-test residue in the repo:** `E:\Xeloxy Agent APP\.xeloxy\` holds config/board.redb (1.58 MB), config/usage.json, config/xeloxy.json, mcp/servers.json, memory/index.json. | filesystem listing | 1 |
| R7 | **Start-Menu shortcut points at the CLI** `XELOXY.exe` (created by the first install, before the shortcut fix). | `.lnk` target | 1b |
| R8 | **install.ps1 staged flow is thin** (build → check → install) vs the directive §19.B nine-stage flow. | install.ps1 source | 1b |
| R9 | **`model_ready` is reported while no provider is connected.** The check that produces it is **rung 4 of the readiness ladder** — `client.create_session(None, None, workdir)` returning `Ok(session)` in `crates/xeloxy-engine/src/supervisor.rs:411-423`. The code records `provider_connected = session.model.is_some()` but then sets `Readiness::ModelReady` **unconditionally**, so a session created with no model still yields `model_ready`, and `Readiness::is_usable()` (which matches only `ModelReady`) returns true. Live proof on an empty profile: `provider_connected: false`, `active_model: null`, `state: "model_ready"`, `readiness.model_ready: true`. | live `/api/status` on `E:\XELOXY-Rust\probe-profile`; `supervisor.rs:411-423`; `readiness.rs:81` | 2a |

## 5. Live probe result (blank-stage evidence, non-mutating)

Throwaway server on port 4199 with profile `E:\XELOXY-Rust\probe-profile` (stopped
afterwards; no xeloxy processes remain):

- `/` 200 (14,355 B), `/assets/app.js` 200 (93,416 B), `/assets/avatar/nanocube.js`
  200 (35,001 B), `/assets/vendor/three.module.js` 200 (1,272,972 B), all five
  addon/shader files 200, `/assets/avatar/portrait.jpg` 200 (189,782 B).
- `/api/hal`: tier=Full, avatar_cube_budget=110000, gpu=Intel(R) Arc(TM) A380 Graphics.
- `/api/status`: engine state=model_ready, label="Model ready".

Conclusion: the asset chain and budget are healthy on this machine; the blank stage
must come from runtime JS behavior (module evaluation, WebGL context creation, or an
exception inside `createNanoCubeAvatar`), which needs a browser-level probe in Phase 2a.

## 6. Exact next actions (phase order, per the directive + user corrections)

- **Phase 1 (vault + hygiene):** route the three `remember_name` test paths through
  `with_index_dir(tempdir)` (add a combined `with_prefix_and_index_dir` constructor);
  remove the §4-R6 smoke residue after listing it; gated legacy-tree file removal per
  the user's procedure (evidence list in §3.3, backup already taken).
- **Phase 1b (installer + shell):** defaults → `E:\XELOXY-Rust\app` / `E:\XELOXY-Rust\profile`;
  WebView2 `.data_directory()` on E:; rebuild release; fresh idempotent install;
  Apps & Features registration; recreate the Start-Menu shortcut; expand install.ps1
  toward the §19.B staged flow.
- **Phase 2a (avatar/UI repair):** browser-level probe of the blank stage; guard the
  `resolveCubeBudget(0)` path; minimize/restore overflow; Kanban polish.
- **Phase 2b (Rig adapter):** `xeloxy-rig` crate or a documented deferral.
- **Phase 2c (Rust-first Python audit):** inventory `xeloxy-py` usage; Python optional only.
- **Phase 2d (NVIDIA NIM live test):** only if a credential exists in the vault
  (vault index lists `provider/XELOXY_TEST_MIGRATION_KEY` names — verify without echoing).
- **Phase 3 (REA of the two reference applications):** summaries under the
  research tree, `docs/REFERENCE_ANALYSIS.md` (removed from the project after
  this record was written); the first application's NSIS PE is not
  REA-extractable (`unsupported_target`) — use the installed `app-dist` as reference;
  the second application's full-bundle graph times out at
  300 s (`provider_timeout`) — partial only.
- **Phases 4–11:** MCP completion, workspace, engine, release, verification, report —
  each phase ends with fmt/check/clippy/tests + a logical commit; no phase starts red.
- **Phase 10 (C: cleanup):** only after the E: install passes smoke tests; exact file
  list shown first; do-not-remove list applies (the two reference applications, REA,
  Ghidra, Java, Rust, MSVC, Node, Python, Ollama, the legacy `E:\Xeloxy` tree).

## 7. Blocked items (reported, not passed)

- Live cloud provider tests (NVIDIA NIM pending vault verification), live Slack OAuth,
  webcam/capture hardware tests, interactive-browser visual confirmation.
- REA cannot extract the first reference application's NSIS PE; the second
  application's full-bundle REA graph times out.
- Blank-stage root cause needs a browser-level probe (tooling exists; scheduled Phase 2a).

## 8. Phase 1 record (2026-11-07)

Branch `wip/phase0-2026-11-07`, created from `master` @ `46f81c6`. The backup branch
`backup/pre-upgrade` and the tags `backup/pre-upgrade-46f81c6` and
`baseline/pre-upgrade` were not touched.

### 8.1 Step 1 — repository hygiene

- `.gitignore` extended: `**/.xeloxy/`, `*.redb`, `*.redb.lock`, `vault-index.txt`,
  `probe-profile/`. The residue that was previously untracked
  (`crates/xeloxy-connectors/.xeloxy/`, `crates/xeloxy-migrate/.xeloxy/`) is now ignored.
- Secret scan over the staged diff and every untracked file: no secret-shaped strings.
  The single regex hit was a JavaScript `replace(/([a-z])([A-Z])/g, "$1 $2")` call.
- Commit `fe25922` — 36 files, +4,363 / −108.

### 8.2 Step 2 — vault test isolation (R5, closed)

- `CredentialVault::with_prefix_and_index_dir(prefix, dir)` added.
- Every vault-touching test now uses a unique random target prefix and a temporary
  index directory, and removes the credentials it created in a `Drop` guard:
  `xeloxy-security` round-trip and not-found tests, the Slack store round-trip, the
  Slack OAuth integration round-trip, and the migration provider-key test.
- `MigrationEngine::with_vault(vault)` added so the migration test can inject an
  isolated vault instead of the production one.
- The per-process `vault_guard` was replaced by a **named operating system mutex**
  (`xeloxy-security/src/test_support.rs`, feature `test-support`), because the Windows
  Credential Manager is machine-global: two test binaries writing and deleting at the
  same time made one `CredDeleteW` fail. This was observed, not assumed — the first
  parallel run failed with `delete failed`, and the same test passed in isolation.
- The real profile index was cleaned of two stale test names
  (`provider/XELOXY_TEST_MIGRATION_KEY`, `provider/XELOXY_TEST_MIGRATION_KEYEY`); both
  had no backing credential in the OS store. `opencode.server.password` was kept.
- After the fix: three consecutive runs of the three suites passed, the real profile
  index was untouched, no in-repo residue was regenerated, and no `XELOXY-TEST-*`
  credential leaked into the OS store.
- Commit `29e4f01` — 12 files, +274 / −29.

### 8.3 Step 3 — profile move to `E:\XELOXY-Rust\profile`

- Copied `E:\Xeloxy\profile` → `E:\XELOXY-Rust\profile`: 4 files, 8 directories, all
  four files SHA256-identical, no extras.
- `profile-path.txt` repointed to `E:\XELOXY-Rust\profile`.
- A byte order mark written by a Windows text editor broke the pointer reader
  (`os error 123`). `parse_profile_pointer` now strips the mark, and `profile_source()`
  reports where the active profile came from. Four regression tests cover it.
- The installed CLI now reports `root: E:\XELOXY-Rust\profile` and
  `source: the installed profile pointer (profile-path.txt)`.
- Commit `4c1731b` — 3 files, +62 / −12.

### 8.4 Step 4 — legacy tree cleanup (executed, approved item by item)

Preconditions, all satisfied before deleting:

| Condition | Result |
|---|---|
| App launched against the new profile | `XELOXY Desktop.exe` (pid 24096) served on port 56218; `/api/board` → 4 columns; `/api/status` → engine `model_ready` |
| Nothing written under `E:\Xeloxy\profile` | the new profile's `board.redb` advanced to 11:55:28; all four files under the old profile kept their pre-launch timestamps |
| No xeloxy process running | none before launch, none after the app was stopped |
| Registry | `HKCU\...\Uninstall\XELOXY` was already absent — nothing to export or remove; no XELOXY entry under HKLM |
| `profile\python` and `profile\skills` empty | confirmed: 0 files, 0 subdirectories each |
| No installer uninstall | `xeloxy-installer uninstall` was **not** run; every file was removed by explicit path |

Removed: 9 files, 9 directories (non-recursive, each verified empty first), and the
Start Menu shortcut (backed up first). The 12 pre-existing entries dated 2026-10-15 kept
their creation and last-write times; `config` (0 files), `data` (2,229 files / 111.2 MB)
and `scripts` (12 files) measured identical before and after. Full record:
`E:\XELOXY-Rust\backups\2026-11-07-profile-migration\removal-list.md`.

### 8.5 Pre-existing Python tree — read-only inventory

**What it is.** A Python voice-assistant stack, not a Rust artifact. `app/` holds five
modules — `agent.py` (a bridge to the OpenCode CLI over its JSON event stream),
`state.py`, `stt.py`, `tts.py` and `ui.py` (a pystray tray icon with a global
Ctrl+Alt+Space hotkey). `runtime/venv` is a Python 3.12.10 virtual environment.

**Whether it works.** Yes, as far as can be checked without running it. All five modules
parse (`ast.parse`, no bytecode written). The virtual environment runs and carries the
full stack: numpy, onnxruntime, sounddevice, pystray, keyboard, torch, piper, soundfile
and librosa are present; `webrtcvad` and `transformers` are not. All four ONNX models
load in onnxruntime — three Piper voices (`en_GB-alba-medium`, `en_US-lessac-medium`,
`en_US-ryan-medium`, 60 MB each) and the trained wake-word model `xeloxy.onnx`, which
has a training history alongside it.

**What runs from it.** `app/agent.py` launches
`C:\Users\Sajjad\AppData\Local\Programs\@<desktop agent app>\resources\sidecars\opencode.exe`
with `WORKDIR = D:\Xeloxy`. That directory exists and is the user's main working
directory — it holds their real projects (`ayucare`, `portfolio`, `symcora-aiops`,
`QC Operations`, …), `opencode.jsonc` and `AGENTS.md`. The sidecar binary exists.

**Whether data, logs and config hold real content.**

| Directory | Content |
|---|---|
| `data/` | **real content** — 2,229 files, 111.2 MB: 2,200 speech clips (89.9 MB), 24 noise samples (7.3 MB), 5 feature files (14.0 MB) |
| `logs/` | **real content** — 27 files: diagnostics, smoke-test logs, two `.wav` samples, a tray icon, and the scripts that produced them |
| `config/` | **empty** — no files and no subdirectories |
| `models/` | **real content** — 3 Piper voices, the wake-word model (`.onnx`, `.onnx.data`, `.pt`) and `train_history.json` |
| `audio/`, `cache/`, `backups/`, `docs/`, `tests/` | **empty** |
| `scripts/` | 12 files — smoke tests, diagnostics, training-data generation and wake-word training, plus their logs |

**Disposition options — not yet chosen, the tree has not been touched.**

1. **Keep it as is.** Nothing moves. The tree stays at `E:\Xeloxy` with its venv, models
   and dataset, and the Rust application continues to use `E:\XELOXY-Rust\`. Cost: two
   XELOXY trees on the same drive, and the Python one is the only place the trained
   wake-word model and the 111 MB dataset exist.
2. **Archive, then remove.** Copy the tree to `E:\XELOXY-Rust\archive\legacy-python-2026-11-07`
   (or a compressed archive), verify it, then delete `E:\Xeloxy`. Cost: the archive is
   still ~1 GB of venv and models; the venv is not relocatable without rebuilding.
3. **Migrate the useful parts, then remove.** Move `models\wake-word\` (the trained
   wake-word model, ~1.8 MB), the `data\` dataset and the `logs\` diagnostics into
   `E:\XELOXY-Rust\`, keep the venv only if the Python path is still wanted, and delete
   the rest. Cost: the Python bridge itself is not carried over — the Rust application
   has its own voice path (`xeloxy-voice`), so the wake-word model would need a Rust
   consumer before it is worth keeping.

The tree is untouched pending the user's choice.

## 9. Phase 1b-min, 2a and the conversation panel (2026-11-08)

Branch `wip/phase0-2026-11-07`. Four commits, each one building and passing on its own.

| Commit | What it carries |
|---|---|
| `cbbab15` | `fix(desktop)`: the WebView2 profile now lives in the cache folder beside the profile, not in the local application data on C:. |
| `598201d` | `feat(ui)`: the conversation panel, the nano-cube face, the agent steps, and the removal of the generic two-dimensional face. |
| `e429aa2` | `feat(router)`: the model picker, the gateway model discovery, and the reasoning-effort control. |
| `1939644` | `feat(ui)`: conversations bound to a workspace, with the transcript kept in the profile. |

### 9.1 The blank stage — root cause and fix

The stage was blank because `nanocube.js` referred to `planet.rotation.y` in a line that
survived the removal of the planet. The reference threw `ReferenceError: planet is not
defined` during module evaluation, so the face was never built. The line is gone and the
face renders: WebGL 2.0 on `ANGLE (Intel, Intel(R) Arc(TM) A380 Graphics, D3D11)`, the
canvas 504 × 555 and visible, zero exceptions.

The generic two-dimensional face is gone entirely — the `<canvas id="avatar-canvas">`
element, `drawAvatar()` (153 lines), the particle seeding and the 2D resize handler were
removed. When the GPU cannot run the nano-cube, the stage says so
(`#avatar-unavailable` + `#avatar-unavailable-reason`) instead of putting a different face
on screen. The likeness source is `assets/avatar/portrait.jpg`, the female face.

### 9.2 The layout

Auto-placement moved the right column into the wide middle track the moment the avatar
left the flow to become a corner bubble, and dropped the conversation panel into a new
row. Every panel is now pinned to its own track (`.sidebar` 1, `.column-left` 2, `.stage`
3, `.column-right` 4, `.chat-panel` 3). The dock and the conversation panel are mutually
exclusive, so the app never shows two composers at once, and the avatar bubble is
anchored to the stage's own right edge with a measured offset.

### 9.3 The model picker

`GET /api/models` lists the models of the connected providers, grouped by provider in the
interface. A provider that is not in the curated catalogue is asked once which models it
serves (`crates/xeloxy-router/src/gateway.rs`), so a gateway is not an empty list:
`opencode-zen` reports 81 models with their context window, their vision flag and their
reasoning levels. `POST /api/models/select` keeps the choice in
`profile/config/xeloxy.json` as `routing_mode`, `preferred_provider`, `preferred_model`
and `preferred_effort`.

A manual choice is a preference, not a lock: the chosen model goes first and the
automatic order stays behind it as failover (`execute_preferred`).

The effort control only appears for a model that reports levels, and the levels are the
provider's own — `opencode-zen/gpt-5.4` offers `none, low, medium, high, xhigh`. The
level is only sent when the chosen model accepts it, and it is written in the shape the
provider expects: `reasoning_effort` for the OpenAI-compatible family, `effort` for
Anthropic, `generationConfig.thinkingConfig.thinkingLevel` for Gemini.

### 9.4 Conversations and workspaces

A new conversation asks which folder it works in. The folder has to exist on this
machine, so a conversation never points at nothing, and the profile folder is always
offered. The transcript is kept in `profile/config/sessions.json`, so a conversation
survives a restart. The model and the effort can be set for one conversation alone,
without changing the default for the app.

### 9.5 Verification

- `cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean.
- `cargo test --workspace`: **607 passed, 0 failed, 0 ignored** across 33 binaries
  (baseline was 591; the new tests are the gateway discovery and the session store).
- Live probe over CDP against the release build: the new-conversation dialog opens with
  the title, the workspace picker, the model picker and the effort control; a
  conversation is created and the header shows its title and workspace; **0 exceptions,
  0 console errors**. The avatar probe confirms WebGL 2.0, a visible 504 × 555 canvas,
  no 2D canvas and 0 exceptions.

### 9.6 Still open

- The installer defaults still point at `E:\Xeloxy Agent` instead of
  `E:\XELOXY-Rust\app` / `E:\XELOXY-Rust\profile` (§6, Phase 1b).
- The engine readiness ladder still reports `ModelReady` without a successful minimal
  prompt (R9), and `server_version` / API compatibility still come from `/doc` rather
  than being read from it.
- The Ctrl+Alt+Space hotkey conflict with the legacy Python bridge, and the separate
  OpenCode sidecar port, credentials and workdir, are not yet written down.
- `docs/history/BUILD_STATUS-2026-11-16.md` still needs the five-status rewrite with evidence.


## 10. Phase 2 engine: the readiness ladder proves what it reports (2026-11-08)

Commit `fbd4785`. This closes R9 and the `/doc` requirement of directive line 272.

### 10.1 What the live engine actually does

Probed against the pinned sidecar (`opencode.exe`, reports `1.18.30`):

- `/api/health` answers `{"healthy":true}` with **no version field**; `/global/health`
  carries the real version. The ladder now falls back to the legacy endpoint so the
  report says `1.18.30`, not `unknown`.
- `/doc` serves a 478,968-byte OpenAPI 3.1.0 document whose `info.version` is a
  useless `1.0.0`; the 162 paths are what matter. All 13 endpoints the client calls
  are documented, including the legacy `/session/{sessionID}/message`.
- `POST /api/session` succeeds with **no `model` field even when a provider answers**,
  so `session.model.is_some()` cannot decide readiness. Only the prompt itself can.
- The v2 prompt route returns HTTP 500 (`UnknownError`, engine ref attached); the
  legacy surface answers in ~11 s with the real model id. A prompt costs ~82k input
  tokens on paid providers (the agent system prompt is that large); on the opencode
  gateway it is free, which is why the startup probe is acceptable.

### 10.2 The fourth rung

`wait_ready` no longer stops at a created session. After `ApiAuthenticated` it:

1. fetches `/doc` and validates it against the endpoints the client calls
   (`openapi.rs`, `EXPECTED_ENDPOINTS`); the result is recorded as `api_compat` in
   the readiness report and surfaced through `/api/status`. A missing or
   non-conforming document is recorded, not fatal;
2. sends `MINIMAL_PROMPT` ("Reply with the single word: ready.") through the
   dispatcher. Success sets `ModelReady` with the transport the prompt actually
   used and the model that answered (`active_model`, `provider_connected`);
   failure leaves the engine at `ApiAuthenticated` with the reason in `detail` -
   an honest "authenticated but the model did not answer" instead of a false
   `model_ready`.

The transport is recorded from the outcome, never wished for: the pinned build's
v2 prompt fails, so the report says `legacy_compat` and `prompt_transport_reason`
carries the engine's own error. The false `"v2"` claim is gone.

### 10.3 Tests

A canned HTTP server (`spawn_canned_server`) serves fixed bodies on a real
`TcpListener`, so the ladder is walked without spawning a child. Two ladder tests:
a session whose prompts all fail stays at `ApiAuthenticated` with the reason, and
an answering model reaches `ModelReady` with `legacy_compat` and the answering
model recorded. Three tests cover the OpenAPI validation.

- `cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean.
- `cargo test --workspace`: **613 passed, 0 failed** (baseline 607).

### 10.4 Live verification

Release build, real sidecar: the ladder reached `model_ready` with
`transport=legacy_compat`, `model=opencode/deepseek-v4.1-flash-free`,
`provider_connected=true`, `version=1.18.30`, and
`api_compat="OpenAPI 3.1.0 - all 13 client endpoints documented"`. The probe
session was deleted afterwards; the app and the engine were stopped.

One cold-start flake was observed: on the very first launch after a rebuild the
sidecar took longer than the 20 s startup timeout to bind its port, and the ladder
reported `failed` with the honest reason. The next launch bound instantly. The
timeout is the configured default; the failure path worked as designed.

### 10.5 Still open

- The installer defaults still point at `E:\Xeloxy Agent` instead of
  `E:\XELOXY-Rust\app` / `E:\XELOXY-Rust\profile` (A6, Phase 1b).
- The Ctrl+Alt+Space hotkey conflict with the legacy Python bridge, and the separate
  OpenCode sidecar port, credentials and workdir, are not yet written down.
- `docs/history/BUILD_STATUS-2026-11-16.md` still needs the five-status rewrite with evidence.

## 11. Phase 1b installer: the nine stages and a working Apps & Features entry (2026-11-08)

Commit `ed7e8a1`. The installer was the last open item from §10.5.

### 11.1 The paths

`default_install_dir()` now returns `E:\XELOXY-Rust\app` and
`default_profile_dir()` returns `E:\XELOXY-Rust\profile`, and
`packaging/windows/install.ps1` carries the same defaults. The installer refuses
the legacy Python tree. The profile is no longer created as a side effect of
`install()`; it is its own stage, so a second install cannot overwrite it.

### 11.2 The nine stages

A new `crates/xeloxy-installer/src/stages.rs` holds the nine stages of the
directive's §19.B flow, each returning a `StageReport` with a status of
`Ready`, `Warn`, `Skipped` or `Failed`:

| # | Stage | What it does |
|---|---|---|
| 1 | System prerequisites | the machine, the target drive, the free space through `sysinfo` |
| 2 | Package verification | the SHA-256 of every binary in the payload, through `sha2` |
| 3 | WebView2 | the installed runtime version, or guidance when it is absent |
| 4 | Sidecar dependencies | the OpenCode engine, Node, Git, and what was found |
| 5 | Profile | creates the profile if it is new, leaves it alone if it is not |
| 6 | Providers and connectors | what is configured; skippable; writes no credential |
| 7 | Optional Python runtime | reported, never installed |
| 8 | Optional Kiri | detection only, never installed |
| 9 | Shortcuts, registration, finish | the Start Menu shortcut, the registry entry, the paths |

Nothing is downloaded behind the person's back. A missing WebView2 runtime is
reported with guidance, Kiri is only detected, and no provider credential is
written during setup.

### 11.3 The registry bug

The Apps & Features entry was never actually written. The value commands were
missing both the `add` subcommand and the key path, so only the first `reg`
call did anything, and the install failed with
`could not write the uninstall entry: ["/v", "DisplayName", ...]`.

Every value is now written as `reg add <key> /v <name> /t <kind> /d <value> /f`.
The `/f` also removes the "overwrite (Yes/No)?" prompt, which would otherwise
hang a second install. The key is a parameter, so two tests write to their own
registry key (`XELOXY-Test`, `XELOXY-Test-Twice`) and clean up after
themselves.

### 11.4 The uninstall

`UninstallReport` gained the profile directory, read from the install manifest.
The uninstall prints four categories: the program files, the person's own data,
the logs and cache, and the external runtimes, which are never touched.

### 11.5 The real install

`xeloxy-installer.exe install --payload .\target\release` was run against the
release build. The result:

- `E:\XELOXY-Rust\app` holds `XELOXY.exe`, `XELOXY Desktop.exe`,
  `xeloxy-installer.exe`, `install-manifest.json` and `profile-path.txt`, the
  last pointing at `E:\XELOXY-Rust\profile`.
- The Start Menu shortcut `…\Programs\XELOXY.lnk` points at
  `E:\XELOXY-Rust\app\XELOXY Desktop.exe` (R7 closed).
- `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY` holds
  DisplayName, DisplayVersion 0.1.0, Publisher, DisplayIcon (the desktop
  shell), InstallLocation, UninstallString, NoModify and NoRepair.
- The installed CLI resolves the profile through the pointer file:
  `xeloxy.exe paths` → root `E:\XELOXY-Rust\profile`, source "the installed
  profile pointer (profile-path.txt)" (R4 closed).
- The installed desktop app reached `model_ready` with
  `transport=legacy_compat` and `model=opencode/deepseek-v4.1-flash-free`.
- The WebView2 data folder landed in `E:\XELOXY-Rust\cache\webview2\EBWebView`
  and `C:\Users\Sajjad\AppData\Local\com.xeloxy.desktop` was not recreated
  (R2 closed).
- No XELOXY folder exists anywhere on C: after the install and the launch.

The scratch install directory was deleted afterwards, and the uninstall output
was checked: four categories, and the profile kept without `--remove-profile`.

### 11.6 The gate

`cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace`: **629 passed, 0 failed** (baseline 613). The
installer crate went from 11 tests to 28.

## 12. The five reports, and the last open item (2026-11-08)

Commit `f2f6ea2`. Section 23 asks for five documents in the repository root.
Four did not exist and the fifth was dated 2026-11-06 with 525 tests in it.

| Document | What it carries |
|---|---|
| `docs/history/BUILD_STATUS-2026-11-16.md` | the five statuses used verbatim, one row per directive section, the evidence for every claim, the live verification table, and the blocked table with the exact cause of each blocker |
| `ARCHITECTURE.md` | the crate map, the engine adapter, the three settings that keep XELOXY's engine apart from any other application's sidecar, the profile ownership, the Python and Kiri boundaries, and the hotkey decision |
| `docs/REFERENCE_ANALYSIS.md` (removed from the project after this record was written) | the analysis of the two reference applications and the adoption decisions, with the licence boundary of the second one |
| `INSTALLATION.md` | the E: paths, the nine stages, the profile resolution, updating, uninstalling and recovery |
| `THIRD_PARTY_NOTICES.md` | the 35 direct Rust dependencies with their licences, the vendored Three.js r160, and the external programs XELOXY calls but never bundles |

### 12.1 The hotkey and the sidecar settings

Both were written down in `ARCHITECTURE.md` rather than left as folklore.

The legacy Python bridge registers `Ctrl+Alt+Space` system-wide at
`E:\Xeloxy\app\ui.py:73`. The Rust application registers no global hotkey. If
XELOXY takes one, it cannot be that chord while the legacy bridge runs, because
the `keyboard` library holds it system-wide and the second registration fails.
The choice is a different chord or stopping the legacy bridge first.

The three sidecar settings, and why each is deliberate:

| Setting | XELOXY | The trap |
|---|---|---|
| Port | `config.engine_port`, default 4096, from the profile | another application's sidecar uses its own port and pipe |
| Credentials | a generated password in the Windows Credential Manager, passed to the child only as `OPENCODE_SERVER_USERNAME` and `OPENCODE_SERVER_PASSWORD` | the vault stores UTF-8 bytes; a UTF-16 read returns half the characters and produces a false 401 |
| Working directory | the workspace of the request | the legacy bridge hardcodes `WORKDIR = D:\Xeloxy`, the person's real project directory |

### 12.2 R6 closed

The smoke residue at `E:\Xeloxy Agent APP\.xeloxy\` was listed (five files:
`config\board.redb` 1.58 MB, `config\usage.json`, `config\xeloxy.json`,
`mcp\servers.json`, `memory\index.json`), confirmed gitignored and untracked,
and removed. R6 is closed.

### 12.3 The gate

`cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace`: **629 passed, 0 failed**.

### 12.4 Still open

- Phase 2b (Rig adapter), 2c (the Python audit), 2d (the NVIDIA NIM live test),
  phase 3 (the REA analysis) and phases 4 to 11.
- The C: cleanup of phase 10, gated on the E: install passing its smoke tests.
- The live cloud provider test, the live Slack OAuth, the webcam hardware test
  and the REA extraction of both targets, all blocked as recorded in
  `docs/history/BUILD_STATUS-2026-11-16.md`.

## 13. Phase 2b: the Rig adapter (2026-11-09)

Commit `4924ae1`.

Section 7 of the directive asks for a dedicated `xeloxy-rig` crate, for the
real Rig APIs to be inspected before anything was written, for OpenCode to stay
the primary engine, for the router, the vault, the policy layer, the MCP
registry, the task store, the conversation store and the observability to be
reused rather than duplicated, for no permanent store inside the Rig adapter,
for the Rig run id to be mapped onto the XELOXY conversation and task ids, for
every Rig tool call to pass through the same security, permission and audit
layers as OpenCode, for an explicit engine choice with per-task telemetry and
no silent switching, for contract tests, and for a documented deferral if Rig
were immature.

Rig 0.46.0 was not immature, so the adapter was built rather than deferred.

### 13.1 The APIs, read from the pinned source

Nothing about Rig was written from memory. The crate was fetched and its
source read at
`E:\Rust\cargo\registry\src\index.crates.io-1949cf8c6b5b557f\rig-*-0.46.0`.
The findings that shaped the adapter:

| Question | The answer in Rig 0.46.0 |
|---|---|
| Where does a tool call get intercepted | `AgentHook::on_dispatch(&self, &HookContext, DispatchEvent<'_>)`, an RPITIT future returning `DispatchAction` |
| What can the hook do | `Proceed`, `Patch(EffectKind)` or `Deny(ErrorReport)` |
| What does a denial do | a report of kind `Cancelled` cancels the run; any other kind becomes the skipped result the model sees, so `ErrorKind::Denied` is the right kind |
| Where is the tool name | `EffectKind::ToolCall { name, args }` |
| Where is the run id | `HookContext::run_id()`, a counter id that renders as a decimal |
| How is a tool registered | `DynamicTool::new(ToolName, description, parameters, callback)`; `ToolName` lives in `rig::message`, not `rig::tool` |
| How is a model built | `OpenAIConfig::new(key).with_base_url(url).client().chat(model).erase()` and `OllamaConfig::new().with_base_url(url).with_api_key(key).client().completion(model).erase()` |
| How many turns does a run get | one, by default, which is not enough for a task that calls a tool, so the adapter sets eight |
| Can a run be resumed | `AgentRun` is serialisable and `Agent::resume(run)` exists, but a completed `AgentRunner` does not hand back its `AgentRun`, so the caller stores it |

Two traps cost time and are worth writing down. `ToolName::new_unchecked` is
`pub(crate)`, so the name has to go through `ToolName::new` and handle the
error. And Rig's mock model needs `from_stream_turns` rather than
`from_turns` for a streaming run, otherwise it fails with
`mock completion model has no scripted streaming turn`.

### 13.2 The crate

`crates/xeloxy-rig`, 1,419 lines across nine files, with `rig = "0.46"` as the
only new dependency.

| File | What it holds |
|---|---|
| `choice.rs` | `EngineChoice` resolution: an explicit task preference wins, `auto` keeps OpenCode primary |
| `provider.rs` | builds a Rig model from XELOXY's own `ProviderDefinition` and the vault key |
| `permission.rs` | the `AgentHook` that gates every tool call and writes the audit entry |
| `tools.rs` | maps MCP servers and tools onto XELOXY capabilities and builds the `DynamicTool` list |
| `engine.rs` | the run, the cancellation, the telemetry and the run-id binding |
| `error.rs` | the error type, including the permission denial that the UI can show |
| `tests.rs` | the contract tests |

The adapter keeps no store. It reads the provider from the router's catalogue,
the key from the vault, the policy from `PermissionSet`, the audit trail from
`AuditLog`, and the tools from `CapabilityHub`. The task id and the
conversation id travel in as fields and come back out in the telemetry and in
the audit entries, so the Rig run id is bound to both without a second
database.

### 13.3 The gate before the tool runs

The hook is the whole point of the phase, so it is worth being precise about
the order of events.

1. Rig asks to dispatch a tool call.
2. The hook reads the tool name and maps it to a XELOXY `Capability`. A tool
   that maps to nothing is treated as a `Connector` call, which is the
   cautious reading.
3. `PermissionSet::decide(capability)` returns `Allow`, `Deny` or
   `NeedsApproval`.
4. `Allow` writes an audit entry with kind `ToolCall` and outcome `allow`, and
   the tool runs.
5. `Deny` writes an audit entry with kind `Permission` and outcome `deny`, and
   returns `Deny(ErrorReport::new(ErrorKind::Denied, reason))`. The tool never
   runs.
6. `NeedsApproval` asks the approval gate. If there is no gate, the call is
   refused, because a policy that needs a person and has no person is a
   refusal, not a permission.

The audit entry carries the engine name, so a Rig tool call and an OpenCode
tool call are distinguishable in the same log.

### 13.4 The engine choice

`EngineChoice` is `Auto`, `OpenCode` or `Rig`, stored in `AppConfig` with a
`#[serde(default)]` so an existing profile still loads. `Auto` resolves to
OpenCode, which keeps the directive's "OpenCode stays primary" rule. A task
may name an engine, and an explicit task preference wins over the
configuration, but nothing switches a running task.

The choice is visible and settable: `GET /api/status` reports
`engine_choice`, and `POST /api/engine/select` takes `{"engine": "auto" |
"opencode" | "rig"}`, saves it to the profile and returns the saved value. An
unknown name is a 400 with the three valid names in the message.

### 13.5 The tests

28 tests in the new crate, and 3 more in `xeloxy-core` for the engine choice
and the config that predates it.

| Area | What is proved |
|---|---|
| the choice | `auto` keeps OpenCode primary, an explicit task preference wins |
| the provider | an OpenAI-compatible provider builds a model, a missing key is refused, an unsupported wire protocol is reported |
| the hook | an allowed tool is permitted, a denied tool is refused, a tool that needs approval is refused without a gate, an unknown tool is treated as a connector call, the hook observes tool dispatches |
| the tools | a shell server needs the shell capability, a read-only filesystem tool needs read and not write, a server that declares nothing is treated as a connector, the map covers every tool |
| the run | a tool call runs and the final text comes back, a denied tool never runs and the denial is audited, an allowed call is audited, a cancelled run reports the cancellation, a provider error is reported as a failure, a stored run round-trips |
| the identity | the run id is bound to the task and the conversation, the run id handle is shared with the engine, the audit log records the engine that ran, the engine reports the provider it used |
| the approval | the gate is consulted before a tool runs, a refused approval stops the tool |

The Rig tests use Rig's own mock model, so no network call and no credential
is involved.

### 13.6 The gate

`cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace`: **660 passed, 0 failed**. The previous phase
reported 629. The difference is the 28 Rig tests and the 3 config tests.

The per-crate list in `docs/history/BUILD_STATUS-2026-11-16.md` had one wrong number: `xeloxy-hal` was
written as 55 tests when the crate has 54. The total was right because the
list had also left out the single doc-test. Both are corrected.

### 13.7 Still open

- The chat path still sends every message to OpenCode. The Rig engine is
  built, gated and tested, and the choice is settable, but no message has been
  routed to it. That is the next piece of work, and it belongs to the phase
  that binds the conversation panel to the task centre.
- The approval gate is an interface with a test double behind it. The real
  gate, which asks the person in the interface, is not wired to the UI yet.
- The task store and the conversation store are not written by the Rig path.
  The adapter reports the ids and leaves the writing to the caller, which is
  the right boundary, but the caller that does it does not exist yet.


## 14. Phase 2d: the NVIDIA NIM live test

The credential arrived during this session: a temporary NVIDIA NIM key with a
few weeks of validity, given for testing. It was stored in the vault under the
migrate convention `provider/NVIDIA_API_KEY`, which makes the Windows
credential target `XELOXY/provider/NVIDIA_API_KEY`. The write and a read-back
were verified with a PowerShell P/Invoke round trip; the value was echoed only
in masked form (`nvapi-Tx...pD7U`) and never written to any file.

### 14.1 What was built

Two `#[ignore]`d live tests, one per crate. Both read the credential from the
vault through `CredentialVault::load` and skip cleanly when it is absent, so
the default `cargo test --workspace` run stays offline and green.

- `crates/xeloxy-router/src/tests.rs`:
  `live_nvidia_nim_answers_a_real_prompt`. It picks `nvidia-nim` from
  `default_catalog()`, probes it with `HealthChecker::probe`, then completes a
  real chat with `ProviderClient::chat_observed` on
  `nvidia/nemotron-3.5-lightning-30b-a3b`.
- `crates/xeloxy-rig/src/tests.rs`:
  `live_nvidia_nim_runs_a_real_prompt_through_rig`. It builds the model with
  `build_model` from the catalog definition and the vault key, wraps it in
  `RigEngine` with the permission hook and an audit log in a temp directory,
  and runs a real prompt.

`xeloxy-security` was added as a dev-dependency of `xeloxy-router` so the test
reads the credential the way the product does.

### 14.2 What the live runs showed

- Router probe: `Healthy` in 236 ms, detail `HTTP 200`.
- Router chat: 722 ms, 24 prompt, 16 completion, 40 total tokens. The reply
  was non-empty (the 16-token cap truncated a reasoning-style answer, which
  the assertion does not care about).
- Rig run: `engine=rig`, `provider=nvidia-nim`,
  `model=nvidia-nim/nemotron-3.5-lightning`, `transport=https`, 3417 ms,
  `tool_calls=0`, run id `Some("1")`, reply `ready`.

The Rig run went through the permission hook and the audit log like every
other run; with no tools registered there was nothing to gate, and the
completion dispatches are observed, not denied.

### 14.3 What was found

The vault keys that migrate writes under `provider/{env_key}` are not read
back into the router registry at startup. The registry resolves keys from
explicit per-process entries (`POST /api/providers/connect`) or from the
provider's environment variable. The live tests read the vault directly, so
the credential is proven, but the startup path that would make a vault-stored
key usable by the running app does not exist yet. That is recorded as open
work, not as a defect in the tests.

### 14.4 The gate

`cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace`: **660 passed, 0 failed**, with the two live tests
ignored. Both live tests were then run explicitly with `-- --ignored` and
passed.


## 15. Phase 2c: the Python audit

The directive asks for an audit of all Python files, Python subprocess calls,
PyO3 boundaries and Python runtime references, a precise report of which are
optional extensions versus core dependencies, and the removal of accidental
Python control-plane dependencies where possible.

### 15.1 The inventory

Every Python reference in the workspace was read and classified.

| Location | What it is | Classification |
|---|---|---|
| `xeloxy-py` `runtime.rs` | uv located on PATH, a project local virtualenv, `uv pip install`, `run_script`, `run_inline`; subprocess based, no PyO3 | Optional extension runtime |
| `xeloxy-py` `plugins.rs` | scans `plugins/*.py`, parses the docstring and top level `def` names; never executes | Optional extension boundary; the executor is not wired |
| `xeloxy` `main.rs` doctor | `xeloxy_py::find_uv()` for the toolchain report | Diagnostic only |
| `xeloxy-voice` `tts.rs` | Windows SAPI voice through `python -c` and `pyttsx3`; text on stdin, WAV to a temp file | First-party Python-only integration, no Rust replacement yet |
| `xeloxy-voice` `stt.rs` | local transcription through the `whisper` command line tool, 180 s timeout, model dir passed explicitly | First-party Python-only integration, no Rust replacement yet |
| `xeloxy-core` `config.rs` | `python_enabled` flag, default true | Reported in `/api/status`; never read by any runtime gate |
| `xeloxy-installer` `stages.rs` | stage 7 detects `uv` and `python` on PATH and reports; never installs | Detection only, as the directive requires |
| `xeloxy-security` `injection.rs` | `<|python_tag|>` among the prompt-injection patterns | Security filtering, not Python execution |

### 15.2 The control-plane check

The directive forbids Python as the main application server, primary
orchestration layer, main UI server, core memory system, provider router, MCP
supervisor, task scheduler, installer, or replacement for existing Rust
crates. Every process spawn in the workspace was listed: ollama and
nvidia-smi probes (`xeloxy-hal`), reg and powershell calls
(`xeloxy-installer`, `xeloxy-hal`), the engine sidecar supervisor
(`xeloxy-engine`), git (`xeloxy-workspace`), MCP stdio servers
(`xeloxy-mcp`), the sandboxed exec gate (`xeloxy-security`), uv and python
(`xeloxy-py`), python and whisper (`xeloxy-voice`). None of them puts Python
in the control plane. The router, the MCP supervisor, the task scheduler, the
memory engine, the UI server and the installer are all Rust.

### 15.3 What was removed

One accidental dependency: `crates/xeloxy-ui/Cargo.toml` declared
`xeloxy-py.workspace = true` while no file in the crate references it. The
dependency was removed and the crate rebuilt clean. No behaviour changed.

### 15.4 Gaps recorded, not hidden

Measured against the directive's extension-layer rules (permission-checked,
isolated, cancellable, resource-limited, must not inherit secrets):

- The two voice helpers inherit the full parent environment. A provider key
  set as an environment variable would be visible to them. The exposure is
  conditional: the vault path stores keys outside the environment, so it only
  matters when a person sets a key as an env var. The fix is to strip
  secret-shaped variables from the child environment; it is recorded as open
  work because the change touches hardware-adjacent paths that cannot be
  exercised on this machine.
- The SAPI helper has no timeout; the whisper helper has a 180 s one.
- The `python_enabled` flag is written to the config and reported in
  `/api/status`, but nothing reads it before running Python.
- Plugin discovery exists; plugin execution is not wired. When it is wired,
  it must go through the permission layer, which is the boundary the
  directive demands.

### 15.5 The gate

`cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace`: **660 passed, 0 failed**. The dependency removal
changed no test counts.


## 16. Phase 3: the REA analysis

The directive asks for a REA analysis of the two installed reference
applications. The earlier attempt was recorded as blocked for both: the first
application's NSIS installer PE returned `unsupported_target`, and the second
full-bundle graph timed out at 300 s with `provider_timeout`.

### 16.1 What was wrong with the earlier attempt

The command was the problem, not the targets. `analyze-javascript-application`
is the command for an Electron application: it takes an ASAR or an extracted
application directory and returns a `JavaScriptApplicationGraph` with typed
nodes, SHA-256 digests and per-observation provenance. The full-bundle graph
was the wrong unit of work for an Electron app, and the NSIS installer is not
an application at all.

REA's own doctor was run first. Ghidra 12.1.4 is healthy with JDK 21 and the
native decompiler matches the host. The failures it reports are Hopper, which
is a macOS engine, IDA, which is not configured, and the agent registrations,
which are not needed when the CLI is used directly.

### 16.2 The two runs

| Target | Input | Evidence id | Nodes | Graph |
|---|---|---|---|---|
| Reference application A | `resources/app.asar`, 8.8 MB, sha256 `ee2217011e79985a45d01eedfd8dc941803b172da1092dc2a9f420ad12a20120` | `ev_f16f1af5dd5d498f5cc129cb560e7a4c0a5ff3c346e5fa3bf34404830b8f31f4` | 11,456 | 245 MB |
| Reference application B | `resources/app-dist`, sha256 `e8dbf50896148eec6d57c9353a208329bd0ef8b19a6dc4a80e98c8ecbd025190` | `ev_8cb71c37a23164dadc6b8ef320d8f185fa092386507a09aa8b24916f9c2cad17` | 1,520 | 383 MB |

Both runs exited 0 and reported zero integrity contradictions. The output
went to the research tree, which the directive names as the place
for it. The graphs are large, so `.gitignore` now excludes them and only the
summaries are committed.

### 16.3 What reference application A shows

The installed shell is one ASAR with 1,031 files and 48 MB. The graph holds
7,283 JavaScript modules, 1,006 assets, 641 chunks, 19 source maps, 11
browser windows, 4 native addons and 3 packages.

The desktop surface is the finding. The renderer is given one context bridge
API with 320 members, and the main process answers 278 IPC
channels named `<app>:<domain>:<action>`, with the handlers in
`dist/electron-main.mjs` and the renderer side in `dist/electron-preload.js`.

Three parts of that surface are worth adopting, and the reasoning is in
`docs/REFERENCE_ANALYSIS.md` (removed from the project after this record was
written):

- The connection model: a list of connections, one primary, the last used
  one, a launch mode per connection, update all, update managed, and OAuth
  login and logout. XELOXY's registry has a connected flag and a key.
- The bootstrap surface: progress, cancel, continue locally, repair and
  reset. XELOXY's readiness ladder reports a state but cannot repair.
- The window model: 11 browser windows, five with dynamic options, including
  separate preview and popout windows.

The native side is `node-pty` 1.1.0 with the ConPTY prebuilds and
`get-windows` 9.3.0. XELOXY's terminal is Rust, so there is nothing to port.

### 16.4 What reference application B shows

The installed renderer is an extracted directory with 1,041 JavaScript
modules, 374 assets and one `electron-renderer` entrypoint that resolves
`index.html` to itself. The largest file is `assets/app-wParlLfH.js` at
5.7 MB.

The route table is complete in the evidence: `/`, `/welcome`, `/onboarding`,
`/signin`, `/dashboard`, `/dashboard/apps/:appId`, `/apps`, `/apps/:appId`,
`/activity`, `/automations`, `/calendar`, `/session`, `/session/:sessionId`,
`/extensions/*`, `/settings/*`, `/settings/ai`, and the workspace-scoped
forms `/workspace/:workspaceId/session`,
`/workspace/:workspaceId/session/:sessionId`,
`/workspace/:workspaceId/extensions/*` and
`/workspace/:workspaceId/settings/*`. That confirms the workspace-scoped
routing the directive names, and XELOXY's UI has no workspace-scoped route.

The preference surface is 16 `localStorage` keys under a single
application-prefixed namespace. The server connection is four of them:
`<app>.server.active`, `<app>.server.list`, `<app>.server.token` and
`<app>.server.urlOverride`. The list and the active marker are worth
adopting; the token stays in the vault.

### 16.5 What is still not covered

The installer PE of reference application B is still not a supported REA
target. The directive
says not to spend unlimited time on it when the installed renderer is
available, and the renderer is the application the person runs. The Python
side of reference application A is not covered by the graph, because the graph covers the
Electron shell; the source tree covers that part, and XELOXY leaves the
Python core alone.

The evidence is static. Every observation carries the limitation that static
syntax does not prove a relationship runs at runtime, and the AST coverage is
partial, so an absent fact is not proof of absence.

### 16.6 The gate

No source changed in this phase, so the gate is the one from phase 2c:
`cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace`: **660 passed, 0 failed**.



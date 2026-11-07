# CONTINUATION_AUDIT.md

**Date:** 2026-11-07
**Scope:** Phase 0 of `XELOXY_FINAL.txt` — state reconciliation before further code edits.
**Method:** read-only inspection plus two non-mutating probes (a throwaway HTTP server on
port 4199 with its own profile at `E:\XELOXY-Rust\probe-profile`, stopped afterwards, and
`xeloxy.exe doctor`). No source files were edited during Phase 0 itself.

---

## 1. Verified baseline

| Item | Result | Evidence |
|---|---|---|
| Repo | `E:\Xeloxy Agent APP`, branch `master` @ `46f81c6` | `git status`, `git log --oneline -3` |
| Safety branch/tag | `backup/pre-hermes-upgrade` branch + tags `backup/pre-hermes-upgrade-46f81c6`, `baseline/pre-upgrade` exist | `git branch -a`, `git tag` |
| Approved avatar commit | `ad423ee` (nano-cube female face) exists; working-tree diff vs it is only the intended cube-budget plumbing + planet-sphere/strips removal | `git show ad423ee --stat`, `git diff ad423ee -- crates/xeloxy-ui/src/assets/avatar/nanocube.js` |
| Workspace | 18 crates, tauri 2.12.5, identifier `com.xeloxy.desktop` | `cargo metadata --no-deps`, `tauri.conf.json` |
| **Real test count** | **586 passed across 33 test binaries, 0 failed, 0 ignored, 0 compile errors** | `cargo test --workspace` full output |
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
- **Phase 3 (REA Hermes/OpenWork):** summaries under `research/hermes-openwork/`,
  `REFERENCE_ANALYSIS.md`; OpenWork NSIS PE is not REA-extractable (`unsupported_target`)
  — use the installed `app-dist` as reference; Hermes full-bundle graph times out at
  300 s (`provider_timeout`) — partial only.
- **Phases 4–11:** MCP completion, workspace, engine, release, verification, report —
  each phase ends with fmt/check/clippy/tests + a logical commit; no phase starts red.
- **Phase 10 (C: cleanup):** only after the E: install passes smoke tests; exact file
  list shown first; do-not-remove list applies (Hermes, OpenWork, REA, Ghidra, Java,
  Rust, MSVC, Node, Python, Ollama, the legacy `E:\Xeloxy` tree).

## 7. Blocked items (reported, not passed)

- Live cloud provider tests (NVIDIA NIM pending vault verification), live Slack OAuth,
  webcam/capture hardware tests, interactive-browser visual confirmation.
- REA cannot extract the OpenWork NSIS PE; Hermes full-bundle REA graph times out.
- Blank-stage root cause needs a browser-level probe (tooling exists; scheduled Phase 2a).

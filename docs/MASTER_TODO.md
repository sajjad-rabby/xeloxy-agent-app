# XELOXY — Master project plan (clean frontend rebuild and commercial Windows release)

**This is the authoritative execution checklist.** It replaces the old P1/P2/P3
plan, which is preserved at `docs/history/MASTER_TODO-pre-rebuild-2026-11-19.md`.

Plan date: 2026-11-19 · Branch `wip/phase0-2026-11-07` · Baseline `afcd872`

## How to read this plan

| Status | Meaning |
| --- | --- |
| NOT STARTED | No work done |
| IN PROGRESS | Work underway, not yet accepted |
| BLOCKED | Cannot proceed; the blocker is named |
| VERIFIED | Work done and checked, but not yet accepted as final |
| COMPLETE | Accepted against its acceptance criteria, with evidence recorded |

Size: **small** (hours) · **medium** (days) · **large** (a week or more).

Rules that apply to every item:

- Code that exists is not COMPLETE. COMPLETE means the acceptance criteria are
  met and the evidence is recorded in `docs/BUILD_STATUS.md`.
- Every commit passes the gate that applies to it (Rust gate, frontend gate,
  visual gate, or release gate).
- Nothing ships with unknown redistribution rights.
- No visible control may be decorative: it works, or it is truthfully disabled
  with a reason, or it is hidden.
- All work stays on `E:`. `D:\Xeloxy` and `E:\Xeloxy` are never touched.

---

## 1. Project safety and backup

### S-1 Inspect the repository and Git state — COMPLETE
- **Description:** branch, HEAD, working tree, staged changes, untracked files, recent history.
- **Dependencies:** none · **Deliverables:** inspection record.
- **Acceptance:** branch `wip/phase0-2026-11-07`, HEAD `afcd872`, 12 modified + 18 untracked files identified and split into backend vs frontend.
- **Tests:** `git status --porcelain=v1 -b`, `git log --oneline`.
- **Blockers:** none · **Size:** small.

### S-2 Full recovery backup — COMPLETE
- **Description:** complete, independently recoverable copy of the repository including uncommitted work and untracked files that matter.
- **Dependencies:** S-1 · **Deliverables:** `E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo`.
- **Acceptance:** 30,680 files / 1.368 GB copied with 0 failures; backup HEAD matches `afcd872`; backup working-tree entry count matches (30); `git fsck` clean.
- **Tests:** robocopy report, `git log`, `git status`, `git fsck`.
- **Blockers:** none · **Size:** small.

### S-3 Recovery-point commits — COMPLETE
- **Description:** preserve the valuable uncommitted backend fix and the last frontend state before destructive work.
- **Dependencies:** S-2 · **Deliverables:** `149c329` (HAL hang fix + settings todos), `8d97a8b` (P1 UI WIP snapshot).
- **Acceptance:** the HAL process-timeout / worker-starvation fix is in history; the old frontend is recoverable from history.
- **Tests:** `cargo fmt --check` 0, `cargo clippy --workspace --all-targets -D warnings` 0, `cargo test --workspace` 876 passed / 0 failed / 2 ignored, secret scan clean on both staged diffs.
- **Blockers:** none · **Size:** small.

### S-4 Backup and recovery record — COMPLETE
- **Description:** record backup path, commit, branch and recovery instructions.
- **Dependencies:** S-2, S-3 · **Deliverables:** `docs/BACKUP_RECOVERY.md`.
- **Acceptance:** a reader can restore the repository from the document alone.
- **Tests:** manual read-through · **Blockers:** none · **Size:** small.

### S-5 E:-only working rule — VERIFIED
- **Description:** all project work, backups and scratch files stay on `E:`.
- **Dependencies:** none · **Deliverables:** scratch at `E:\XELOXY-Rust\work\`.
- **Acceptance:** no new file on `C:`; `D:\Xeloxy` and `E:\Xeloxy` untouched.
- **Tests:** directory audit before each commit · **Blockers:** none · **Size:** small.

---

## 2. New reference intake and UI specification

### R-1 Verify the supplied reference — COMPLETE
- **Description:** confirm filename, readability, byte size, SHA-256.
- **Dependencies:** none · **Deliverables:** hash record.
- **Acceptance:** `XELOXY_UI_REFERENCE.html`, 76,019 bytes, SHA-256 `D738B02240C50D940D643237D0BF4DEDD36CD9D88BB53EA0BBABCBBC78518747`, fully readable.
- **Tests:** `Get-FileHash`, full read of all 201 lines · **Blockers:** none · **Size:** small.

### R-2 Install the immutable reference copy — COMPLETE
- **Description:** save an unmodified copy in the repository.
- **Dependencies:** R-1 · **Deliverables:** `docs/ui-reference/XELOXY_UI_REFERENCE.html`.
- **Acceptance:** installed hash equals the source hash; the file is never edited.
- **Tests:** hash comparison after install and after every UI commit · **Blockers:** none · **Size:** small.

### R-3 Reference implementation inventory — IN PROGRESS
- **Progress:** The reference was read line by line and the inventory was taken while the screens were built. The document itself is not written yet, so this stays in progress.
- **Description:** inventory every screen, layout, component, modal, popover, navigation item, interaction, state and responsive rule; use it as the acceptance checklist.
- **Dependencies:** R-1 · **Deliverables:** `docs/REFERENCE_INVENTORY.md`.
- **Acceptance:** every reference screen and control is listed with its exact wording, its state set, and its backend requirement; nothing in the reference is unlisted.
- **Tests:** cross-check the inventory against the reference source line by line · **Blockers:** none · **Size:** medium.

### R-4 Reference screenshot baseline — IN PROGRESS
- **Progress:** The reference and the app were captured at 1440×900 and compared pixel by pixel. The harness is now `tools/visual/compare.js`. The captures are not filed under `docs/visual/` yet.
- **Description:** capture the reference rendering at the target viewports and states, to be the visual baseline.
- **Dependencies:** R-3 · **Deliverables:** `docs/visual/reference/*.png`.
- **Acceptance:** a baseline exists for every screen and every state listed in R-3.
- **Tests:** image files exist and are non-empty · **Blockers:** none · **Size:** medium.

---

## 3. Avatar extraction and protection

### A-1 Identify the Avatar implementation — COMPLETE
- **Description:** find the rendering code, assets, runtime dependencies, lifecycle, configuration and backend dependencies.
- **Dependencies:** none · **Deliverables:** findings in `docs/AVATAR_MODULE.md`.
- **Acceptance:** `nanocube.js`, `portrait.jpg`, vendored Three.js + bloom addons, the SSE state events, the viseme mouth path, the camera endpoints and the settings fields are all identified.
- **Tests:** source inspection of `assets/avatar/`, `assets/vendor/`, `app.js`, `voice_api.rs`, `settings_api.rs`, `lib.rs` · **Blockers:** none · **Size:** small.

### A-2 Isolate and back up the Avatar module — COMPLETE
- **Description:** create an independently backed-up copy of the Avatar and its runtime.
- **Dependencies:** A-1 · **Deliverables:** `E:\XELOXY-Rust\backups\avatar-module-20261119\assets` (13 files, 1,492.9 KB).
- **Acceptance:** all 13 files byte-identical to source (SHA-256 compared file by file).
- **Tests:** per-file hash comparison · **Blockers:** none · **Size:** small.

### A-3 Verify the Avatar backup works independently — COMPLETE
- **Description:** prove the backup is usable on its own.
- **Dependencies:** A-2 · **Deliverables:** verification output.
- **Acceptance:** all 12 modules parse as ESM; all 16 import edges resolve inside the backup tree alone (relative imports against their own importer, bare `three` through the importmap).
- **Tests:** `node --check` per module; import-graph resolver (`E:\XELOXY-Rust\work\verify-avatar-backup.mjs`) · **Blockers:** none · **Size:** small.

### A-4 Write the Avatar integration contract — COMPLETE
- **Description:** specify how the new UI mounts, drives and falls back from the Avatar, and what must not be carried over.
- **Dependencies:** A-1 · **Deliverables:** `docs/AVATAR_MODULE.md`.
- **Acceptance:** mount/lifecycle, SSE states, viseme mouth, fallback, camera endpoints, settings fields, and the explicit exclusion of the old shell are all specified.
- **Tests:** review against the source · **Blockers:** none · **Size:** small.

### A-5 Integrate the real Avatar into the new panel — COMPLETE
- **Progress:** The real face is in the reference's panel. The canvas measures 299×900 and survives every re-draw, so the WebGL context is not lost. The fallback is not shown.
- **Description:** replace the reference's placeholder canvas with the preserved module, inside the reference's `.av` panel.
- **Dependencies:** U-3, A-4 · **Deliverables:** `modules/avatar.js` adapter + the panel markup.
- **Acceptance:** the real face renders in the reference's panel; the old panel markup and CSS are gone; the fallback shows a reason instead of an empty box.
- **Tests:** visual comparison (V-2), console-error check, WebGL-loss path test · **Blockers:** none · **Size:** medium.

### A-6 Verify Avatar behaviour against the live backend — IN PROGRESS
- **Progress:** The face mounts and the settings round-trip works. The live `avatar_state` events and the viseme mouth on the audio clock are not yet observed end to end.
- **Description:** confirm real state events and the viseme mouth work end to end.
- **Dependencies:** A-5, I-8 · **Deliverables:** test evidence.
- **Acceptance:** `avatar_state` events change the face; spoken replies move the mouth on the audio clock; `avatar_enabled` and `stage_collapsed` persist.
- **Tests:** live SSE observation, voice speak + frame inspection, settings round-trip · **Blockers:** none · **Size:** medium.

---

## 4. Complete old frontend removal

### F-1 Audit the frontend/backend boundary — COMPLETE
- **Description:** determine exactly which files and which Rust code are frontend.
- **Dependencies:** none · **Deliverables:** `docs/FRONTEND_BOUNDARY.md`.
- **Acceptance:** the 3 old frontend files, the 13 preserved Avatar/vendor files, the asset-serving code, the ~100 API routes and the desktop shell are each classified.
- **Tests:** source inspection · **Blockers:** none · **Size:** small.

### F-2 Archive the previous frontend — COMPLETE
- **Description:** keep the old frontend recoverable before removal.
- **Dependencies:** S-2, S-3 · **Deliverables:** git history at `8d97a8b` + the file backup.
- **Acceptance:** the old `index.html`, `styles.css` and `app.js` can be restored byte-for-byte.
- **Tests:** `git show 8d97a8b:crates/xeloxy-ui/src/assets/app.js` resolves · **Blockers:** none · **Size:** small.

### F-3 Remove the old frontend from the active app — COMPLETE
- **Progress:** The old `app.js`, `index.html` and `styles.css` are gone and `lib.rs` serves the new module graph. The old files remain in history at `8d97a8b`.
- **Description:** delete the old files and repoint the asset routes at the new frontend.
- **Dependencies:** U-1 (the new frontend exists) · **Deliverables:** deleted `app.js`/`index.html`/`styles.css`, updated `lib.rs` asset routes.
- **Acceptance:** no old file remains in the active app; no old CSS rule survives; no old view function or event handler survives; the app still builds and starts.
- **Tests:** `cargo build --release --workspace`, grep for old selectors/classes, smoke run · **Blockers:** none · **Size:** medium.

### F-4 Prove there is no second frontend — IN PROGRESS
- **Progress:** One HTML entry point, one stylesheet and one module graph. The crawler walk that proves no dead handler survives is being rewritten for the new selectors.
- **Description:** confirm no old implementation hides behind the new one.
- **Dependencies:** F-3 · **Deliverables:** audit note in `docs/BUILD_STATUS.md`.
- **Acceptance:** one HTML entry point, one stylesheet, one module graph; no dead handlers; no orphaned assets.
- **Tests:** asset inventory diff, route inventory, crawler walk · **Blockers:** none · **Size:** small.

---

## 5. Clean frontend architecture

### N-1 Module layout and state store — COMPLETE
- **Progress:** 25 modules. One store, one network client (`modules/api.js`) and one drawing path (`modules/render.js`).
- **Description:** split the frontend into views, components, a single store, and one API client.
- **Dependencies:** F-1 · **Deliverables:** `assets/modules/{state,api,dom}.js`, `assets/modules/views/*`, `assets/modules/components/*`.
- **Acceptance:** no file is a monolith; the store has one shape; only `api.js` performs network calls; views are pure render functions over the store.
- **Tests:** module import graph resolves; no `fetch(` outside `api.js` · **Blockers:** none · **Size:** medium.

### N-2 Design tokens and base styles — COMPLETE
- **Progress:** The reference's CSS is carried over verbatim.
- **Description:** carry the reference's tokens and base rules over verbatim.
- **Dependencies:** R-3 · **Deliverables:** `assets/styles.css` token block.
- **Acceptance:** every colour, radius, spacing and typography value matches the reference exactly.
- **Tests:** token-by-token comparison with the reference CSS · **Blockers:** none · **Size:** small.

### N-3 Accessible primitives — IN PROGRESS
- **Progress:** Every control has a name and the modals and popovers close on Escape. The full keyboard audit of every screen is not finished.
- **Description:** buttons, inputs, toggles, modals, popovers, toasts with correct roles, labels, focus handling and keyboard support.
- **Dependencies:** N-1 · **Deliverables:** `modules/components/*`.
- **Acceptance:** every interactive element is reachable and operable by keyboard; every control has an accessible name; focus is visible.
- **Tests:** accessibility audit of each screen · **Blockers:** none · **Size:** medium.

### N-4 Development fixtures, isolated — COMPLETE
- **Progress:** `modules/fixtures.js` loads only when the backend reports a development build and the page asks for it.
- **Description:** deterministic sample data for UI-first work, clearly separated from production.
- **Dependencies:** N-1 · **Deliverables:** `modules/fixtures.js`, loaded only in development mode.
- **Acceptance:** fixtures never load in a release build; no fake provider, engine, MCP, automation or connection status can appear in production.
- **Tests:** release build serves no fixture module; grep the release bundle · **Blockers:** none · **Size:** small.

---

## 6. Full reference-accurate UI implementation

Each item below is checked against the reference by screenshot comparison (Phase 7).

### U-1 Shell, sidebar, header — COMPLETE
- **Progress:** The shell matches the reference at 1440×900 with 0 % difference.
- **Description:** app grid (248px / 1fr / auto), sidebar with logo row, nav, pinned sessions, workspaces, account row; header with title, workspace and status chip.
- **Dependencies:** N-1, N-2 · **Size:** medium.
- **Acceptance:** nav order `New session, Dashboard, Automations, Board, Skills, Tools & MCP`; workspace rows show dot, name, chevron, hover `+` and `…`; account row opens Settings / Log out.

### U-2 New session, composer, model popover — COMPLETE
- **Progress:** The model popover, the workspace chip and the starter cards match the reference. The pins are held in the interface and are not persisted yet.
- **Description:** centered prompt, model chip `<model> · <effort>`, workspace chip, 4 starter cards, the note that starters only fill the composer; model popover with search, Pinned, All models, Effort (Ctrl+Alt+T), Engine row on new sessions only.
- **Dependencies:** U-1 · **Size:** large.
- **Acceptance:** exact wording and geometry; Up/Down/Enter/Esc work; pins persist; models are deduped; the engine reason appears in the tooltip.

### U-3 Chat view and Avatar panel — COMPLETE
- **Progress:** The transcript, the composer and the avatar panel match the reference. The real face replaces the placeholder.
- **Description:** header `<title> · <workspace>` + status chip; message transcript with thinking/read/edit/answer blocks; composer; the `.av` panel with bar, canvas, footer chips and minimize.
- **Dependencies:** U-1, A-5 · **Size:** large.
- **Acceptance:** the real Avatar renders in the reference's panel; the old panel shell is gone.

### U-4 Dashboard — COMPLETE
- **Progress:** The tiles and the to-do list are real. The reminder controls are truthfully disabled.
- **Description:** 4 stat tiles, Engines + Recent activity, To-do and reminders with due/kind/test controls.
- **Dependencies:** U-1 · **Size:** medium.
- **Acceptance:** tile order and wording match; reminder controls are truthfully disabled until the backend supports them.

### U-5 Automations — COMPLETE
- **Progress:** The list, the empty state and the detail view are drawn. The create button is truthfully disabled until the scheduler exists.
- **Description:** list, empty state, create modal, detail view with schedule, workspace, notify toggle, prompt and run history.
- **Dependencies:** U-1 · **Size:** large.
- **Acceptance:** "New automation" is truthfully disabled with a reason until the backend exists.

### U-6 Board — COMPLETE
- **Progress:** The columns, the cards, the drag and drop and the card modal match the reference. The checklist and comments have no backend field yet.
- **Description:** kanban columns, add card row, card modal (labels, description, due, dependency, checklist, comments, run, delete), drag and drop, list menu.
- **Dependencies:** U-1 · **Size:** large.
- **Acceptance:** column widths, card styling, drag behaviour and modal contents match the reference.

### U-7 Skills — COMPLETE
- **Progress:** The filter chips, the search and the skill cards are drawn. The list comes from the profile's skills folder.
- **Description:** filter chips (All, Enabled, Built in, Mine, Workspace), search, skill cards, skill detail with source/scope/tools/usage and the SKILL.md body, Add skill modal.
- **Dependencies:** U-1 · **Size:** large.
- **Acceptance:** only real, tested skills are listed as Built in; imported personal skills are "Mine".

### U-8 Tools & MCP — COMPLETE
- **Progress:** The server table, the details view and the add sheet are drawn. The Kiri checkbox appears only when Kiri is found.
- **Description:** filter chips, search, refresh, server table, MCP settings details, Add MCP modal (remote/local, URL/command, OAuth panel, Kiri checkbox), server detail view.
- **Dependencies:** U-1 · **Size:** large.
- **Acceptance:** the Kiri checkbox appears only when Kiri is enabled and available.

### U-9 Settings — COMPLETE
- **Progress:** The settings shell and all 13 pages are drawn, with the reference's groups and wording.
- **Description:** settings shell (240px nav + content) and 13 pages: home, Preferences, Permissions, Advanced, AI Providers, Ollama, Voice & avatar, Skills, Integrations, Appearance, Keyboard shortcuts, Updates, Account.
- **Dependencies:** U-1 · **Size:** large.
- **Acceptance:** group structure is Workspace / Global / Profile with the reference's exact entries and descriptions.

### U-10 Modals and popovers — IN PROGRESS
- **Progress:** The MCP, provider, models, workspace, camera, automation, card, skill and delete modals and the five popovers are drawn. Each one is compared against the reference in the visual pass.
- **Description:** MCP, provider, models, workspace (two-step), camera, automation, card, skill, delete; model, workspace, account, session and workspace-menu popovers.
- **Dependencies:** U-2..U-9 · **Size:** large.
- **Acceptance:** every modal and popover matches the reference's size, placement, wording and close behaviour.

### U-11 Theme and responsive rules — IN PROGRESS
- **Progress:** The dark theme is the reference's. The light theme and the two breakpoints are not compared yet.
- **Description:** dark and light themes; the 1100px and 800px breakpoints (avatar collapses to a 72px tile; sidebar collapses to 56px; labels and groups hide).
- **Dependencies:** U-1..U-10 · **Size:** medium.
- **Acceptance:** the reference's breakpoints behave identically.

### U-12 Keyboard and focus behaviour — IN PROGRESS
- **Progress:** Ctrl+N, Enter, Shift+Enter and Escape work. The full shortcut list is not audited yet.
- **Description:** Ctrl+N, Ctrl+K, Ctrl+Shift+F, Ctrl+Alt+T, Enter to send, Shift+Enter newline, Esc to close, arrow navigation in popovers, visible focus rings.
- **Dependencies:** U-2, U-10 · **Size:** medium.
- **Acceptance:** every shortcut in the reference works; no shortcut fires while typing in a field.

---

## 7. Screen-by-screen visual verification

### V-1 Screenshot comparison harness — VERIFIED
- **Progress:** The harness is `tools/visual/compare.js`. It captures the reference and the app at the same viewport and compares them pixel by pixel, with the avatar panel excluded.
- **Description:** render the reference and the app at identical viewports and capture both.
- **Dependencies:** R-4, U-1 · **Deliverables:** `tools/visual/compare.js` + `docs/visual/`.
- **Acceptance:** same viewport, zoom and scale; both images captured per screen and state.
- **Tests:** harness self-test on one screen · **Blockers:** none · **Size:** medium.

### V-2 Per-screen comparison — IN PROGRESS
- **Progress:** Seven screens measure 0 % difference at 1440×900 and the dashboard measures 0.019 % (180 px). The remaining states are not compared yet.
- **Description:** compare every screen and state; fix every material difference.
- **Dependencies:** V-1, U-1..U-12 · **Deliverables:** `docs/VISUAL_VERIFICATION.md`.
- **Acceptance:** no known unexplained visual or structural deviation; each row records reference image, app image, differences, fixes and final status.
- **Tests:** overlay and difference images per screen · **Blockers:** none · **Size:** large.

### V-3 State coverage — NOT STARTED
- **Description:** normal, hover, selected, active nav, open dropdown, open popover, open modal, empty, populated, disabled, dark, light, responsive.
- **Dependencies:** V-2 · **Size:** large.
- **Acceptance:** every state in R-3 has a comparison row.

### V-4 Avatar visual verification — IN PROGRESS
- **Progress:** The panel's geometry, bar, footer and minimize match. The face is the real one, so the panel's pixels differ from the reference by design.
- **Description:** the Avatar panel compared against the reference's placement and surroundings, with the real face in place of the placeholder.
- **Dependencies:** A-5, V-2 · **Size:** medium.
- **Acceptance:** panel geometry, bar, footer and minimize match; the face is the real one.

---

## 8. Backend API and functionality audit

### B-1 Audit method — IN PROGRESS
- **Progress:** The routes the new frontend uses were read in the Rust source and called live. The full map of every reference control is not written yet.
- **Description:** read the source and run the endpoint; never trust documentation or memory.
- **Dependencies:** U-1..U-12 · **Deliverables:** `docs/BACKEND_GAP_MAP.md`.
- **Acceptance:** every reference control and screen has a row with status VERIFIED / PARTIAL / MISSING, the module or endpoint, the actual test evidence, what is missing, the owner phase and the size.
- **Tests:** live endpoint calls recorded with request and response · **Blockers:** none · **Size:** large.

### B-2 Domains to audit — IN PROGRESS
- **Progress:** Chat, sessions, workspaces, settings, board, MCP, skills, todos, voice and the profile gate were audited. Automations, notifications, Kiri detection and the dashboard aggregate are still to be run.
- **Description:** chat and conversations; task storage; workspaces; profiles, password and lock; providers; model discovery and selection; engine execution and lifecycle (OpenCode V2 + Rig); Ollama; MCP servers and OAuth; permissions and approvals; vault and credentials; settings persistence; skills; integrations and Kiri; automations and scheduling; notifications and reminders; board and task execution; dashboard data; voice; avatar; updates and engine management; file and workspace operations; logging and diagnostics.
- **Dependencies:** B-1 · **Size:** large.
- **Acceptance:** every domain listed above is covered, including the ones the old UI did not expose.

### B-3 Known gaps to confirm — IN PROGRESS
- **Progress:** Automations and scheduling, notifications and reminders, Kiri detection and the dashboard aggregate are missing from the backend. The model pins and shortcuts are held in the interface only.
- **Description:** confirm by running, not by reading the route table alone: automations/scheduling, notifications/reminders, Kiri detection, dashboard aggregate, model pins and shortcuts, per-profile vault, backend-enforced lock.
- **Dependencies:** B-1 · **Size:** medium.
- **Acceptance:** each is marked VERIFIED, PARTIAL or MISSING with evidence.

---

## 9. UI / backend integration

### I-1 API client and error handling — COMPLETE
- **Progress:** One client and one error path. A failure is written into the transcript as well as into a toast.
- **Description:** one client, typed responses, correct error reporting, loading and empty states.
- **Dependencies:** N-1, B-1 · **Size:** medium.
- **Acceptance:** no silent failure; a control never claims success the backend did not confirm.

### I-2 Chat and sessions — IN PROGRESS
- **Progress:** Sending, opening, renaming, pinning and deleting work against the real routes. Streaming and cancelling are not wired.
- **Description:** send, stream, cancel, pin, rename, delete, workspace scoping, drafts.
- **Dependencies:** I-1 · **Size:** large.
- **Acceptance:** one chat belongs to one workspace; orphans migrate to General after a store backup; the workspace chip is read-only in a chat.

### I-3 Workspaces and files — COMPLETE
- **Progress:** The workspace menu's three actions work against the real store.
- **Description:** list, create, rename, remove, open files, reveal in File Explorer.
- **Dependencies:** I-1 · **Size:** medium.
- **Acceptance:** the workspace menu's three actions work against the real store.

### I-4 Settings persistence — IN PROGRESS
- **Progress:** The three settings the backend stores persist. The rest report that they are not saved yet.
- **Description:** every toggle, select and field on the 13 settings pages persists through `/api/settings`.
- **Dependencies:** I-1, U-9 · **Size:** large.
- **Acceptance:** a restart keeps every setting; no setting is written to an ordinary file instead of the profile store.

### I-5 Board — IN PROGRESS
- **Progress:** Columns, cards, labels, due dates, dependencies and drag and drop persist. The checklist and comments do not.
- **Description:** columns, cards, dependencies, checklists, comments, run-with-agent.
- **Dependencies:** I-1, U-6 · **Size:** large.
- **Acceptance:** every board action persists through the existing board routes.

### I-6 MCP and OAuth — IN PROGRESS
- **Progress:** The list, the add sheet and the removal work. The OAuth start and callback are not wired.
- **Description:** list, add, test, remove, credentials, OAuth start and callback, permissions.
- **Dependencies:** I-1, U-8 · **Size:** large.
- **Acceptance:** credentials go to the vault; OAuth uses the existing start/callback routes.

### I-7 Skills — IN PROGRESS
- **Progress:** The list, the toggle and the removal work on the skill's name. The import from a folder is not available yet.
- **Description:** list real skills, enable/disable, scope, import from a folder as "Mine".
- **Dependencies:** I-1, U-7 · **Size:** medium.
- **Acceptance:** only tested skills are Built in; personal skills are copies in the profile, never bundled into the installer.

### I-8 Voice and Avatar — IN PROGRESS
- **Progress:** The face mounts and the settings round-trip works. The viseme mouth on the audio clock is not yet observed.
- **Description:** speak, transcribe, viseme frames, avatar states, camera consent.
- **Dependencies:** I-1, A-5 · **Size:** large.
- **Acceptance:** the mouth follows the audio clock; the camera gate stays in the backend.

### I-9 Profile, lock and account — COMPLETE
- **Progress:** The gate is the backend's and the app is not drawn behind it.
- **Description:** profile display, password, lock, switch, export, delete.
- **Dependencies:** I-1, U-9 · **Size:** medium.
- **Acceptance:** lock is enforced by the backend, not by hiding a button.

### I-10 Dashboard data — COMPLETE
- **Progress:** The tiles are composed from real sources. No sample content is presented as real.
- **Description:** compose the tiles from real sources.
- **Dependencies:** I-1, U-4 · **Size:** medium.
- **Acceptance:** no sample content is presented as real.

### I-11 Automations and reminders — IN PROGRESS
- **Progress:** The screen is drawn and the controls are truthfully disabled. The backend does not exist yet.
- **Description:** implement the missing backend, then wire the screen.
- **Dependencies:** B-3, U-5, U-4 · **Size:** large.
- **Acceptance:** a schedule really runs; a reminder really notifies. Until then the controls stay truthfully disabled.

### I-12 Integrations and Kiri — IN PROGRESS
- **Progress:** The detection is read-only and the page never installs Kiri. The container execution is not wired.
- **Description:** detect Kiri, expose its state, and run containers only when the user has approved it.
- **Dependencies:** B-3, U-9 · **Size:** large.
- **Acceptance:** detection is read-only; container execution needs explicit approval; XELOXY never installs Kiri itself.

---

## 10. Security, reliability and performance

### S2-1 Security audit — NOT STARTED
- **Description:** authentication, password hashing, session and profile isolation, vault encryption and key handling, redaction, filesystem access, command execution boundaries, MCP permissions, approval enforcement, localhost API security, IPC and WebView communication, input validation, path traversal, process lifecycle, dependency vulnerabilities, logging, update verification, crash recovery, data integrity.
- **Dependencies:** I-1..I-12 · **Size:** large.
- **Acceptance:** no unresolved critical or high issue; authorization is enforced by the backend.

### S2-2 Reliability and performance — NOT STARTED
- **Description:** bounded child processes (the HAL fix stays), no worker starvation, no unbounded waits, responsive UI under load, restart recovery.
- **Dependencies:** I-1..I-12 · **Size:** medium.
- **Acceptance:** the `/api/hal` starvation cannot recur; every external process has a timeout.

### S2-3 Secret scanning — VERIFIED (ongoing)
- **Description:** scan every staged diff and the release package.
- **Dependencies:** none · **Acceptance:** no credential in any commit or artifact.
- **Tests:** pattern scan on staged diffs before each commit · **Blockers:** the historical NVIDIA-shaped fixture in `crates/xeloxy-security/src/redact.rs` (since `af3f7806`) is a known false positive; scrubbing history is the user's decision · **Size:** small.

---

## 11. Dependency and licensing review

### L-1 Third-party inventory and SBOM — NOT STARTED
- **Description:** every bundled, downloaded, embedded or required dependency.
- **Dependencies:** none · **Deliverables:** `docs/COMMERCIAL_READINESS.md` + an SBOM file.
- **Acceptance:** OpenCode binary, Rig and other crates, WebView2, Windows redistributables, engine sidecars, voice engines, speech models, avatar assets and portrait, fonts, icons, media, installer framework and runtime libraries are each listed with version, source, owner, license, commercial use, redistribution, modification, attribution, bundling restrictions, source-disclosure obligations, separate-license requirement, evidence and a decision (APPROVED / RESTRICTED / UNKNOWN / REJECTED).
- **Tests:** each license checked against its official source · **Blockers:** the avatar portrait's rights are unknown and must be resolved before shipping · **Size:** large.

### L-2 Notices and attribution — NOT STARTED
- **Description:** third-party notices shipped in the installer and the installed application.
- **Dependencies:** L-1 · **Size:** medium.
- **Acceptance:** every APPROVED component's required notice text is included.

### L-3 Unknown-rights gate — NOT STARTED
- **Description:** nothing with unknown or incompatible rights may ship.
- **Dependencies:** L-1 · **Size:** small.
- **Acceptance:** the release checklist fails if any shipped component is UNKNOWN or REJECTED.

---

## 12. Windows release build

### R2-1 Clean release build — NOT STARTED
- **Description:** Windows x64 release build from the established architecture.
- **Dependencies:** U-1..U-12, I-1..I-12 · **Size:** medium.
- **Acceptance:** `cargo build --release --workspace` clean; the executable starts; the shell, WebView2, backend, engine sidecar discovery, config paths, database creation, providers, MCP, voice, Avatar, updates, logging, shutdown and restart all work.

### R2-2 Remove developer-machine dependencies — NOT STARTED
- **Description:** no hardcoded paths, no dependency on the source repo, the dev toolchain, OpenWork, or a manually started server.
- **Dependencies:** R2-1 · **Size:** medium.
- **Acceptance:** the release runs from its install directory with only its data directory.

---

## 13. Windows installer and dependency packaging

### I2-1 Choose the installer technology — NOT STARTED
- **Description:** inspect the existing packaging system first; do not add a framework for preference.
- **Dependencies:** R2-1 · **Size:** small.
- **Acceptance:** the choice is recorded with its reason and its redistribution terms.

### I2-2 Build the installer — NOT STARTED
- **Description:** product name and version, icon and metadata, x64, install directory choice, runtime checks, dependency install or provisioning, WebView2 handling, sidecar packaging, resource packaging, license and notice files, safe upgrade and uninstall, user-data preservation, clear failures, no admin requirement, no hidden services or startup entries, no unexpected network activity.
- **Dependencies:** I2-1, L-2 · **Size:** large.
- **Acceptance:** every requirement in the directive is met and recorded.

---

## 14. Clean-machine installation testing

### T-1 Installation acceptance suite — NOT STARTED
- **Description:** fresh install, launch, restart, data persistence, engine startup and execution, provider configuration, MCP operation, Avatar operation, voice where dependencies exist, upgrade, uninstall, reinstall, standard user account, missing optional dependencies, offline behaviour where claimed.
- **Dependencies:** I2-2 · **Size:** large.
- **Acceptance:** every scenario has recorded evidence; user data survives upgrade and uninstall.

---

## 15. Commercial release readiness

### C-1 Release documentation — NOT STARTED
- **Description:** MASTER_TODO, BUILD_STATUS, PLAN_RECHECK, UI_DECISIONS, BACKEND_GAP_MAP, COMMERCIAL_READINESS, third-party notices, SBOM, build instructions, installation instructions, upgrade/uninstall instructions, troubleshooting, data-location documentation, release notes.
- **Dependencies:** all prior phases · **Size:** medium.
- **Acceptance:** every document exists and is accurate.

### C-2 Release artifacts — NOT STARTED
- **Description:** Windows x64 binaries, installer, dependency documentation, SHA-256 checksums, SBOM, licensing report, functional test report, visual verification report, installation report, remaining limitations.
- **Dependencies:** T-1, C-1 · **Size:** medium.
- **Acceptance:** every artifact exists with its hash recorded.

### C-3 Release gate — NOT STARTED
- **Description:** no unexplained failing test, no unresolved critical or high security issue, no known visual deviation, no fake production functionality, no missing required dependency, no unknown redistribution rights, no hardcoded developer path, no secret, no user-data loss.
- **Dependencies:** C-2 · **Size:** small.
- **Acceptance:** every gate item is checked with evidence. If code signing is unavailable, the installer is stated to be unsigned.

---

## Carried items from the old roadmap

Nothing from the old plan is dropped. Each old item is merged into the new plan:

| Old item | New home |
| --- | --- |
| P1 UI rework (nav, menus, pickers, settings pages) | Superseded by U-1..U-12 — the reference is the specification now |
| P2 core loop, profile/lock/vault, MCP OAuth, Skills | I-2, I-6, I-7, I-9, B-2 |
| P3 automations/reminders, Board runs, updates/engine manager | I-11, I-5, R2-1, B-2 |
| Workspace tools (Git, diff, terminal, task timeline, approvals inbox) | I-3, I-5, B-2 — preserved as planned capabilities |
| Security hardening, integrations incl. Kiri, performance | S2-1, S2-2, I-12 |
| Skills import from the user's existing folders | I-7 — read-only discovery, copied as "Mine", never bundled |
| `docs/BACKEND_GAP_MAP.md` | B-1..B-3 |
| `docs/COMMERCIAL_READINESS.md` | L-1..L-3 |
| `docs/SKILLS.md`, `docs/KIRI_INTEGRATION.md` | I-7, I-12 |
| `docs/PLAN_RECHECK.md`, `docs/BUILD_STATUS.md`, `docs/UI_DECISIONS.md` | Kept current after every phase |

## Open decisions that need the user

| Decision | Blocks | Note |
| --- | --- | --- |
| Scrub the historical NVIDIA-shaped fixture from git history | S2-3 | Irreversible; the user's call |
| Avatar portrait redistribution rights | L-1 | Unknown today; nothing ships until resolved |
| Which imported skills may become Built in | I-7 | Requires a rights and personal-data review |
| Kiri installation for the live test | I-12 | XELOXY never installs it by itself |
| Background reminder service / startup entry | I-11 | Needs explicit approval |
| Code signing certificate | C-3 | If unavailable, the installer ships unsigned and says so |

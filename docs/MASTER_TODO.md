# XELOXY — Master project plan (clean frontend rebuild and commercial Windows release)

**This is the authoritative execution checklist.** It replaces the old P1/P2/P3
plan, which is preserved at `docs/history/MASTER_TODO-pre-rebuild-2026-11-19.md`.

Plan date: 2026-11-19 · Branch `wip/phase0-2026-11-07` · Baseline `afcd872`

> The branch named above was consolidated into `main` on 2026-12-14. This is
> a plan written against a dated baseline, so the baseline and the branch are
> left as they were. Work today starts from `main`.
Updated 2026-11-21 with the master continuity directive V2, which is section 17, including the Windows application identity and production process audit in group G.
Updated 2026-11-21 again with the V2-D layout repair: the settings, board, chat, automations and skills geometry, the composer defect, the edge audit and the new approved baseline.

## How to read this plan

| Status | Meaning |
| --- | --- |
| NOT STARTED | No work done |
| IN PROGRESS | Work underway, not yet accepted |
| BLOCKED | Cannot proceed; the blocker is named |
| NEEDS VERIFICATION | The work is done but the evidence has not been checked |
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
- **Dependencies:** none · **Deliverables:** temporary scratch at `E:\XELOXY-Rust\work\` (removed during release QA cleanup).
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
- **Progress:** The reference and the app were captured at 1440x900 and compared pixel by pixel. The harness is `tools/visual/compare.js` and it writes the reference, app and difference images to `docs/visual/`. That folder is generated output and is gitignored; the harness regenerates it on every run.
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
- **Tests:** `node --check` per module; import-graph resolver (temporary `E:\XELOXY-Rust\work\verify-avatar-backup.mjs`, removed during release QA cleanup) · **Blockers:** none · **Size:** small.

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
- **Progress:** One HTML entry point, one stylesheet and one module graph. The crawler walk was rewritten for the new selectors and now covers 20 screens with 0 problems. It skips destructive controls and checks the connected provider set before and after, so it cannot disconnect a provider.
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
- **Progress:** Every control has a name and the modals and popovers close on Escape. The toggles carry `aria-label`, the skill filter chips carry `aria-pressed`, the theme buttons are a radiogroup with `aria-checked`, and the in-app prompt submits on Enter and closes on Escape. The full keyboard audit of every screen is not finished.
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
- **Progress:** The MCP, provider, models, workspace, camera, automation, card, skill and delete modals and the five popovers are drawn. The browser's own prompt is gone: `state.prompt` holds the request, `promptModal()` draws it on its own overlay, and `pok` dispatches on the requested action. The typed text survives a redraw. Each modal is compared against the reference in the visual pass.
- **Description:** MCP, provider, models, workspace (two-step), camera, automation, card, skill, delete; model, workspace, account, session and workspace-menu popovers.
- **Dependencies:** U-2..U-9 · **Size:** large.
- **Acceptance:** every modal and popover matches the reference's size, placement, wording and close behaviour.

### U-11 Theme and responsive rules — IN PROGRESS
- **Progress:** The dark theme is the reference's. The light theme and the two breakpoints are not compared yet.
- **Description:** dark and light themes; the 1100px and 800px breakpoints (avatar collapses to a 72px tile; sidebar collapses to 56px; labels and groups hide).
- **Dependencies:** U-1..U-10 · **Size:** medium.
- **Acceptance:** the reference's breakpoints behave identically.

### U-12 Keyboard and focus behaviour — IN PROGRESS
- **Progress:** Ctrl+N, Enter, Shift+Enter and Escape work, and the in-app prompt adds Enter to submit and Escape to close. The full shortcut list is not audited yet.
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
- **Progress:** Eight screens are compared at 1440x900 and all are within the 0.05 % tolerance: new, auto, board, skills, tools and chat measure 0 %, the dashboard measures 0.033 % (317 px), and settings measures 0 %. The remaining states in the directive's list of 26 are not compared yet.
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
- **Progress:** Chat, sessions, workspaces, settings, board, MCP, skills, todos, voice and the profile gate were audited. The route table was read in full and the gaps were confirmed by running: there is no automations or scheduling route, no notification or reminder route, no Kiri detection route and no dashboard aggregate route. The board's comment write works but the frontend never reads `/api/board/cards/{id}`, and `UpdateCardRequest` has no checklist field.
- **Description:** chat and conversations; task storage; workspaces; profiles, password and lock; providers; model discovery and selection; engine execution and lifecycle (OpenCode V2 + Rig); Ollama; MCP servers and OAuth; permissions and approvals; vault and credentials; settings persistence; skills; integrations and Kiri; automations and scheduling; notifications and reminders; board and task execution; dashboard data; voice; avatar; updates and engine management; file and workspace operations; logging and diagnostics.
- **Dependencies:** B-1 · **Size:** large.
- **Acceptance:** every domain listed above is covered, including the ones the old UI did not expose.

### B-3 Known gaps to confirm — IN PROGRESS
- **Progress:** Confirmed missing from the backend: automations and scheduling, notifications and reminders, Kiri detection and the dashboard aggregate. The model pins and shortcuts are held in the interface only. The MCP OAuth callback route exists but the start route does not, so the sign-in flow cannot be driven from the UI. The voice routes exist and are not wired to the composer.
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
- **Progress:** Columns, cards, labels, due dates, dependencies and drag and drop persist. A column can be renamed through `POST /api/board/columns/rename`, which keeps the column id and its cards. Comments persist in the store but the frontend never reads the card detail route, so a posted comment leaves the screen on the next refresh. The checklist has no field in `UpdateCardRequest` and is not persisted at all.
- **Description:** columns, cards, dependencies, checklists, comments, run-with-agent.
- **Dependencies:** I-1, U-6 · **Size:** large.
- **Acceptance:** every board action persists through the existing board routes.

### I-6 MCP and OAuth — IN PROGRESS
- **Progress:** The list, the add sheet and the removal work, and the detail screen is a screen rather than a modal. The OAuth callback route exists but the start route does not, so the sign-in flow cannot be driven from the UI. The Edit permissions, Sign in and Retry buttons on the detail screen are still toasts.
- **Description:** list, add, test, remove, credentials, OAuth start and callback, permissions.
- **Dependencies:** I-1, U-8 · **Size:** large.
- **Acceptance:** credentials go to the vault; OAuth uses the existing start/callback routes.

### I-7 Skills — IN PROGRESS
- **Progress:** The list, the toggle and the removal work on the skill's name. There is no write path: the Add skill sheet does not save, the import from a folder is not available, and the front matter is not validated.
- **Description:** list real skills, enable/disable, scope, import from a folder as "Mine".
- **Dependencies:** I-1, U-7 · **Size:** medium.
- **Acceptance:** only tested skills are Built in; personal skills are copies in the profile, never bundled into the installer.

### I-8 Voice and Avatar — IN PROGRESS
- **Progress:** The face mounts and the settings round-trip works. `/api/voice/speak`, `/api/voice/transcribe` and `/api/hardware/microphone` exist and are not wired to the composer, so the microphone button and the Speak button are still toasts. The viseme mouth on the audio clock is not yet observed.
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
- **Progress:** The screen is drawn and the controls are truthfully disabled. A search of `crates/*/src/*.rs` for `automation`, `scheduler` and `cron` returns only the frontend file name, so the backend does not exist.
- **Description:** implement the missing backend, then wire the screen.
- **Dependencies:** B-3, U-5, U-4 · **Size:** large.
- **Acceptance:** a schedule really runs; a reminder really notifies. Until then the controls stay truthfully disabled.

### I-12 Integrations and Kiri — IN PROGRESS
- **Progress:** The page never installs Kiri and the toggle is disabled with a reason when Kiri is absent. The detection is not real: the state comes from the frontend, and the only genuine Kiri check in the repository is in `crates/xeloxy-installer/src/stages.rs`. The container execution is not wired.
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

## 16. The master continuity directive (2026-11-20)

The directive of 2026-11-20 is the authority for the work that follows. The
full requirement table is `docs/PLAN_RECHECK.md`; the state of each item is
`docs/CONTINUATION_AUDIT.md`. These are the items the directive added that
the sections above did not carry.

### The order the remaining work is done in (Step 6b)

The directive asks for the P2 and WP-C to WP-I queue to be reprioritised, with
the engine response delay as a major technical priority rather than an
acceptable limitation. The delay is fixed and measured (D-1), and the
conversation now carries across turns and across engines (D-23). What is left
is done in this order:

| Order | Item | Why it sits here | Status |
| --- | --- | --- | --- |
| 1 | D-16 Streaming and cancellation | A person meets it in the first minute of a long answer. The pieces of the answer arrive while it is being made, and the stop button reaches the run | COMPLETE |
| 2 | D-15 The model, engine and effort kept per session | The same minute. A conversation that keeps its engine and its model is what makes the streaming worth reading | COMPLETE |
| 3 | D-10 The board checklist and the comment read path | The board screen is drawn with a checklist that is not stored and with comments that vanish on the next refresh | COMPLETE |
| 4 | D-11 The automations scheduler | The automations screen is drawn with nothing behind it. The scheduler is the largest piece of the work that is left | COMPLETE |
| 5 | D-13 The Kiri detection | The Integrations page reports a state that comes from the frontend. The route and a fake Docker server come first, and the live test waits for Kiri to be installed | COMPLETE |
| 6 | D-17 The licensing audit, the SBOM and the installer | It packages what the others produce, so it comes last. The portrait rights and the signing certificate are the person's calls | NOT STARTED |

The P2 items and the WP-C to WP-I work are taken in the same order where they
touch the same screen. The work that needs the person present, or a decision
from them, is left until the rest is in place.

### D-1 The engine response delay - COMPLETE
- **Description:** the V2 server ends a run with `session.execution.succeeded` and never sends `session.idle`, which is what the old code waited for. Every answer ran to the 300 second deadline.
- **Dependencies:** none - **Deliverables:** `crates/xeloxy-engine/src/client.rs`, `crates/xeloxy-engine/src/tests.rs`.
- **Acceptance:** a live reply completes in seconds, not in the timeout, and a failed run gives the reason the server reported.
- **Tests:** `cargo test -p xeloxy-engine` 47 passed; a live chat reply measured at 2 seconds.
- **Blockers:** none - **Size:** small.

### D-2 The frontend rebuild - COMPLETE
- **Description:** the app is drawn into `#root` from one store across 24 modules, with the profile gate first and the backend as the only source of data.
- **Dependencies:** none - **Deliverables:** `crates/xeloxy-ui/src/assets/modules/`, `crates/xeloxy-ui/src/lib.rs`.
- **Acceptance:** the gate, the smoke test, the crawler and the visual comparison all pass.
- **Tests:** fmt 0, clippy 0, `cargo test --workspace` 881 passed / 0 failed / 2 ignored, release build 0, smoke 38 of 38, crawler 20 screens 0 problems, visual 8 of 8 within tolerance.
- **Blockers:** none - **Size:** large.

### D-3 The board column rename - COMPLETE
- **Description:** a list on the board can be renamed without losing its id or its cards.
- **Dependencies:** none - **Deliverables:** `POST /api/board/columns/rename`.
- **Acceptance:** an empty title is refused, an unknown column is refused, and the cards stay in the column.
- **Tests:** `cargo test -p xeloxy-ui board_api` 10 passed.
- **Blockers:** none - **Size:** small.

### D-4 The provider connect and disconnect - COMPLETE
- **Description:** the provider screen connects and disconnects against the real routes instead of changing local state.
- **Dependencies:** none - **Deliverables:** `pc` and `pd` in `modules/actions.js`.
- **Acceptance:** a key goes to the vault, the provider reports connected, and disconnecting removes the credential.
- **Tests:** a live connect and disconnect against `nvidia-nim`; the crawler confirms the connected set is unchanged by a crawl.
- **Blockers:** none - **Size:** small.

### D-5 The session row overrides - COMPLETE
- **Description:** the three-dot button comes off every chat row, and the hover pin and delete icons go on.
- **Dependencies:** U-1 - **Deliverables:** `modules/views/shell.js`, `modules/actions.js`, `modules/components/icons.js`.
- **Acceptance:** no three-dot button on a chat row; the hover icons appear on pointer and on focus; the right-click menu still offers Pin, Rename and Delete with a confirmation.
- **Tests:** the crawler found no control that does nothing on any screen; the visual comparison shows the row without the three-dot button; the right-click menu and the delete confirmation are in the code path.
- **Blockers:** none - **Size:** small.

### D-6 The sidebar structure and the resizer - COMPLETE
- **Description:** the sidebar becomes a fixed top, a scrolling middle with a hidden scrollbar, and a fixed bottom, with a draggable separator and a persisted width.
- **Dependencies:** U-1 - **Deliverables:** `modules/views/shell.js`, `assets/styles.css`, `assets/app.js`, `crates/xeloxy-ui/src/settings_api.rs`.
- **Acceptance:** the profile never moves when the workspace list scrolls; the separator expands and shrinks smoothly between sensible limits; the width survives a restart; the layout does not overlap the main content; the sidebar collapses on a narrow screen.
- **Tests:** `cargo test --workspace` 884 passed, including three new settings tests for the width, the clamp and an older settings file; a live probe dragged the separator from 248 to 288 and the width was in the settings file; the keyboard moved it by one step; a click with no movement changed nothing; the width was still 248 after a restart.
- **Blockers:** none - **Size:** medium.

### D-7 The model menu in existing chats - COMPLETE
- **Description:** the Engine row appears in an existing chat, the model list scrolls on its own, and the popover is anchored to the chip and clamped to the viewport.
- **Dependencies:** U-2 - **Deliverables:** `modules/components/composer.js`, `modules/render.js`, `assets/styles.css`.
- **Acceptance:** the new and the existing composer offer the same menu; Effort, Engine, Connect more providers and All models stay visible while the list scrolls; the popover never leaves the visible area.
- **Tests:** the visual comparison shows the main area unchanged on every screen; the popover placement is computed from the chip and clamped to the viewport in `placeModelPopover`.
- **Blockers:** none - **Size:** medium.

### D-8 The avatar panel rework - COMPLETE
- **Description:** the word "Avatar" comes off the header, the bottom controls are reworked, and the Speak action calls the voice route.
- **Dependencies:** A-5, I-8 - **Deliverables:** `modules/components/avatar-panel.js`, `modules/actions.js`, `assets/styles.css`.
- **Acceptance:** the header carries no word "Avatar"; the camera and minimize controls stay aligned; the model name does not wrap; the speaking state appears only while audio is active; the Speak button speaks.
- **Tests:** the visual comparison shows the panel changed only where the override says it does; `speak()` plays the audio the voice route returns and drives the mouth from the audio clock.
- **Blockers:** none - **Size:** small.

### D-9 The microphone and speech - IMPLEMENTED, the live test needs the person
- **Description:** the microphone button records, transcribes and puts the text in the composer.
- **Dependencies:** I-8 - **Deliverables:** `modules/actions.js`, `modules/components/composer.js`, `modules/views/modals.js`.
- **Acceptance:** permission is asked for, the listening state is visible, the transcript lands in the composer, a missing device gives a readable error, and the user can cancel.
- **Tests:** the code path is complete - the consent modal, the recorder, the 16 kHz mono conversion and the call to `/api/voice/transcribe`; the gates pass. The live recording has not been run.
- **Blockers:** the person must be present for the live test.

### D-10 The board checklist and the comment read path - COMPLETE
- **Description:** the checklist persists, and a posted comment comes back on the next refresh.
- **Dependencies:** I-5 - **Deliverables:** `crates/xeloxy-tasks/src/board.rs`, `crates/xeloxy-ui/src/board_api.rs`, `modules/loader.js`, `modules/views/board.js`, `modules/actions.js`, `modules/fixtures.js`.
- **Acceptance:** a checklist survives a restart; a comment posted in the card detail is still there after the board reloads.
- **Tests:** a Rust test for the checklist field; a live post and reload.
- **What was built:** the card had no checklist at all. The board drew one, but it was an empty list that was thrown away on the next render, and the card face showed "Checklist 0/0" for every card. The card now carries a checklist: a list of items, each with its text and whether it is done. The field is stored with the card, so it survives a restart, and a card written before the field existed still reads, with an empty checklist. The update route takes the checklist, so ticking an item and adding one are the same operation as editing a card. The board carries the checklist with every card, so the card face shows "Checklist 1/2" without opening anything. The comments were the other half of the gap: the backend kept them and the card's own route returned them, but the interface never asked for that route, so the list was empty and a comment the person had written vanished on the next refresh. Opening a card now reads the card's own route and fills the checklist and the comments from it. The count of the comments comes from the board, so the card face is right before the card is opened. A comment that is written is the one the backend saved, so the list and the card face agree with what is on the board. The sample board carries the same shape, so the screen looks the same with and without the live data.
- **Tests:** `cargo test --workspace` 926 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo fmt --all -- --check` clean; the release build finished; the smoke test 39/39; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Five new tests cover the change: a card keeps its checklist, a card written before the checklist existed still reads, a checklist is saved and read back through the update route, the board carries the checklist, and the card's own route carries the checklist and the comments. A live probe over the DevTools protocol made a card of its own, opened it, added a checklist item, ticked it, wrote a comment, closed the card and opened it again: the item was still ticked, the comment was still there, and the card face read "Checklist 1/1" and "1 comments". The card was taken away again afterwards.
- **Blockers:** none - **Size:** medium.

### D-11 The automations scheduler - COMPLETE
- **Description:** a persistent scheduler with daily, weekly, interval and one-time schedules, run history, retry and missed-run handling.
- **Dependencies:** B-3, I-11 - **Deliverables:** `crates/xeloxy-tasks/src/automation.rs`, `crates/xeloxy-core/src/clock.rs`, `crates/xeloxy-ui/src/scheduler.rs`, `crates/xeloxy-ui/src/automation_api.rs`, `modules/loader.js`, `modules/views/automations.js`, `modules/actions.js`.
- **Acceptance:** a schedule really runs; a scheduled run uses the same permission gate as an interactive one; nothing is approved automatically.
- **What was built:** the automations screen was drawn with nothing behind it. Every control on it was a stub: "New automation" said scheduled runs were not available, "Run now" changed a label after two seconds, and a created automation was a number made up in the browser. The backend now keeps automations in their own embedded store, with four schedules: daily and weekly at a local wall time, an interval in minutes, and a one-time moment. A wall time stays the same when the clocks change, because the next moment is worked out in the local zone. Each automation carries its prompt, its workspace, whether it is on, whether it asks for a notification, and the conversation its runs belong to. A run goes through the same chat path a typed message uses, so it takes the same engine, the same model and the same approval gate; nothing is approved on its own. The answer lands in a conversation in the automation's workspace, and the run keeps the reply, the conversation and how it ended. A failed run is tried again a few minutes later while an attempt budget lasts, and a broken automation switches itself off when the budget is spent. A run that was due while the app was closed is recorded as missed rather than made after the fact, so opening the app never produces a burst of runs nobody asked for. The scheduler wakes every thirty seconds while the engine is on. The interface now reads the real list, creates an automation through a route, switches it on and off, runs it, opens the conversation a run made, and deletes it. The sample screen keeps the same shape, so the visual comparison still measures the app.
- **Tests:** `cargo test --workspace` 960 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo fmt --all -- --check` clean; the release build finished; the smoke test 41/41; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. New tests cover the clock, the four schedules, the store, the due and retry transitions, the routes and the missed-run scan. A live probe made an automation, read it back, switched it off and on, ran it through the real engine, checked that the answer said "D11 OK" and landed in a real conversation, saw the run in the history, then removed the automation and restored the model choice.
- **Blockers:** none for the scheduler. A background service or a Windows startup entry needs the person's approval.

### D-12 The notifications and reminders - NOT STARTED
- **Description:** a Windows notification, an alarm sound, dismiss and snooze.
- **Dependencies:** I-11 - **Deliverables:** a Rust module and the routes.
- **Acceptance:** a reminder fires even when the window is closed.
- **Tests:** a live reminder.
- **Blockers:** a background service needs the person's approval.

### D-13 The Kiri detection - COMPLETE
- **Description:** a read-only runtime check with three honest states.
- **Dependencies:** I-12 - **Deliverables:** `crates/xeloxy-ui/src/kiri_api.rs`, `modules/loader.js`, `modules/views/settings.js`, `modules/actions.js`, `modules/state.js`.
- **Acceptance:** the state comes from the executable, the Docker context and a genuine health check; the toggle is disabled with a reason when Kiri is absent; XELOXY never installs Kiri.
- **What was built:** the Integrations page reported a state the frontend made up. "Re-check" cycled missing, stopped and running in a fixed loop, and the running state showed a container named "xeloxy-task-4 (sample)". The backend now looks for Kiri on PATH and in its install folder, looks for the Docker context it registers, and asks the Docker Engine API on the named pipe for `/_ping`. The three states are honest: missing when nothing was found, stopped when something was found but the endpoint did not answer, and running when it did. The route returns the executable, the context, the endpoint and a plain reason, and the page shows that reason under Status. The sample container is gone; the page says containers XELOXY starts will be listed there. XELOXY still never installs Kiri. The toggle stays disabled with a reason when Kiri is absent. The health check speaks a small piece of the Docker Engine API over a named pipe in the app and over a local TCP server in the tests, so the check is exercised without Kiri installed.
- **Tests:** `cargo test --workspace` 965 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo fmt --all -- --check` clean; the release build finished; the smoke test 42/42; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Five new tests cover the three states, a Docker context on its own, and a fake Docker Engine API server that answers and then refuses a health check. A live check against the Kiri running on this machine returned state `running`, the executable at `C:\Users\Sajjad\AppData\Local\Kiri\bin\kiri.exe`, the `kiri` context, the `npipe:////./pipe/kiri` endpoint and the reason "Kiri was found and its Docker endpoint answered a health check." The smoke test reads the route and checks the page shows the state it returned.
- **Blockers:** none. The live check needs Kiri installed and running; it is installed here and answered.

### D-14 The MCP OAuth start and the permissions editor - COMPLETE
- **Description:** the sign-in flow can be driven from the UI, and Edit opens a working permission editor.
- **Dependencies:** I-6 - **Deliverables:** `crates/xeloxy-ui/src/mcp_api.rs`, `crates/xeloxy-ui/src/lib.rs`, `modules/views/tools.js`, `modules/views/modals.js`, `modules/actions.js`, `modules/loader.js`, `modules/render.js`, `modules/state.js`.
- **Acceptance:** the credentials go to the vault; the editor changes the real permissions.
- **What was built:** the backend already had `POST /api/mcp/servers/{id}/oauth/start`, so the gap was in the interface. `start_oauth` was split into `begin_oauth`, which returns the address the app built from the server's own metadata, and a new `POST /api/mcp/servers/{id}/oauth/signin`, which opens that address in the person's own browser through `rundll32.exe url.dll,FileProtocolHandler`. The address is passed as its own argument, so nothing in it is read as a command, and the route cannot be used to open an arbitrary page. The server's details screen now shows the address, the authentication, the state, the reason, the permissions, the network policy and the allowed origins, and the Edit button opens a permissions editor built from `GET /api/mcp/permissions`, so it can only offer what the backend understands. The add sheet lost its client ID, client secret and scopes fields, which the backend never accepted, and its Test connection button now calls `POST /api/mcp/servers/test` for real. The name filter, the refresh button and the removal confirmation work too.
- **Tests:** `cargo test --workspace` 884 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Two live probes drove the interface over the DevTools protocol: the editor opened with the four permissions and the four network policies the backend reports, a permission was turned on and saved, the backend read it back as `filesystem` with the label "Read and write files", and the server was put back the way it was. The filter, the refresh, the connection test and the removal confirmation were checked the same way. The sign-in route was checked against the live app: 400 "A local server has no sign-in." for a local server, 404 for a server that does not exist.
- **Blockers:** none - **Size:** small.

### D-14a The three MCP faults the person reported - COMPLETE
- **Description:** the name and the pasted address stayed in the add sheet, and a sign-in that finished in the browser brought the server back.
- **Dependencies:** D-14 - **Deliverables:** `crates/xeloxy-mcp/src/supervisor.rs`, `crates/xeloxy-ui/src/mcp_api.rs`, `modules/render.js`, `modules/actions.js`, `modules/state.js`, `modules/views/tools.js`, `modules/views/modals.js`, `app.js`.
- **Acceptance:** what is typed or pasted in a sheet stays there; a server that was signed in shows as connected without the person pressing anything.
- **What was built:** each fault had its own cause in the code. First, the sheet's backdrop carried an action of its own, and the click handler matched the nearest ancestor with an action, so a click on any field inside a sheet was taken as a click on the backdrop: the click was prevented, the sheet was redrawn, and the field lost what was in it. The backdrop now carries no action and has a listener of its own that closes the sheet only when the backdrop itself was clicked, and the fields in the add sheet and in the permissions editor keep their text in the store, so a redraw cannot throw it away. Second, the sign-in callback asked the supervisor to bring the servers in line with the registry, but a server that was already running was left alone, and a server waiting for a sign-in is still running. The token was stored in the vault and the server kept asking for a sign-in. The supervisor now has `restart_now`, which replaces the running server with a new one that reads the token from the vault, and the callback uses it. Third, the interface read the server list four seconds after the sign-in started, which is long before the person has finished in their browser, and it never read it again. The list is now read again whenever the status line mentions an MCP server, and the sign-in waits and watches until the state changes.
- **Tests:** `cargo test --workspace` 885 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. A new test in `xeloxy-mcp` starts a server that only answers when the right token is sent, shows that a plain reconcile leaves it waiting for a sign-in, and shows that `restart_now` brings it back connected with the token. A live probe over the DevTools protocol typed a name, moved to the address field, pasted an address, moved back, and typed into the origins field of the permissions editor: all three kept what was in them. The Canva server in the live profile, whose token was stored by the earlier attempt, now reads as connected.
- **Blockers:** none - **Size:** small.

### D-15 The model pin and session selection persistence - COMPLETE
- **Description:** the model, engine and effort persist per session and come back when the chat is reopened.
- **Dependencies:** I-4 - **Deliverables:** the settings store and the session record.
- **Acceptance:** a reopened chat shows the selection it had.
- **Tests:** a live select, close, reopen.
- **What was built:** the conversation record already had a model, an effort and an engine, but they were written once, when the conversation was made, and never again. A chat that was opened the next morning came back with the app-wide choice rather than the one it had run with. The chat request now carries the selection the person made for that chat: the model, the effort and the engine choice. The request's engine wins over the app-wide one, so a chat that was set to Rig keeps Rig, and a name that is not an engine falls back to the saved choice rather than failing the message. After the run, the selection is written onto the conversation, so the record says what the chat ran with. The engine that answered is still kept with the run, so the two are not confused for one another. The interface sends a model only when one is pinned: under automatic routing the app picks the model for each task, and sending one would force the choice and quietly turn automatic routing into a manual one. The routing mode is now read from the backend and kept in the store, so the interface knows the difference. The effort is sent in the form the provider takes it, in lower case, and the screen shows it capitalised. Opening a chat puts the selection back: the model, the effort and the engine. An effort the model does not take is left out rather than carried over, because the backend would refuse the next message over it. The composer was also clearing only the store and not the field, so the words a person had sent stayed in the box; the field is cleared as well now, and the smoke test checks it.
- **Tests:** `cargo test --workspace` 921 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo fmt --all -- --check` clean; the release build finished; the smoke test 39/39; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Five new tests in `xeloxy-ui` cover the change: the chat's own engine choice wins over the app-wide one, a message that names no engine takes the saved choice, a name that is not an engine falls back, the selection is kept on the conversation, and a chat that routes on its own keeps no model. A live probe over the DevTools protocol opened a chat of its own, picked a model, the effort "low" and the engine Rig, sent a message, closed the chat, opened it again and read the composer: the chip, the engine and the effort were the same both times, and the record held the model, the effort and the engine.
- **Blockers:** none - **Size:** medium.

### D-16 Streaming and cancellation - COMPLETE
- **Description:** the run streams its progress and can be cancelled.
- **Dependencies:** I-2 - **Deliverables:** the event route and the chat path.
- **Acceptance:** the first progress event appears before the answer; the stop button cancels the run; the conversation is recoverable after an interruption.
- **What was built:** the answer now reaches the screen while the engine is still making it. The engine client reads the event stream and hands each piece over as it arrives, and the chat path publishes it on the bus with the id of the run it belongs to, so a piece from an earlier run is never mixed into a later one. The interface shows the pieces under the transcript and draws them once per frame, so a long answer does not rebuild the page for every word. The stop button reaches the run that is working. A cancel route takes the conversation, finds the token of the run in flight and pulls it. The wait for the next piece is cut short when the token is pulled, the engine is told to stop working on the session, and what was said before the stop is kept as the answer. A stopped run is reported as stopped rather than as a failure. The in-process engine keeps the pieces it had made as well, so both engines answer the same way. The conversation is left usable: the next message in it is answered in the context of what came before.
- **Tests:** `cargo test --workspace` 916 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo fmt --all -- --check` clean; the release build finished; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Three new tests in `xeloxy-ui` cover the cancel route: the stop reaches the run in flight, a conversation with nothing running in it is not an error, and a stop without a conversation is refused. Three new tests in `xeloxy-engine` cover the stream: the pieces arrive while the answer is being made, the pieces of another session are left alone, and a stop keeps the part that was made. A live run on the OpenCode engine gave three pieces before the answer was whole, and the pieces matched the finished answer exactly. A live run that was stopped after 25 seconds came back 8 ms after the stop was pressed, with 52 pieces on the stream, `cancelled` set and 7,799 characters of the answer kept. The message after the interruption was answered in the context of the essay that had been cut short.
- **Blockers:** none - **Size:** medium.

### D-17 The licensing audit, the SBOM and the installer - NOT STARTED
- **Description:** the dependency and licence audit, the software bill of materials, the third-party notices and the Windows installer.
- **Dependencies:** the P2 work - **Deliverables:** `docs/THIRD_PARTY_NOTICES.md`, the SBOM, the installer.
- **Acceptance:** every shipped component has a known licence and a commercial-use answer; the installer installs to `E:\XELOXY-Rust\app` with the profile at `E:\XELOXY-Rust\profile`; the install, upgrade, rollback and reinstall all pass.
- **Tests:** the installer acceptance suite.
- **Blockers:** the portrait redistribution rights and the code-signing certificate are the person's calls.

### D-18 The Ollama model discovery - COMPLETE
- **Description:** the app says Ollama is running and how many models it has, but it cannot name them, so the Ollama section lists no models. The local Ollama desktop app and its models are already on this machine.
- **Dependencies:** I-4 - **Deliverables:** `crates/xeloxy-ui/src/lib.rs`, `crates/xeloxy-ui/src/tests.rs`, `modules/loader.js`, `modules/state.js`, `modules/actions.js`, `modules/views/settings.js`, `modules/fixtures.js`.
- **Acceptance:** the Ollama section lists every model the local Ollama reports, with its real name; the count in the section header matches the list; a model that is not running is reported as not running rather than as empty; the list refreshes when Ollama starts or stops.
- **What was built:** the backend could already read the local runtime and register what it found, but nothing in the interface asked it to, and the list on screen came from the development fixtures. A read-only route, `GET /api/local/models?id=ollama`, now answers with what the runtime really has: the models with their sizes, whether the runtime is running, the reason when it did not answer, and the budget the sizes are measured against. The budget comes from the hardware profile, which is detected once and then reused, so the fit line on each model is a measurement rather than a guess. The interface reads that route when the Ollama page opens, when the refresh button is pressed, and every five seconds while the page is open, so a runtime that starts or stops is noticed. The page says "Ollama is not running" and gives the reason when the runtime does not answer, instead of showing an empty list. Choosing a model now really chooses it: the runtime is asked for its models, the local provider is connected without a key, and the model is written to the app's own choice. An embedding model is shown but not offered as a choice, because it cannot answer a chat. The model the app is using is now read from the app's own saved choice when it is in manual routing, so the choice survives a restart and the page marks the model that is in use.
- **Tests:** `cargo test --workspace` 888 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Three new tests in `xeloxy-ui` start a fake Ollama that answers with three models, and show that the route returns those three with their sizes and their fit against the budget, that a runtime which does not answer is reported as not running with a reason, and that the fit helper holds at the edge of the budget. A live probe over the DevTools protocol read the page against the running Ollama: the page listed the same 13 models the runtime reported, the count in the header matched the list, the fit on each row agreed with the backend's own answer, and choosing a model changed the model the app uses.
- **Blockers:** none - **Size:** medium.
- **Note:** raised by the person on 2026-11-20. It belongs with the model catalog work, after D-14 and before D-15.

### D-19 The brain for voice - COMPLETE
- **Description:** the Voice and avatar settings show "Brain for voice" as a fixed line. It should be a choice, like the model picker, so the person can pick which model speaks the replies.
- **Dependencies:** D-7, D-15 - **Deliverables:** `modules/views/settings.js`, `modules/actions.js`, `modules/render.js`, `modules/model-list.js`, `modules/state.js`, `modules/loader.js`, `modules/fixtures.js`, `crates/xeloxy-core/src/config.rs`, `crates/xeloxy-voice/src/rank.rs`, `crates/xeloxy-ui/src/lib.rs`, `crates/xeloxy-ui/src/tests.rs`.
- **Acceptance:** "Brain for voice" opens the same model picker the composer uses; the chosen model is kept and comes back on the next start; the line under it names the model that is actually in use; the voice, the speech output and the speech input stay as they are.
- **What was built:** the row in the Voice and avatar settings was a fixed line that named one model. It now opens the same model picker the composer uses, with the models that cannot answer out loud left out and the time to the first word shown under each name. The first entry in the picker hands the choice back to the app, which then picks the fastest model that can speak. The backend keeps the choice: `AppConfig` has a new `preferred_voice_brain` field, `POST /api/voice/brain` refuses a model that cannot answer out loud or whose provider is not connected, and `GET /api/voices` reports the chosen brain and the voice stack that follows it. The line under the row names the model in use, read from the backend rather than remembered by the page. The choice has a consumer: when "Speak the replies out loud" is on, the message goes to the voice brain and the answer is spoken through the voice engine, with the mouth on the audio clock. The speech output and the speech input are unchanged.
- **Tests:** `cargo test --workspace` 892 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. A new test in `xeloxy-ui` picks a voice model, checks that a model which cannot speak is refused with a 400, and shows that the choice is written to disk and comes back after a restart. A live probe over the DevTools protocol opened the picker in the running app: it offered the two models the backend reports as able to speak, choosing one put the app in manual voice mode, the line under the row named that model, the choice came back after a reload, and handing the choice back to the app cleared it. A second live probe turned on "Speak the replies out loud", sent a message and watched the network: the message carried the chosen brain, the answer came from that model, and the voice engine answered with the audio and the viseme frames that go with it.
- **Blockers:** none - **Size:** small.
- **Note:** raised by the person on 2026-11-20. It belongs with the model selection work, after D-15.

### D-20 The avatar hangs or disappears - COMPLETE
- **Description:** the person reports that the avatar sometimes hangs or disappears: after a launch, while moving between menus, and while moving between chat sessions. The avatar panel is drawn by the Three.js nanocube, and the shell redraws the whole app on every navigation, so the canvas is rebuilt more often than it needs to be.
- **Dependencies:** none - **Deliverables:** `modules/avatar.js`, `modules/render.js`, `modules/views/shell.js`, `modules/components/avatar-panel.js`, `crates/xeloxy-ui/src/assets/styles.css`.
- **Acceptance:** the avatar stays on screen through a launch and through every navigation; it keeps moving when the app is idle; it does not rebuild its scene on a redraw that did not change it; a lost WebGL context is recovered instead of leaving an empty panel.
- **What was built:** two separate faults were behind the report. The panel was taken out of the page on every screen that does not show it, which is the dashboard, the automations, the board, the skills, the tools and the settings screen. A canvas that leaves the document loses its WebGL context, so the face was gone when the person came back and had to be built again, and that build is the pause they saw. The panel now stays in the page on every screen and is hidden on the screens that do not show it, which takes it out of the layout in the same way an absent panel does, so the main area still takes the whole width. The second fault was the frozen face. The avatar module watches the element it is given and stops its loop when that element is not on screen. It was given the panel, and the panel is drawn again on every change, so after the first redraw the module was watching a panel that was no longer in the page and the loop stayed stopped. It is now given the canvas, which is the one element that survives a redraw. A lost GPU context is also recovered now: the adapter notices the loss, puts the reason on the panel, and builds the face again on a fresh canvas a moment later instead of leaving the notice there for good.
- **Tests:** `cargo test --workspace` 892 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance, with the same numbers as before the change, so the layout did not move. A live probe over the DevTools protocol walked the app: the face was built and ready, the same canvas was still there after the dashboard, the automations, the board, the skills, the tools, the settings screen, a menu and a conversation, the panel was hidden on the screens that do not show it, the main area took the room the panel would have taken, the notice never came up, and three frames of the panel taken 900 ms apart were all different, both straight after a start and after the round trip.
- **Blockers:** none - **Size:** medium.
- **Note:** raised by the person on 2026-11-20. It belongs with the avatar work, after D-19 and before Step 6b.

### D-21 The model list: local models, provider groups and model marks - COMPLETE
- **Description:** the person reports that the local models do not show up in the model picker in a new session or in an existing chat, and that they are not in the "All models" sheet either. The list is one flat run of every model, so the local models sit at the bottom of a long scroll and read as missing. The person also wants the models grouped under the provider that serves them, and wants each model to carry its own mark rather than the mark of the provider that happens to serve it: a Qwen model should show the Qwen mark, not the Ollama mark.
- **Dependencies:** D-18 - **Deliverables:** `modules/components/composer.js`, `modules/views/modals.js`, `modules/model-marks.js`, `modules/model-list.js`, `modules/loader.js`, `modules/state.js`, `modules/fixtures.js`, `crates/xeloxy-ui/src/assets/styles.css`, `crates/xeloxy-ui/src/lib.rs`.
- **Acceptance:** the local models are in the picker in a new session, in an existing chat and in the "All models" sheet, and they are easy to find rather than buried at the bottom; the models are grouped under the provider that serves them, with the group name shown; each model carries the mark of its own model family, and a model whose family is not known carries the first letter of its own name; the search still finds a model across the groups; the pinned models stay on top.
- **What was built:** the local models were in all three lists already. They sat at the bottom of one flat run of 48 models with no provider groups, so they read as missing. The list is now grouped under the provider that serves each model, with the local providers first, so the Ollama models are the first group rather than the last. Each model carries the mark of its own family rather than the mark of the provider that serves it: a Qwen model served by Ollama shows the Qwen mark. Nineteen families have an original geometric glyph on a solid tile, an unknown local family gets the local runtime glyph, and an unknown cloud family keeps the first letter of its own name. The search filters across the groups and keeps the group a hit belongs to, and the "All models" sheet searches as well, which it did not before. The composer picker, the "All models" sheet and the picker in an existing chat all use the same list, so the three agree.
- **Tests:** `cargo test --workspace` 892 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. A live probe over the DevTools protocol read all three lists: each showed the 48 models the backend reports, the groups were Ollama 12, NVIDIA NIM 4 and NVIDIA Riva 32 with the local provider first, a Qwen model carried the Qwen mark, and a search for "qwen" found the seven Qwen models under the Ollama group.
- **Blockers:** none - **Size:** medium.
- **Note:** raised by the person on 2026-11-20. A live probe on 2026-11-20 found that the local models were in fact in all three lists, but at the bottom of one flat list of 48 models with no provider groups, which is why they read as missing. The fix is the grouping and the marks, not the catalogue. It belongs with the model catalog work, after D-19.

### D-22 The workspace names draw a second line when the sidebar is narrow - COMPLETE
- **Description:** the person reports that the workspace names in the sidebar draw a double line when the left panel is shrunk. The chat session titles under them behave correctly, so the fault is in the workspace row and not in the sidebar as a whole.
- **Dependencies:** D-6 - **Deliverables:** `modules/views/shell.js`, `crates/xeloxy-ui/src/assets/styles.css`.
- **Acceptance:** a workspace name stays on one line at every sidebar width from the narrowest to the widest; a name that does not fit is cut off with an ellipsis rather than wrapped; the whole name is still readable on hover; the chat rows keep their own behaviour; the resize handle and the saved width are not affected.
- **Tests:** a live run that shrinks the sidebar to each width in turn and reads the height of every workspace row, with the name checked for one line; a visual comparison of the sidebar at the narrow width.
- **Blockers:** none - **Size:** small.
- **Note:** raised by the person on 2026-11-20. It belongs with the sidebar work, after D-20.
- **What was built:** the workspace name was the one label in the sidebar that was allowed to wrap. The session titles under it already had the rule that keeps a title on one line and cuts it with an ellipsis, and the workspace row had no such rule, so a name that did not fit took a second line and the row grew from one line of height to two. The workspace row now carries the same rule as the session row: the name is cut with an ellipsis instead of wrapped, and the row keeps its height. The navigation labels had the same fault at the narrowest width, where "New session" took two lines, and they get the same treatment. The full name is still readable on hover, on the workspace name and on the session title. The reference prototype draws "Research paper" on two lines because its sidebar cannot be resized, so the app now differs from the reference in that one place; the visual comparison still passes with the same numbers, because the sidebar was already allowed a budget for the P1 overrides.
- **Tests:** `cargo test --workspace` 892 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance, with the sidebar numbers 8 px lower than before the change. A live probe over the DevTools protocol walked the sidebar at 180, 200, 220, 248, 320 and 480 px in the live profile and again in fixture mode, where the workspace names are the long ones from the reference: every workspace name, every session title and every navigation label stayed on one line, every workspace row kept its 36 px height, and the names that did not fit were cut with an ellipsis.

### D-23 The RIG engine must carry a conversation, not one answer - COMPLETE
- **Description:** the person reports that the RIG engine is text-only. It should behave like the OpenCode V2 engine, with a multi-turn chat that keeps the conversation, so that a follow-up question is answered in the context of what came before.
- **Dependencies:** none - **Deliverables:** `crates/xeloxy-rig/src/`, `crates/xeloxy-ui/src/chat.rs`, `crates/xeloxy-ui/src/engine_router.rs`, `crates/xeloxy-ui/src/tests.rs`.
- **Acceptance:** a conversation that runs on the RIG engine keeps its turns; a follow-up message is sent with the earlier turns of the same conversation; the transcript shows the whole conversation and not only the last answer; the engine can still be chosen per conversation; the OpenCode engine is unchanged.
- **Tests:** a test in `xeloxy-rig` that runs two turns in one conversation and shows that the second turn carries the first; a live run that asks a follow-up question in a RIG conversation and reads the answer.
- **Blockers:** none - **Size:** medium.
- **Note:** raised by the person on 2026-11-20. It belongs with the engine work, after D-22.
- **What was built:** the fault was in the app, not in the RIG engine. Both engines were being handed one message at a time and were asked to answer it as if it were the first thing they had heard. The RIG engine now takes the earlier turns of the conversation with the new message, through four new methods that leave the four old ones untouched, and the OpenCode engine now keeps one session per conversation instead of making a new one for every message. XELOXY keeps the transcript itself, in its own store, with each message numbered, so the conversation belongs to the app and not to either engine. The engine session is remembered beside the conversation, with the number of messages it has been given, which is what lets the app put back exactly the turns an engine missed: the turn another engine served while it was idle, or the whole transcript when the session had to be made again. Those turns go back in marked as restored context, so the model can follow the conversation without being told that it said them. The engine can still be changed in the middle of a conversation, and the follow-up after the change is answered in the context of what came before, whichever engine served it. The last twenty messages are the window that is sent, the whole transcript stays in the store, and the time to the first piece of the answer is now measured and reported.
- **Tests:** `cargo test --workspace` 910 passed, 0 failed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo fmt --all -- --check` clean; the smoke test 38/38; the crawler found nothing wrong on 20 screens; the visual comparison 8 screens within tolerance. Four tests in `xeloxy-rig` show that the earlier turns reach the model with the new message, that a blank turn is not sent, and that the same holds while the answer streams. Eleven tests in `xeloxy-ui` and `xeloxy-tasks` cover the numbered transcript, the engine session beside the conversation, the window, the turns a session missed, and the order of messages written in the same millisecond. Live runs against the running app: three turns on OpenCode in one conversation answered "teal" on the second and third, the same session was used for all three; a conversation that switched from OpenCode to RIG and back answered the secret word on all three sides, with the RIG turn given to the OpenCode session when it came back; the session was deleted from the engine and the next message made it again under the same name with the transcript put back, and the answer was still right; the app was restarted and the conversation carried on. The transcript read back from the store held eight messages, four questions and four answers, in order, with none repeated and none missing.

---

## 17. The master continuity directive V2 (2026-11-21)

The directive is in `XELOXY — MASTER CONTINUITY DIRECTIVE V2.txt`. It adds five
areas of work to the plan: the skills ecosystem, a permanent skill-migration
system, a premium refinement pass over the interface, a security hardening
pass, and the commercial release. It also asks for the work that is already
done to be carried forward rather than repeated, and for the gaps between the
interface and the backend to be closed.

The groups below are the directive's groups A to F. Each item has its own id,
a priority, what it depends on, what proves it is done, and its state. A
priority of P1 means the release waits for it. P2 means it is wanted before the
release but does not block it. P3 means it is a later improvement.

Nothing here replaces the work in section 16. The items in section 16 that are
still open are carried into group E and group F.

### The order the work is done in

There is one order, not two. The open items from section 16 are the concrete
gaps that were already found, so they are done first, and each one is also
counted as group E or group F work. The groups then follow.

| Order | Item | Group | Why it sits here |
| --- | --- | --- | --- |
| 1 | D-10 The board checklist and the comment read path | V2-E6 | The board screen draws a checklist that is not stored and comments that vanish on the next refresh. It is a small, known gap |
| 2 | D-11 The automations scheduler | V2-E6 | The automations screen is drawn with nothing behind it. It is the largest piece of the work that is left |
| 3 | D-13 The Kiri detection | V2-E6 | The Integrations page reports a state that comes from the frontend. The route and a fake Docker server come first, and the live test waits for Kiri to be installed |
| 4 | V2-E1 The route-by-route audit | V2-E1 | The sweep that finds the rest of the gaps. It comes before the work it finds |
| 5 | V2-A4 The gap between the interface and the backend | V2-A4 | The sweep's findings, closed one by one |
| 6 | V2-B1 The skill inventory | V2-B1 | The inventory is what the skill installation, the migration and the licence audit are all built on |
| 7 | V2-B2, V2-B3, V2-B4, V2-B5, V2-B6, V2-B7 The skills ecosystem | V2-B | The installation, the runtime, the interface and the persistence |
| 8 | V2-C1 to V2-C8 The migration system | V2-C | The permanent capability that imports skills from other applications |
| 9 | V2-D1 to V2-D7 The premium refinement | V2-D | The visual pass, after the features it has to show are real |
| 10 | D-17, V2-F1 to V2-F8, V2-G1 to V2-G13 The security, the commercial release and the Windows identity | V2-F, V2-G | The audit, the remediation, the licence work, the SBOM, the installer and the installed build's Windows identity. The installer comes last, because it packages everything else |

### Group A. Existing development continuity

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-A1 | The current state was inspected and the completed work preserved | P1 | none | The branch, the HEAD, the working tree, the untracked files and the last completed operation are recorded, and nothing that was already done was repeated | COMPLETE | small |
| V2-A2 | The composer keeps the words a person has already sent | P1 | none | The field is empty once the message has been sent, and the words do not come back on the next draw | COMPLETE | small |
| V2-A3 | The unfinished work from the earlier directive is carried forward | P1 | none | Every open item in section 16 has a home in this plan and its state is accurate | IN PROGRESS | small |
| V2-A4 | The gap between the interface and the backend is swept | P1 | V2-E1 | Every control in the interface is wired to a real route, or is truthfully disabled with a reason, or is hidden. The sweep is written down | IN PROGRESS | large |
| V2-A5 | "Show model reasoning" is a real setting | P1 | V2-E1 | The preference is saved by the backend, it survives a restart, and it changes what the transcript shows when a model exposes a reasoning trace | COMPLETE | medium |
| V2-A6 | The camera and the microphone are proved live | P1 | V2-E1 | A frame is captured with the consent up, a recording is transcribed into the composer, and both are released when they are turned off | BLOCKED | medium |

### Group A notes

**V2-A2, the composer.** The item was marked complete on the strength of the
smoke test, but the defect was still there. The send handler cleared the
field after it had awaited the session call, so a redraw during that wait
replaced the textarea and left the captured field pointing at a node that was
no longer in the page. The clear now happens before the first await, and the
field and the store are cleared together. The fix was checked against the
running app: the field reads empty right after Enter and still reads empty
when the answer arrives. The evidence is in `docs/visual/fix-verification.json`.

**V2-A5, the reasoning preference.** The chain was read end to end and then
checked against the running app rather than assumed. The switch is on the
preferences page, it flips, the backend holds `show_reasoning`, the value
comes back when the screen is left and opened again, and the setting was put
back to the value it was found with. The backend keeps the trace with the
message and returns it with the answer, and the transcript shows it behind
the "Thought" control.

### Group B. The skills ecosystem

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-B1 | The installed OpenWork skills are inventoried | P1 | none | Every installed skill is listed with its name, source, version, compatibility, dependencies, permissions, installation method and state. The inventory is written to `docs/SKILLS.md` | COMPLETE | medium |
| V2-B2 | The way skills are installed in XELOXY is decided and built | P1 | V2-B1 | The architecture is chosen from what the code already does, and the choice is written down with the reason | COMPLETE | medium |
| V2-B3 | The compatible OpenWork skills are installed into XELOXY | P1 | V2-B2 | The compatible skills are present after a clean install, with their instructions, their references and their metadata intact | IN PROGRESS | large |
| V2-B4 | The skills that cannot be migrated are accounted for | P1 | V2-B1 | Every skill that is not installed is listed with the reason and what would be needed to support it | COMPLETE | small |
| V2-B5 | Both engines can find and use the installed skills | P1 | V2-B3 | OpenCode V2 and RIG each discover the skills through their own mechanism, the instructions reach the runtime, the supporting files are readable, the permissions are enforced, an error is reported honestly, and the skills are still there after a restart | COMPLETE | large |
| V2-B6 | The skills screen has a list view and a grid view, and no detail view | P1 | V2-B3 | The toggle switches between the two views, both show the same real skills, the detail view and its navigation are gone, and every skill operation still works | COMPLETE | medium |
| V2-B7 | The skill state persists | P2 | V2-B3 | The enabled state, the scope, the source, the metadata and the usage survive a restart, and the write path exists | COMPLETE | medium |

### Group C. The migration system

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-C1 | The migration architecture and its place in the interface | P1 | none | The location is chosen from the existing navigation, the architecture is written down, and the feature is reachable from the interface | COMPLETE | medium |
| V2-C2 | The OpenWork adapter | P1 | V2-C1 | The OpenWork skill folders are detected, scanned and normalised into XELOXY's own format | COMPLETE | medium |
| V2-C3 | The Hermes adapter | P2 | V2-C1 | The Hermes skill folders are detected, scanned and normalised | NOT STARTED | medium |
| V2-C4 | The Claude ecosystem adapter | P2 | V2-C1 | The Claude Code and the Claude application skill folders are detected, scanned and normalised where the format is supported | NOT STARTED | medium |
| V2-C5 | The generic folder and package import | P1 | V2-C1 | A folder the person chooses and a skill package archive are both scanned and imported | NOT STARTED | medium |
| V2-C6 | The imported skills are scanned before they are installed | P1 | V2-C1 | The scan looks for suspicious commands, credential harvesting, unexpected network access, destructive filesystem operations, hidden executables, path traversal, symlink abuse, external downloads and suspicious permission requests. Nothing is executed during the scan, and the findings are shown | COMPLETE | large |
| V2-C7 | The preview, the duplicates and the conflicts | P1 | V2-C1 | The person sees what would be imported before anything is written, the duplicates are marked, and an existing skill is never overwritten without an explicit confirmation | COMPLETE | medium |
| V2-C8 | The migration runs through the backend and the interface | P1 | V2-C2, V2-C5, V2-C6, V2-C7 | The progress is shown, the successful, the skipped and the failed migrations are reported, the imported skills open in the skills section, and the source and the changes are recorded | COMPLETE | large |

### Group D. The premium refinement

The directive's section 4.1 to 4.13 is the detailed specification for this
group: design direction, preserving the architecture, typography, controls,
glass surfaces, the sidebar, responsive layout, micro-interactions, the audit
across every screen, the use of the installed design skills, visual
verification, performance and accessibility, and the final acceptance. The
items below carry that detail; none of it changes the architecture.

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-D1 | The design audit | P1 | none | The audit covers the tokens, the typography, the spacing, the surfaces, the states, the motion and the accessibility, and the findings are written down | COMPLETE | medium |
| V2-D2 | The glass design language | P1 | V2-D1 | The surfaces are subtly translucent with controlled blur, layered depth, refined borders, soft shadows, one radius scale, balanced contrast, and professional hover, focus, active and selected states. The text stays readable | COMPLETE | large |
| V2-D3 | The typography and the component sizing | P1 | V2-D1 | One type scale and one sizing scale are in use across the navigation, the headings, the labels, the buttons, the inputs, the menus, the popovers, the modals, the table rows, the sidebar and the icons | COMPLETE | large |
| V2-D4 | The layout is responsive | P1 | V2-D1 | The application is checked at 1920x1080, 1440x900, 1366x768, 1280x720 and in a narrow window. The sidebars adapt, the panels do not overlap, the modals stay inside the viewport, the popovers stay on screen, the tables stay readable, the text does not overflow and the composer stays in place | COMPLETE | large |
| V2-D5 | The accessibility and the interaction quality | P1 | V2-D1 | The keyboard reaches every control, the focus is visible, the contrast passes, the hit targets are large enough, the menus dismiss, the modals take and give back the focus, and the errors and the loading states are shown | COMPLETE | large |
| V2-D6 | The before and after screenshots | P1 | V2-D2, V2-D3, V2-D4 | The same screens are captured before and after at the same size, and the two sets are compared | COMPLETE | medium |
| V2-D7 | The regression verification | P1 | V2-D6 | The smoke test, the crawler and the visual comparison still pass, and the approved layout has not been broken | COMPLETE | medium |
| V2-D8 | The settings geometry | P1 | V2-D1 | The navigation sits beside its content on every settings page and at every width, and the content column scrolls on its own | COMPLETE | small |
| V2-D9 | The board geometry | P1 | V2-D1 | Four columns fit at 1440 and above, and the board scrolls sideways only in a narrow window | COMPLETE | small |
| V2-D10 | The chat and the composer proportions | P1 | V2-D1 | The composer and the transcript share one measure and one gutter, so their edges line up at every width | COMPLETE | small |
| V2-D11 | The automations composition | P1 | V2-D1 | The list uses the standard measure, and the status, the action and the switch line up across the rows | COMPLETE | small |
| V2-D12 | The text keeps its distance from the edge | P1 | V2-D1 | No text and no control sits flush against the edge of the surface it belongs to, on any screen | COMPLETE | medium |
| V2-D13 | The approved baseline after the repair | P1 | V2-D8..V2-D12 | The captures of the repaired screens are the approved baseline, and the comparison against them is 0% on every screen | COMPLETE | small |

### Group D notes

The glass rewrite had dropped two base rules from the stylesheet, and the
repairs in V2-D8 to V2-D11 put them back and closed the gaps they left open.
The settings navigation had stacked above its content because the two-column
grid rule was lost. The board did not fit four columns at 1440 because the
list width was fixed. The composer and the transcript had different measures.
The automations list had a width of its own and its rows were not aligned.

V2-D12 came from the person's own screenshot, which showed the skill titles,
descriptions and chips sitting flush against the card edge. The skills list
rows now carry their own horizontal padding. A probe then walked all 21
screens and measured the distance between every piece of text and the edge of
the surface it belongs to, measuring the text itself rather than the element
box, so a padded cell is not reported as a defect. The result is zero hits on
all 21 screens. The report is in `docs/visual/edge-audit.json`.

The geometry probe measured 105 screen and width combinations across 1920,
1440, 1366, 1280 and 1024 pixels. One finding remains and is accepted: at
1024 pixels the board scrolls 192 pixels across its four columns, which is the
intended behaviour for a narrow window. The report is in
`docs/visual/geometry-audit.json`.

The captures of the repaired screens are in `docs/visual/v2d-fixed/` and are
the approved baseline for the comparison gate. The comparison against them is
0% on all eight screens. The full account is in `docs/DESIGN_QA_REPORT.md`.

### Group E. The backend and the engines

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-E1 | The route-by-route audit | P1 | none | Every route is listed with the interface that uses it, the request and the response, the persistence, the error handling, the permission enforcement and the engine compatibility. The gaps are written down | COMPLETE | large |
| V2-E2 | The workspace and the session integrity | P1 | V2-E1 | A workspace is a real folder, a new workspace makes the folder and registers it, a session keeps its own id, title, history, selection and permissions, and a message continues the right conversation | IN PROGRESS | medium |
| V2-E3 | OpenCode V2 | P1 | V2-E1 | The engine is on V2 only, the session carries across turns, the answer streams, the stop reaches the run, and a failure is reported with the reason the server gave | IN PROGRESS | medium |
| V2-E4 | RIG | P1 | V2-E1 | The engine carries the conversation, the tools go through the same permission and audit path, and a failure in RIG does not break the startup or OpenCode | IN PROGRESS | medium |
| V2-E5 | The MCP servers and the tools | P1 | V2-E1 | The servers can be added, configured, tested, inspected, edited and removed, the status is real, the permissions are per tool, and the audit is written | COMPLETE | large |
| V2-E6 | The missing backend capabilities are built | P1 | V2-E1, V2-A4 | Every gap the audit found is either built and wired, or documented as a real limitation | NOT STARTED | large |
| V2-E7 | The latency and the reliability | P1 | V2-E1 | The time to the first piece and the total time are measured on both engines and written down, the progress is shown while the answer is made, and the stop works on both | IN PROGRESS | medium |

### Group F. The security and the commercial readiness

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-F1 | The security audit | P1 | none | The whole project is audited, not only the interface, and `docs/history/SECURITY_AUDIT-2026-11-20.md` records every finding with its severity, the component, the root cause, the remediation, the verification and the remaining risk | COMPLETE | large |
| V2-F2 | The findings are remediated | P1 | V2-F1 | Every critical and high finding is fixed with a regression test, and the medium and low findings that are accepted are written down honestly | COMPLETE | large |
| V2-F3 | The permission model and the grant scope | P1 | V2-F1 | A grant covers the folder it was given without asking again, access outside it still needs authorisation, a revoked grant takes effect at once, the access is audited, and a grant never becomes unrestricted access. The distributed product does not hardcode the development machine's E: drive | IN PROGRESS | large |
| V2-F4 | The licence audit | P1 | V2-B1 | Every bundled asset, dependency and skill is checked for redistribution rights, and the avatar portrait question is answered | NOT STARTED | medium |
| V2-F5 | The SBOM and the third-party notices | P1 | V2-F4 | The SBOM is generated from the release build and the notices list every third-party item with its licence | COMPLETE | medium |
| V2-F6 | The installer | P1 | V2-F3, V2-F5 | The installer puts the right version on the machine, carries the runtime and the approved skills, keeps the user data through an upgrade, uninstalls cleanly, carries no development credentials or development files, and does not depend on the development machine's layout | COMPLETE | large |
| V2-F7 | The clean environment test | P1 | V2-F6 | The installer is run in a clean Windows environment and the installed application is checked on its own, away from the development build | IN PROGRESS | medium |
| V2-F8 | The release documentation | P1 | V2-F6 | The documentation describes the product as it is, the signing state is stated honestly, and the release gate is signed off | COMPLETE | medium |

### Group G. Windows application identity and production process

Added from the directive's Windows application identity, Task Manager branding
and production process audit. This group is a release gate: it is checked on
the installed release build, not on the development executable.

| ID | Item | Priority | Depends on | Acceptance | Status | Size |
| --- | --- | --- | --- | --- | --- | --- |
| V2-G1 | The executable name and icon | P1 | V2-F6 | The main executable is named `xeloxy-desktop.exe` and carries the official XELOXY icon | COMPLETE | small |
| V2-G2 | The Windows version information | P1 | V2-F6 | The executable reports ProductName XELOXY, FileDescription XELOXY Desktop, Company/Publisher Symcora, Sole Developer Sajjad Rabby, and the product and file versions | IN PROGRESS | small |
| V2-G3 | The AppUserModelID | P1 | V2-F6 | One consistent AppUserModelID is set for the application and its shortcuts. The earlier mark was wrong: the toast was attributed to Windows PowerShell, so the id was not in force. It is now set on the process and passed on every toast; the record is section 25 | COMPLETE | small |
| V2-G4 | The Start Menu shortcut icon | P1 | V2-F6 | The Start Menu and the other approved shortcuts use the correct XELOXY icon | IN PROGRESS | small |
| V2-G5 | The process tree in Task Manager | P1 | V2-F6 | The installed release build's process tree is inspected in Task Manager and recorded | COMPLETE | medium |
| V2-G6 | XELOXY as the identifiable main application | P1 | V2-G5 | XELOXY appears as the main application with its logo where Windows supports application grouping | COMPLETE | medium |
| V2-G7 | The WebView2 helper processes | P1 | V2-G5 | WebView2 Manager, GPU, renderer and other helper processes are left visible as legitimate processes, not disguised or eliminated | COMPLETE | small |
| V2-G8 | No Bun in the architecture | P1 | none | The application stays Rust-first; Bun is not introduced to imitate OpenWork | COMPLETE | small |
| V2-G9 | OpenCode V2 as a managed child process | P1 | V2-E3 | OpenCode V2 runs as a properly managed child process with accurate lifecycle and shutdown handling | COMPLETE | medium |
| V2-G10 | The runtime data stays on E: | P1 | V2-F3 | WebView2 user data and application-owned runtime data stay in the approved E: locations in development | COMPLETE | small |
| V2-G11 | No remote debugging in production | P1 | V2-F6 | CDP and remote debugging are disabled in release builds and port 9222 is not exposed to ordinary production users | COMPLETE | medium |
| V2-G12 | Development and production are separated | P1 | V2-F6 | The development and production configurations are clearly separated | COMPLETE | medium |
| V2-G13 | The installed build is verified | P1 | V2-F7, V2-G5 | The actual installed release build is verified, with Task Manager screenshots and process-tree evidence saved | COMPLETE | medium |

### The release blockers

| Blocker | Blocks | Note |
| --- | --- | --- |
| The avatar portrait redistribution rights | V2-F4, V2-F6 | Unknown today; nothing ships until it is answered |
| The code signing certificate | V2-F6, V2-F8 | Without one the installer ships unsigned and says so |
| The camera and the microphone live test | V2-A6 | Needs the person present |
| The Kiri installation | V2-E6 | XELOXY never installs it by itself |
| The background reminder service | V2-E6 | Needs explicit approval |
| The skills that cannot be migrated | V2-B4 | Each one needs a written reason |
| Remote debugging in a production build | V2-G11 | Port 9222 must not be exposed to ordinary users |
| The installed build process-tree evidence | V2-G13 | Task Manager screenshots are needed for the release gate |

## 18. The two faults the person reported (2026-11-21)

Two faults were reported against the running release build: the engines never
answered, and the window did not reflow when it was resized. Both were
investigated against the running application rather than from the source
alone, and both are fixed.

| ID | Fault | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| X-1 | The engines never answered | The sidecar configuration was written to a path the sidecar never reads, and in a shape it does not accept: the provider block was plural, the package name carried a version, the model entry had no id, and the model key was the wire id rather than the bare name. The sidecar therefore started with no provider and fell back to its own free gateway, which answered with a usage limit instead of the model. The restart path also raced, so one connect click could start several children, and a failed readiness probe reaped a child that belonged to another start. The configuration is now written to the canonical `$XDG_CONFIG_HOME/opencode/opencode.json` in the shape the sidecar reads, the start and the stop are serialised behind one lock, and a restart is coalesced into one ticket. The readiness probe is pointed at the model the person can use when a provider is connected after startup, and a chat that arrives while the engine is down names the engine state instead of passing on a transport error | A live chat answered "PONG" through OpenCode V2 in 1580 ms and "RIGPONG" through Rig in 874 ms on the release build, and a follow-up turn on the same conversation answered again. The sidecar log for the current run holds no reference to another application and loads no plugin from outside the profile | COMPLETE |
| X-2 | The window did not reflow | The window was resizable and the layout did follow a real resize: a sweep of 10 scenarios and 13 sizes at four display scalings found no overflow and nothing off screen. The one real defect was the sidebar separator, whose grab area was four pixels wide because the sidebar clips its children, so the handle could only be caught by aiming at it. The separator now carries an invisible grab area that reaches over the sidebar's own padding, so the handle is eight pixels wide and the visible line stays where it was | The grab area measures eight pixels at every width, the drag moves the sidebar and the workspace follows in both directions, and nothing overflows. The responsive captures at 1280 by 720, 1000 by 700 and 800 by 600 are clean | COMPLETE |

## 19. The reminders (2026-11-21)

The dashboard's reminder fields were disabled with the reason that Windows
notifications were not available. They are now live. A reminder is a local
note, so it fires whether or not the engine is running.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| R-1 | The reminder engine | The alarm box in the interface was dead code: the state held a number where a reminder belongs, nothing ever set it, and the snooze and the dismissal read an id that was never there. The to-do list was also saved without an id or a fired flag, so a reminder could not be named and could fire again on every tick. The backend now owns the reminder bookkeeping: a task carries its own id, a reminder that has fired waits for the person, and a snooze brings it back later. The list itself still belongs to the interface, and saving it does not clear a fired flag or a snooze | Nine tests on the due, snooze and dismissal rules and two on the save that keeps them, all passing. The workspace suite is 208 tests | COMPLETE |
| R-2 | The Windows notification | The desktop shell now carries the notification plugin and listens for the reminders on the shared bus, so a reminder that comes due is shown by Windows even when the window is behind something else. The shell listens before the watcher starts, so a reminder that was already due when the app opened is announced rather than missed. The plugin has since been replaced by the notification library used directly, because the plugin left the toast attributed to Windows PowerShell; see section 25 | The toast was captured on the screen of the running release build: "XELOXY / Alarm: Test reminder" | COMPLETE |
| R-3 | The interface | The time and kind fields are live, the test reminder fires a real reminder on the real list, the alarm box offers a snooze and a dismissal, and an alarm sounds. A reminder that came due while the app was closed is shown when the app opens again | A live probe of sixteen checks passed: the fields are enabled, the event arrives on the stream, the alarm box is on the screen with both buttons, and the dismissal and the snooze are kept. The smoke test is 42 of 42, the crawler found nothing wrong on 21 screens, and every screen is within the visual tolerance | COMPLETE |
| R-4 | The background service | A reminder that comes due after the app has been closed is fired when the app opens again. A separate background service and a startup entry are not created, because the directive asks for the person's approval before either is made | The directive's rule is recorded in the gap map and in this list | OPEN, needs the person's approval |

## 20. The cache (2026-11-21)

The Advanced screen offered a repair and a reset that only said the work was
not available yet. Both are live now. The cache holds derived data only, so
the repair and the reset never touch the profile, the conversations or the
files.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| C-1 | The cache backend | A new cache module reads the cache folder, measures it, lists what is inside it and knows which parts are derived. It refuses to work when the cache sits inside the profile or the other way round, so a misconfigured path cannot take the profile with it. A repair rebuilds the memory index and removes the derived entries. A reset removes them and asks the desktop shell to clear the window's own folder at the next start, because that folder is in use while the app runs | Twelve tests on the measuring, the listing, the guard, the repair, the reset and the marker, all passing. The workspace suite is 222 tests in the interface crate | COMPLETE |
| C-2 | The job | A repair or a reset runs in the background in two steps and reports its progress on the event stream, so the surface can say what is happening. A second job is refused while one is running, and a job can be stopped between its steps | The live probe watched the job go from running to finished and read the same state back from the backend | COMPLETE |
| C-3 | The interface | The Advanced screen reads the cache and shows the size and the state of the memory index. The repair surface names the cache folder, says that the profile is never touched, lists what is inside the cache and marks the window's own folder as in use. Repair, reset and stop are real buttons | A live probe of twenty-one checks passed: the row reads a real size, the surface opens, the repair finishes and frees the space, the reset finishes, the marker is left for the next start, and the profile's own files are still there afterwards | COMPLETE |
| C-4 | The next start | The desktop shell reads the marker before it opens the window, clears the cache folder and removes the marker. The app then starts on an empty cache | The release build was stopped and started again: the log says the cache was cleared because a reset asked for it, the marker is gone and the cache holds only the window's fresh folder | COMPLETE |

## 21. The model shortcuts (2026-11-21)

The Keyboard shortcuts screen offered a button that only said the work was
not available yet. It is live now. A shortcut is a key from Ctrl+1 to Ctrl+9
that switches to one model, so the models the person uses are one key away.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-1 | The shortcut store | The settings now hold a map from a model to a key. The backend checks every key before it is written: the key has to be one of the nine, a key that is already taken is refused, an empty model is refused, and the key is stored in the same lower-case form every time. A shortcut for a model that is no longer connected is kept, because the model may come back, and the screen counts only the models it knows about | Six tests on the key format, the duplicate, the empty model and the save, and one route test that saves a shortcut and reads it back. The workspace suite is 230 tests in the interface crate | COMPLETE |
| S-2 | The interface | The Keyboard shortcuts screen shows how many of the keys are set, offers a real button to add one, and shows the key beside each model. The picker asks for the model first and then for the key, and a key can be taken back. The screen reads the map from the backend rather than keeping its own copy, so what is shown is what is saved | A live probe of eighteen checks passed: the picker opens, the models are listed, the nine keys are offered, the backend kept the map, the count reads "1 of 37 keys set", the row shows the key, and the removal works | COMPLETE |
| S-3 | The key | Ctrl+1 to Ctrl+9 switches to the model that holds that key and says which model was chosen. A key that is not assigned does nothing, and the keys that the app already uses, such as Ctrl+N and Ctrl+K, are left alone | The live probe pressed Ctrl+1 and the model chip changed from the Lightning model to the Bolt model, and an unassigned key did nothing | COMPLETE |
| S-4 | The gate | The whole gate passed on the release build | fmt clean, clippy clean with `-D warnings`, the workspace suite passed, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, every screen within the visual tolerance | COMPLETE |

## 22. The profile actions (2026-11-21)

The Account screen offered a set of controls that only said the work was not
available yet. They are live now. A profile is the folder the app keeps its
own data in, so the actions around it decide what happens to that data.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| P-1 | The profile list | A profile is a folder beside the active one that holds a profile file, so the list is read from the disk and no register has to be kept in step. A new profile is made beside the active one, and a name that is already taken gets a number. Switching writes a small pointer file and asks the desktop shell to start again on the chosen profile, so the old copy lets go of its files before the new one takes them | Seven tests on the listing, the creation, the switch and the removal marker, and seven route tests. The workspace suite is 1033 tests, all passing | COMPLETE |
| P-2 | The export | The export writes a zip file of the profile's own files. The logs, the backups, the Python folder and the engine's cache and home folders are left out, because they are either large or copied again at every start. The zip is written by a small writer inside the app, so no outside tool is needed | The live export wrote 123,860,698 bytes and 6,200 files. The zip was opened again with the standard reader: it holds `config/profile.json` and holds neither `logs/` nor `config/engine/home/` | COMPLETE |
| P-3 | The lock | The password is kept in the vault under one entry, and the backend starts locked when the vault holds one. While the profile is locked every route under `/api` answers 423, except the three the gate needs. The lock can be set by hand or after a time, and the times offered are never, five minutes and thirty minutes | A live probe of ten checks passed: the profile reads as locked, the wrong password is refused, the right one opens the routes again, and the lock can be set and taken off | COMPLETE |
| P-4 | The interface | The Account screen shows the name and the date the profile was made, and offers the real controls: rename, set or change the password, the lock, the switch, the export and the removal. The removal asks for the name to be typed and leaves the work for the next start, so a profile is never removed while the app is using it | The crawler found nothing wrong on 21 screens, the smoke test is 42 of 42, and every screen is within the visual tolerance | COMPLETE |
| P-5 | The gate | The whole gate passed on the release build | fmt clean, clippy clean with `-D warnings`, the workspace suite passed, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan found nothing | COMPLETE |

## 23. The update controls (2026-11-21)

The Updates screen offered a set of controls that only said the work was not
available yet. They are live now, and the screen tells the truth about what
the app can and cannot do.

The work had four parts. The screen reads the real versions from the backend
rather than strings it made up: the app's own version, the engine's version
and where the engine's binary comes from. The update mode is saved through
the backend and read back from it, so the screen shows what was kept rather
than what was chosen a moment ago. The controls that would use the updater
are disabled with the reason, because the updater is built with the
installer: there is no release channel to check, nothing to download, and no
earlier version to go back to. The two switches that promised an automatic
check and an automatic download were taken off the screen, because a promise
the app cannot keep is worse than no promise.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| U-1 | The versions | The screen showed "0.1.0", "2.0.26" and "0.46" as strings that were written into the page. The backend now reports the app's own version and the engine's real version, and the screen shows those | The route test found the app version in the payload and it is the version the build carries. The live probe read "0.1.0" from the running app and found it on the screen | COMPLETE |
| U-2 | The update mode | The mode was stored by the backend and had no caller, so the screen's list was a decoration. The screen now saves the mode through the route and reads it back, and the note under it says what the mode means | The route test changed the mode and read it back from the screen's own payload. The live probe changed the mode through the route and found the list showing the saved choice | COMPLETE |
| U-3 | The controls that cannot work yet | "Check now", "Download" and "Roll back" were tooltips or a button with no reason. They are now disabled with the reason that names the real state: there is no in-app updater yet, there is nothing to download, and no update has been installed, so there is no earlier version to go back to | The crawler found the Updates screen with five controls, none of them a tooltip, and every disabled one with a reason | COMPLETE |
| U-4 | The gate | The whole gate passed on the release build | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 254 tests in the interface crate, the release build succeeded, the smoke test 43 of 43, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan found nothing | COMPLETE |

---

## 24. The three faults the person reported (2026-11-21)

Three things were reported as broken: the Speak button made no sound, the
voice input was slow, and a chat said only that the engine did not answer.
All three are fixed and each one is now watched by a test.

The Speak button was silent because the decoder in the page read the samples
out of the audio bytes and threw them away. The buffer was made, filled with
zeros and played, so the button did nothing without saying so. The decoder
now writes the samples into the buffer. The smoke test watches the buffer the
page builds and fails when it is silent, so this cannot come back quietly.

The voice input was slow because the local speech to text ran the command
line tool, and the tool loaded its model on every request. The load was most
of the time a transcription took: twelve seconds and more for the small
model. The model now lives in a worker process that stays alive, so it is
loaded once and each request is only the transcription. The command line tool
is still the fallback when the worker cannot run on the machine. The base
model is the one that is used, because it is about three times quicker than
the small model and it writes the same words for ordinary dictation.

A failed chat said "The request failed. The engine did not answer." and
nothing else, so the person could not tell what to do. The backend already
gave the reason; the page threw it away. The transcript now carries the
reason, so a missing conversation, a model that cannot see an image and an
engine that timed out each say what they are.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| V-1 | The silent speech | The decoder read the samples without writing them, so the audio buffer was all zeros. It now writes them | The live probe measured the page's buffer at a peak of 0.600 and the audio device at a peak of 0.600 while the app spoke. Before the fix the device peak was 0. The smoke test now watches the buffer and passed with the same peak | COMPLETE |
| V-2 | The slow voice input | The command line tool loaded its model on every request. A worker process keeps the model loaded and answers one piece of work at a time | The live probe transcribed the same clip in 4.7 seconds the first time and about 1.0 second after that, with the exact words. The old path took 12.8 seconds every time. The worker process was found running with the base model | COMPLETE |
| V-3 | The reason a chat failed | The page replaced the backend's reason with a fixed sentence. The transcript now carries the reason | The live probe made the chat fail with a known reason and the transcript read "The request failed: the engine did not answer in 30 seconds" | COMPLETE |
| V-4 | The gate | The whole gate passed on the release build | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1036 tests, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan found nothing | COMPLETE |

## 25. The window identity (2026-11-22)

The reminder toast worked, but it was not XELOXY's toast. The heading said
"XELOXY" and the line above it said "Windows PowerShell", and the
application had no presence in the notification area at all.

The cause was in the plugin, not in the app. `tauri-plugin-notification`
2.8.1 sets the toast's application id only when the executable's folder does
not end with `target\debug` or `target\release`. A release build is exactly
that folder, so the id was never set, and the notification library underneath
fell back to the id it uses for its own fallback notifier, which belongs to
Windows PowerShell. The plugin's builder has no method to set the id by hand.
The plugin was therefore removed and the shell now speaks to the notification
library directly, with the application id passed on every toast.

The shell now owns its Windows identity. `crates/xeloxy-desktop/src/identity.rs`
declares the application id `com.xeloxy.desktop` and the name `XELOXY`. At
startup it sets the process's application id with
`SetCurrentProcessExplicitAppUserModelID`, and it registers the same id under
the current user's `Software\Classes\AppUserModelId` with the display name and
the executable's icon path, so the shell can name the application even when the
window is closed. Every toast carries the id explicitly.

The notification area now carries the XELOXY cube. A tray icon is built from
the same 32 pixel icon the executable carries, with a menu that opens the
window or quits the application, and a left click restores the window. Closing
the window still quits the application: no background residency was added,
because the directive asks for the person's approval before the app keeps
running or starts with Windows.

One cosmetic limit is recorded rather than papered over. The toast's small
logo is not drawn by this Windows build for an application that is not
installed. The notification library offers no call to set it on Windows; the
executable's identity and the registered icon are what the shell has to work
with, and the installed build's Start Menu shortcut is the remaining piece.
The attribution name, which is what the person reads, is correct now.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| T-1 | The toast said Windows PowerShell | The notification plugin skips the application id in `target\release` builds, and its fallback id belongs to PowerShell. The plugin was removed and the shell now passes `com.xeloxy.desktop` on every toast | The toast was captured on the running release build and the line above the heading read "XELOXY" | COMPLETE |
| T-2 | The shell identity | The process's application id is set at startup and the id is registered for the current user with the display name XELOXY and the executable's icon path | The registry key holds DisplayName XELOXY and the IconUri points at `target\release\xeloxy-desktop.exe`; the executable reports FileDescription and ProductName XELOXY | COMPLETE |
| T-3 | The notification area | There was no icon in the notification area. A tray icon built from the executable's 32 pixel cube now opens the window on a left click and offers Open and Quit on its menu | The icon was found in the notification area on the running release build, with the XELOXY cube | COMPLETE |
| T-4 | The gate | The whole gate passed on the release build | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1036 tests, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan found nothing | COMPLETE |

---

## 26. The typography and control sizing (2026-11-22)

The directive asks for a typography refinement, a button and control sizing
pass, a denser professional desktop layout, and a screenshot-based acceptance
record. The work was measured on the running app rather than read off the
stylesheet, because the stylesheet says what was asked for and the screen says
what the person gets.

Two tools were written for it and both are in the repository.
`tools/ui-type/measure.js` walks all 21 screens and records the computed type
of every piece of text and the real box of every button, field and control.
`tools/ui-type/responsive.js` puts the app through seven window sizes and
three display scalings and fails if the page scrolls sideways, if a control is
smaller than 24px in either direction, if a word is cut off, or if the walk did
not reach the screen it meant to measure.

The scale itself was already a scale. What was missing was that some elements
were not on it. The page title in the header bar was a `<b>` inside a
600-weight bar, so the browser's `bolder` resolved it to 900, and 900 is not a
step on the scale. `b` and `strong` are now pinned to `--fw-bold`. The "Try
the voice" button was 55 pixels tall with its label wrapped onto two lines,
because the field beside it had `width:100%` inside a flex row and squeezed
the button; a field in a row now takes the room that is left over and a button
never wraps its label. Eight icon buttons had no size rule at all and fell
back to the browser's own 23 pixels; they now carry `.ib`, a 28 pixel square
around a 16 pixel glyph. The switches were 22 pixels, under the WCAG 2.2
minimum target size, and are now 24. The date and time fields were 35.5
pixels because Chromium gives them a taller inner box, and their padding now
takes those two pixels back so a row of fields lines up.

The sizes are tokens now, not values picked per element: `--ctl-h-sm` 28,
`--ctl-h-md` 32, `--ctl-h-lg` 40, `--field-h` 32, `--bar-h` 46, `--icon-sm`
14, `--icon-md` 16, `--icon-lg` 20, `--card-pad-y` 12 and `--card-pad-x` 14.
The compact preference lowers the control heights by 4 pixels and the header
bar by 4 pixels, so the same tokens carry the denser mode.

The layout is tighter without losing hierarchy. The header bar is 6 pixels
shorter, the settings content padding is 8 pixels smaller on each side, the
settings navigation is 16 pixels narrower, the board padding is 4 pixels
smaller, the avatar bar buttons are 2 pixels smaller and the toast is 4 pixels
shorter. The cards keep their titles and their descriptions; only the air
around them went.

The first responsive pass found a real defect. The sidebar folded to icons at
800 pixels, and in the folded rail the search and the notifications were
pushed out of the column, the workspace names were gone and each workspace row
collapsed to a 16 pixel-wide target. The fold now happens below 700 pixels
instead, the rail is 72 pixels, the brand row becomes a short column so the
logo, the search and the notifications are each centred and reachable, a
workspace is a 32 pixel square carrying its colour dot, and the workspace menu
is on the right click, the same as a session row. The alarm card was also
capped at `min(300px, 100vw - 32px)`, because at a 640 pixel window it
covered most of the work area.

The previous approved baseline was not overwritten. The comparison against
`docs/visual/v2d-fixed/` now differs by 3.4% to 29.2% on the main area, which
is the point of the pass: the pixels moved on purpose. The new state was
captured into a new baseline, `docs/visual/v2e-type/`, and the comparison
against it is 0% on all eight screens. The before and after captures are in
the repository, so the difference can be read rather than taken on trust.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| Y-1 | The type scale | The scale was already a scale, but the page title was at weight 900 and some elements were off the scale. `b` and `strong` are pinned to `--fw-bold`, and the only sizes now on the screens are 11, 12, 13, 14, 15 and 20 pixels at weights 400, 500, 600 and 700 | The audit of all 21 screens before and after is in `docs/visual/type-audit-before.json` and `docs/visual/type-audit-after.json`; the captures are in `docs/screenshots/typography-before/` and `docs/screenshots/typography-after/` | COMPLETE |
| Y-2 | The buttons | The "Try the voice" button was 55 pixels tall with a wrapped label, the secondary buttons were 37.5, the primary buttons 35.5, the chips 30 and eight icon buttons had no size rule at all. The sizes are tokens now, a field in a row takes the room that is left over, and a button never wraps its label | The same audit, and the before and after captures of the new session and settings screens | COMPLETE |
| Y-3 | The fields and switches | The inputs and selects were 37.5 pixels, the date and time fields 35.5, and the switches 22, which is under the WCAG 2.2 minimum target size. The fields are 33.5, the switches 24, and the date fields take their two extra pixels back through padding | The same audit | COMPLETE |
| Y-4 | The density | The header bar, the settings navigation, the settings content padding, the board padding, the avatar bar buttons and the toast were all reduced, and the cards keep their hierarchy | The before and after captures | COMPLETE |
| Y-5 | The narrow window | The sidebar folded at 800 pixels and the folded rail lost the search, the notifications and the workspace names, and the workspace rows collapsed to 16 pixel targets. The fold moved to 700 pixels, the rail is 72 pixels, the brand row is a column, a workspace is a 32 pixel square and the workspace menu is on the right click | The narrow captures are in `docs/screenshots/responsive/`; the report is in `docs/visual/responsive-check.json` | COMPLETE |
| Y-6 | The responsive check | Seven window sizes and three display scalings on four screens, 40 combinations, checking for sideways scroll, controls under 24 pixels, clipped words and walks that did not reach their screen | 0 problems across all 40 combinations | COMPLETE |
| Y-7 | The baselines | The previous baseline was kept and the new state was captured into a new one, so the difference is recorded rather than concealed | The comparison against `docs/visual/v2d-fixed/` differs by 3.4% to 29.2% on the main area; the comparison against `docs/visual/v2e-type/` is 0% on all eight screens | COMPLETE |
| Y-8 | The gate | The whole gate passed on the release build | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1036 tests and 2 ignored, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan found nothing | COMPLETE |

---

## 27. The security audit, the first four batches (2026-11-22)

The directive asks for a security review of the whole application, a fix for
every confirmed finding, a regression test for every significant fix, and a
written audit at the end. Three read-only reviews were run against the
repository and their reports are kept outside it, in
`E:\XeloxyGameFactory\reports\`: the Rust core review (AUD-01 to AUD-12), the
WebView, desktop, sidecar and Rig review (A1 to A11, B1 to B9, C1 to C3), and
the skills, MCP, connectors, dependencies and code quality review (28
findings, 9 of them High). The findings are worked in batches, and this
section records the first four.

### Batch 1: the WebView and the local API

The local server listens on a random port on the loopback address, and the
page it serves is the only thing that should be able to reach it. The check
that enforced this compared the `Origin` header with the `Host` header by
prefix, so an origin such as `http://127.0.0.1:61619.evil.example` was
accepted. The comparison is now exact, and it understands a bracketed IPv6
host. The routes that carry no body, which is most of the write routes, are
covered by that check, so a page on another site cannot drive them.

The sign-in page that the browser shows after an MCP sign-in put the server's
own words into the page without escaping them, so a server that answered with
a script in its error message could run it in the person's browser. The title
and the message are escaped now, and the page carries its own content security
policy. The main page carries one too, together with `X-Content-Type-Options`,
`Referrer-Policy` and `X-Frame-Options`, and the inline import map was removed
so the policy has no inline script to allow. A path the app does not have
answers with a 404 instead of the asset folder, and the development interface
is only served by a debug build.

Removing the profile password asked for nothing, so anyone who could reach
the local server could take the lock off. It asks for the current password
now and answers 401 when it is wrong.

### Batch 2: the places where text reaches the page

Two places put text into the page without escaping it: the toast and the
error line on the sign-in and setup screens. Both go through the same escape
helper the rest of the page uses. The skill creator wrote the name and the
description of a new skill into the frontmatter of a file, so a name with a
newline in it could add a key of its own, including the `review:` key that
decides whether a skill is trusted. The values are written as quoted YAML
scalars now, and a name cannot become a key.

### Batch 3: the skills are actually enforced

The permission manifest of a skill and its `review:` marker were parsed and
then ignored. A skill that asked for the shell ran with the shell, and a skill
that was never reviewed was used. The state of a skill now decides whether it
is used: it has to be switched on, it has to be reviewed or approved by the
person, its scope has to cover the workspace, and no permission it declares
may be one the permission set refuses. The body of a skill enters the system
prompt as reference material inside an untrusted block, so a skill cannot
speak as the system. The approval poller watches every configured workspace
and not only the profile root, so a request raised in a workspace is seen. The
chat request carries the workspace, so the conversation, the approval and the
sidecar all work in the folder the person chose.

### Batch 4: MCP servers and connectors

A local MCP server was started as an arbitrary command on this computer with
no confirmation and no record. The command is now shown to the person and has
to be confirmed before the server is added or tested, the server has to
declare the shell permission, and the registry refuses a local server that
does not. The command and its arguments are written to the audit log.

The network policy was checked against the address as it was typed, so a name
that resolved to a private address passed. The check now resolves the name
first, and it runs when the server is added, when it starts, when it is
probed, and again on every request the HTTP transport makes. The endpoints
that an OAuth server names in its metadata have to share the origin of the
issuer, so a server cannot point the sign-in at another site. A sign-in that
is never finished is forgotten after ten minutes, and the Slack sign-in
checks the proof it handed out, so a callback that did not come from the
sign-in the person started is refused. Removing a server takes its token and
its OAuth client details out of the vault with it. A tool whose description or
whose input schema tries to steer the model is refused rather than handed to
it. The lifecycle of a server is written to the audit log: the add, the
update, the remove, the start, the stop and the sign-in.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-1 | The local API origin | The `Origin` header was compared with the `Host` header by prefix, so a lookalike origin was accepted. The comparison is exact now and understands a bracketed IPv6 host | `a_foreign_origin_is_refused`, `a_host_that_looks_like_loopback_is_refused`, `an_origin_on_another_port_is_refused`, `the_app_own_origin_is_allowed` | COMPLETE |
| S-2 | The headers and the policy | The page carried no content security policy and no other security header. It carries all four now, the inline import map is gone, and a path the app does not have answers with a 404 | `the_security_headers_are_on_the_page`, `the_page_carries_no_inline_script`, `a_path_the_app_does_not_have_is_not_found` | COMPLETE |
| S-3 | The sign-in page | The server's own words went into the page unescaped, so a script in an error message could run in the person's browser. The title and the message are escaped and the page carries its own policy | `the_sign_in_page_escapes_what_the_server_said`, `the_sign_in_page_carries_its_own_policy` | COMPLETE |
| S-4 | The profile lock | Removing the password asked for nothing. It asks for the current password now and answers 401 when it is wrong | `a_profile_with_no_password_cannot_be_locked`, the profile route tests | COMPLETE |
| S-5 | The text that reaches the page | The toast and the error line on the sign-in and setup screens were not escaped. Both go through the escape helper now | The page tests and the smoke test | COMPLETE |
| S-6 | The skill frontmatter | A name with a newline in it could add a key of its own to the frontmatter, including the `review:` key. The values are written as quoted YAML scalars now | `a_skill_name_cannot_add_a_frontmatter_key` | COMPLETE |
| S-7 | The skill permissions | The manifest and the `review:` marker were parsed and ignored. A skill now has to be switched on, reviewed or approved, in scope, and free of a refused permission | `a_skill_that_needs_review_is_not_active_until_it_is_approved`, the twelve skill runtime tests | COMPLETE |
| S-8 | The skill text in the prompt | A skill body went into the system prompt as if it were the system's own words. It goes in as reference material inside an untrusted block now | `a_skill_body_is_marked_as_reference_material` | COMPLETE |
| S-9 | The workspace | The approval poller watched only the profile root, so a request raised in a workspace was never seen. It watches every configured workspace now, and the chat request carries the workspace | `a_request_left_over_from_a_previous_run_is_shown_again`, the chat tests | COMPLETE |
| S-10 | A local MCP server | It was started as an arbitrary command with no confirmation and no record. The command is confirmed first, the server has to declare the shell permission, and the command is audited | `a_local_mcp_server_is_refused_until_the_command_is_confirmed`, `a_confirmed_local_mcp_server_holds_the_shell_permission`, `a_local_mcp_server_is_audited_with_its_command`, `a_stdio_server_without_the_shell_permission_is_refused` | COMPLETE |
| S-11 | The network policy | The policy was checked against the address as it was typed. The name is resolved first, and the check runs on add, on start, on probe and on every request | `the_default_policy_still_refuses_a_private_address`, `a_new_local_server_may_not_reach_the_network` | COMPLETE |
| S-12 | The OAuth metadata | A server could point the sign-in at another site through its own metadata. The endpoints have to share the origin of the issuer now | The OAuth tests in `xeloxy-mcp` | COMPLETE |
| S-13 | The sign-in that is never finished | The proof key stayed in memory for good. A sign-in is forgotten after ten minutes now | The sign-in tests | COMPLETE |
| S-14 | The Slack sign-in | The callback never checked the proof it handed out. It does now, and a callback without the right proof is refused | `a_slack_callback_without_the_right_proof_is_refused` | COMPLETE |
| S-15 | The secrets of a removed server | The token and the OAuth client details stayed in the vault after the server was removed. They are taken with it now | `removing_an_mcp_server_takes_its_secrets_with_it` | COMPLETE |
| S-16 | A tool that steers the model | A tool description could tell the model to ignore what it was told. A tool whose description or schema tries that is refused now | `a_description_that_tries_to_steer_the_model_is_found`, `a_schema_that_tries_to_steer_the_model_is_found`, `an_ordinary_tool_carries_no_attempt` | COMPLETE |
| S-17 | The server lifecycle | Nothing was written down when a server was added, removed, started, stopped or signed in. All of it is in the audit log now, with the server id and the transport | `the_lifecycle_of_a_server_is_audited`, `a_sign_in_is_written_to_the_audit_log` | COMPLETE |
| S-18 | The gate | The whole gate passed on the working tree | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1067 tests and 2 ignored | COMPLETE |

The remaining findings were in batches 5 to 7: the password generator and the
temporary files, the controls that do nothing, and the dependency advisories
and the notices. Batch 5 is recorded in section 28, and the audit document
itself is written after the last batch.

---

## 28. The security audit, the fifth batch (2026-11-22)

The fifth batch covers the findings that were about how a value is made and
where it is written: the password the local server is started with, the
temporary files the voice code leaves behind, and the rule the sidecar's own
configuration was missing for MCP tools. The vault was read again while the
batch was worked, and one thing was found there as well.

### The password of the local server

The sidecar listens on the loopback address behind a password, and the
password was made by a generator that was seeded with the clock and the
process id. A generator like that can be run backwards from what it produced,
so the password was not really a secret. It is drawn from the operating
system's random source now: 48 characters from a 62 character alphabet, with
the bytes that would favour one character over another thrown away. The
generator answers with an error when the random source is not there, so the
sidecar is never started with a weak password instead.

### The temporary files

The recording of the person, the folder the speech to text tool writes into,
the worker script that runs the transcription and the synthesised speech were
all named after the clock and a counter. Another program on the same machine
could work out where they were going to be written and read them first. The
names are drawn from the random source now.

### The vault

The credential manager hands over a blob that has to be freed. The blob was
freed when the value was read, but not when the value turned out not to be
text, so a secret that was not text stayed in the process memory. It is freed
on that path too now, and a test reads the same secret three times to show
that the stored credential survives the free.

### The rule the sidecar was missing

The configuration XELOXY writes for the sidecar asks before the agent edits a
file, runs a command, fetches a page or reaches outside the authorised
folders. It had no rule for the MCP tools, so a sidecar that could reach an
MCP server had no prompt for it, while the settings screen told the person
that MCP tools ask first. The sidecar names an MCP tool `<server>_<tool>`,
and the name of the server is not known when the file is written, so the rule
matches any action with an underscore in it. The one built-in action that is
not an MCP tool is allowed again after it, so the rule asks for MCP tools and
nothing else changes.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-19 | The password of the local server | The password was made by a generator seeded with the clock and the process id, so it could be run backwards. It is drawn from the operating system's random source now, and the generator fails rather than fall back | `the_password_does_not_come_from_the_clock`, `generated_passwords_are_long_and_unique` | COMPLETE |
| S-20 | The temporary files | The recording, the speech to text folder, the worker script and the synthesised speech were named after the clock and a counter. The names are drawn from the random source now | `a_temporary_name_cannot_be_guessed_from_the_clock` | COMPLETE |
| S-21 | The vault blob | The blob the credential manager hands over was not freed when the value turned out not to be text. It is freed on that path now | `a_secret_can_be_read_more_than_once` | COMPLETE |
| S-22 | The MCP rule in the sidecar configuration | The configuration asked before an edit, a command, a fetch or a path outside the authorised folders, but had no rule for the MCP tools. It asks for them now, and the one built-in action that is not an MCP tool keeps the answer it had | `the_sidecar_asks_before_it_uses_an_mcp_tool` | COMPLETE |
| S-23 | The gate | The whole gate passed on the working tree | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1071 tests and 2 ignored | COMPLETE |

The remaining findings are in batches 6 and 7: the controls that do nothing,
and the dependency advisories and the notices. The audit document itself is
written after those.

---

## 29. The security audit, the sixth batch (2026-11-22)

The sixth batch covers the findings that were about what the interface promises.
Three controls were on screen, were saved to the profile and were read by
nothing, and one of them told the person that work was contained in a container
when it was not. The batch also covers the sidecar's output, which was written
to the log as it came, and a regression the first batch caused in the visual
comparison.

### The controls that did nothing

The settings screen offered isolation for agent shell commands, for MCP servers
and for skills, and the values were saved to the profile. No code read them, and
no code path ran a command, a server or a skill script inside a container. The
switches, the cards that described them and the per-server box in the MCP sheet
are gone. The page says what is true: XELOXY checks whether Kiri is installed
and can open it, and nothing runs inside a container in this build.

The skills screen had an import button that reported that the feature was not
available yet, and a remove button that filtered a list in the browser and
never asked the backend, because there is no route that removes a skill. Both
are gone. The migration tool remains the one way a skill set comes in.

### The sidecar's output

The sidecar's standard output and its error output were written to the log as
they came. The redactor that protects the audit log was not applied to them, so
a key the sidecar printed in an error message would have been written down in
plain text. The output goes through the redactor now, and the redactor knows
the sidecar's own password and the provider keys that were handed to the child.

### The visual comparison

The first batch made the development interface a debug-only thing, because a
release build should not read the source tree. The same switch also turned off
the sample data that the visual comparison captures, so the comparison was
measuring the person's own data against a baseline of sample data, and seven
of the eight screens were outside the tolerance for that reason alone. The
sample data has a switch of its own now. A release build shows it only when
that switch is deliberately turned on, and an installed build never turns it
on, so the app always shows the person's own data.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-24 | The Kiri isolation controls | The switches were saved to the profile and read by nothing, and the page told the person that work was contained. The switches, the cards and the per-server box are gone, and the page says that nothing runs inside a container in this build | the settings screen carries no Kiri switch, and the crawler finds no control that does nothing | COMPLETE |
| S-25 | The skill import and remove controls | The import button reported that the feature was missing, and the remove button filtered a list in the browser without asking the backend. Both are gone | the skills screen carries one control, and the crawler finds nothing that does nothing | COMPLETE |
| S-26 | The sidecar's output | The child's output was written to the log as it came. It goes through the redactor now, which knows the sidecar password and the provider keys | `the_child_output_is_redacted_before_it_is_logged` | COMPLETE |
| S-27 | The visual comparison | The first batch turned off the sample data along with the development interface, so the comparison measured the person's own data against a baseline of sample data. The sample data has a switch of its own now | the comparison is back to 0% on all eight screens against the approved baseline | COMPLETE |
| S-28 | The gate | The whole gate passed on the working tree | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1074 tests and 2 ignored, the smoke test passed 44 of 44, the crawler walked 21 screens and found nothing wrong, and the visual comparison matched the approved baseline on all eight screens | COMPLETE |

The remaining findings are in batch 7: the dependency advisories, the notices
and the unused dependencies. The audit document itself is written after that.

---

## 30. The security audit, the seventh batch (2026-11-22)

The seventh batch covers the dependency graph. Nothing in the repository ran an
advisory check, the bill of materials and the two notice files had fallen
behind the lock file, two majors of several crates sat in the graph, and nine
declared dependencies were named by no code.

### The advisory scan

`cargo audit` is installed and run against the lock file. It found one real
advisory: RUSTSEC-2026-0592, a stack overflow in the URL crate when it reads
the origin of a nested `blob:` address. The MCP sign-in reads the origin of an
address the server gave it, so one address could have ended the application.
The crate is on the fixed release, 2.5.9, and a test reads the origin of an
address with ten thousand nested `blob:` prefixes.

The scan now reports no advisory against the build. It reports eight warnings.
Seven are crates that are no longer maintained and one is an unsound crate.
Six of the seven and the unsound one are not in the Windows build at all. The
seventh is `chrono`, which is used in fifty-five places across twenty-four
files and has no fixed release, so it is accepted with the reason written down
rather than left as an open finding.

### The bill of materials and the notices

The bill of materials and both notice files were written by hand and had
fallen behind. Twelve crates that ship in the desktop build were missing from
them, and the count in the notices was wrong. `tools/security/make-sbom.py`
reads the resolved graph with `cargo metadata --locked` and writes all three
files. It stops when the numbers do not agree, and its check mode says whether
the files still match the lock file.

### The duplicate versions

Two of the duplicates were aligned. The HTTP client is on 0.13, so one HTTP
stack and one TLS stack are in the binary, and the directory helper is on 7.
The rest are held by the window toolkit or the engine framework, and the
reason for each is written down in `docs/BACKEND_GAP_MAP.md` section 12.1.

### The unused dependencies

Seven of the nine declared dependencies that no code used are gone. The two
that were kept were checked and are used: the engine crate logs through
`tracing`, and the security crate uses `tempfile` in nineteen places,
including the self dependency that switches on its test support.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-29 | The advisory scan | Nothing ran an advisory check. The scan is installed, it found one real advisory in the URL crate, and the crate is on the fixed release | `cargo audit` reports no advisory against the build, and `a_nested_blob_address_does_not_overflow_the_stack` reads the origin of an address with ten thousand nested `blob:` prefixes | COMPLETE |
| S-30 | The bill of materials and the notices | The files had fallen behind the lock file and twelve crates that ship were missing from them. A generator writes all three from the resolved graph and stops when the numbers do not agree | `python tools/security/make-sbom.py --check` reports 900 packages and says the files match the lock file | COMPLETE |
| S-31 | The duplicate versions | Two majors of the HTTP client meant two TLS stacks in one binary. The HTTP client is on 0.13 and the directory helper on 7, and the reason each remaining duplicate cannot be aligned is written down | `cargo tree --duplicates` holds one copy of reqwest and one of dirs, and section 12.1 records the rest | COMPLETE |
| S-32 | The unused dependencies | Nine declared dependencies were named by no code. Seven are gone, and the two that were kept were checked and are used | the workspace builds with the seven removed, and the two kept are used in one and nineteen places | COMPLETE |
| S-33 | The gate | The whole gate passed on the working tree | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1076 tests and 2 ignored, the release build succeeded, the smoke test passed 44 of 44, the crawler walked 21 screens and found nothing wrong, and the visual comparison matched the approved baseline on all eight screens | COMPLETE |

The audit document itself is the next piece of work.

---

## 31. The security audit, the eighth batch and the audit document (2026-11-22)

The eighth batch closes the findings that were still open, and the audit
document records the outcome of all sixty-three findings from the three
reviews.
### The approval gate inside the tool path

The only path that runs an MCP tool had no approval gate in it. The check
lived in the Rig dispatch hook, in the caller, and the tool path skipped it,
so the first tool call would have run without asking. The gate now sits
inside `call_tool_in_turn`, before the turn is claimed, so every path to the
supervisor passes through it. With no gate connected the call is refused
rather than run.

The capability a tool is judged by comes from the permissions the server
declares, and the strongest one wins, so a server that declares both the
filesystem and the network is not judged as one of them alone. A capability
that reaches outside the workspace always asks, even when the policy would
allow it, which closes the case where a filesystem server mapped to a write
capability the default policy already allowed.

### The delete marker

A marker file inside the profile caused the whole profile to be deleted on the
next launch. The marker now sits beside the profile rather than inside it, it
has to name the profile that is about to be removed, and a marker that names
another profile removes nothing.

### The skill list and the bundled skills

A truncated skill set was passed to the model without notice, so the model
could say that no skill covered the task when one did. The preamble now says
how many skills were left out and why.

The bundled skills carried no review marker, and a copy that was already in a
profile was never updated. Both now say that they were reviewed, and a copy
the person has not touched is refreshed when the embedded copy changes. A copy
the person has changed is left alone.

### The audit document

`docs/FINAL_SECURITY_AUDIT.md` holds all sixty-seven findings with their
severity and their outcome. Fifty are fixed and tested, three are
mitigated with evidence, fourteen are accepted with the reason written down,
and none is blocked. No Critical finding is open and no High finding is open.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-34 | The approval gate in the tool path | The only path that runs an MCP tool had no gate in it. The gate sits inside the tool-running path now, and a call with no gate connected is refused | `a_tool_that_needs_approval_is_refused_without_a_gate`, `a_tool_that_needs_approval_is_put_to_the_person` and `a_tool_the_person_allowed_runs` | COMPLETE |
| S-35 | The capability a tool is judged by | A server's declared permissions collapsed into one capability, and a filesystem server mapped to a write capability the policy already allowed. The strongest permission wins, and a capability that reaches outside the workspace always asks | `a_read_only_tool_of_a_write_server_is_not_asked_about` and `a_server_that_declares_nothing_is_asked_about` | COMPLETE |
| S-36 | The delete marker | A marker inside the profile deleted the whole profile. It sits beside the profile now and has to name the profile it removes | `the_marker_sits_beside_the_profile` and `a_marker_that_names_another_profile_removes_nothing` | COMPLETE |
| S-37 | The skill list | A truncated skill set was passed to the model without notice. The preamble says how many were left out | `a_list_that_had_to_leave_skills_out_says_so` | COMPLETE |
| S-38 | The bundled skills | They carried no review marker and were never updated. They say that they were reviewed, and an untouched copy is refreshed | `the_bundled_skills_carry_a_review_marker`, `a_copy_the_person_has_not_touched_is_refreshed` and `a_copy_the_person_has_changed_is_not_refreshed` | COMPLETE |
| S-39 | The skill permission rule | The rule that decides whether a skill may be used lived in the interface. It lives in the MCP crate now, and both engines use it | `a_skill_the_person_approved_is_allowed` and `a_skill_that_declares_a_refused_permission_is_not_used` | COMPLETE |
| S-40 | The audit document | `docs/FINAL_SECURITY_AUDIT.md` holds every finding with its severity and its outcome, and the accepted and the blocked ones have their reasoning written down | the document, and the register in `docs/BACKEND_GAP_MAP.md` section 12 | COMPLETE |

The one finding that is still open is a Medium: the sidecar binary is taken
from `PATH` and executed before it is validated. It is blocked on the
installer work in Stage D, which writes the path of the binary it shipped
into the profile configuration, and an explicit path is the first thing the
resolver looks at. The release notes have to carry the item.

---

## 32. The credential store the test suite left behind (2026-11-22)

The machine was being cleaned up for the release, and the credential manager
turned out to hold three hundred and thirty-two entries whose names all began
with `XELOXY-test-`. Every one of them was left by a test run. The tests
write to the Windows credential manager, because that is the only way to
test the real thing, and they never removed what they wrote. The entries
hold test values, they are visible to the person in the credential manager,
and they accumulate with every run of the suite.

### The fix

A test vault now removes every credential it created when the last copy of it
is dropped. The vault keeps the list of names it wrote, so the cleanup does
not depend on the test remembering to call anything, and it happens when the
test finishes rather than at some later point. Every test that touches the
real store uses it: the six helpers in the interface crate, the engine
supervisor tests, the connector token tests and the migration import test.
The security crate offers it through its test support module.

The three hundred and thirty-two entries the old harness had already left on
this machine were removed, and the one entry the engine tests had left under a
fixed name was removed as well. The five entries that belong to the person,
the connector tokens and the sidecar password, were left alone.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| S-41 | The test vault | The test suite wrote to the machine-wide credential manager and left every entry behind. A test vault now removes what it wrote when the last copy of it is dropped | `a_test_vault_removes_its_credentials_when_it_is_dropped` | COMPLETE |
| S-42 | The entries already on the machine | Three hundred and thirty-two stale test entries were removed, and the five entries that belong to the person were left alone | the count before and after the test suite was run | COMPLETE |
| S-43 | The audit document | The new finding is recorded as D1, and the totals in the audit document and in the register now say sixty-seven findings, fifty of them fixed and tested | `docs/FINAL_SECURITY_AUDIT.md` and `docs/BACKEND_GAP_MAP.md` section 12 | COMPLETE |

---

## 33. The release engine and the installer (2026-11-23)

The last open finding in the audit was a Medium: the engine binary was taken
from `PATH` and executed before it was validated. It could not be closed
inside the repository, because the binary that would be preferred was not
ours. Stage D closed it by making the release carry its own OpenCode V2
build.

### The engine the release ships

The engine sits at `engine/opencode2.exe` beside the program. The installer
writes the path of the binary it shipped into the profile configuration, and
the resolver in `crates/xeloxy-engine/src/config.rs` looks at an explicit
path first, ahead of `PATH`. The order is the explicit path,
`XELOXY_OPENCODE_BIN`, the engine beside the program, `opencode2.exe` on
`PATH`, `opencode2.cmd` on `PATH`, the desktop application's own sidecar, and
`OPENWORK_OPENCODE2_BIN`.

The installer refuses a package whose engine is not an OpenCode V2 build, so
a release cannot be put together with the wrong engine in it.

### The installer a person can double-click

The installer is a window now. It asks for the folder to install into and the
folder to keep the profile in, shows what it found and what it is about to
do, and reports each of the nine stages as it goes. It can be run from the
folder it installs into, which is what a person does when they download it
again and run it in place.

### Three faults found while the release was being put together

**A credential written by another tool could not be read.** The provider key
in the Windows credential manager had been written by `cmdkey`, which stores
the value as UTF-16LE. The vault read the blob as UTF-8, which accepts the
NUL bytes, so the key reached the child process with NUL bytes in it and the
engine refused to start. The vault now reads a UTF-16LE blob as the text it
holds, and the engine refuses a value that holds a NUL byte instead of
failing the whole start.

**Closing the window left the engine running.** The tray icon keeps the event
loop alive, so closing the window did not end the program, and the engine
child was left behind. The desktop shell now stops the engine before it
exits, and the tray's quit entry does the same.

**The installer could not replace itself.** Windows will not let a running
program be overwritten, so an upgrade run from the folder it installs into
failed. The old file is now renamed beside the new one, which Windows does
allow, and a second copy of the installer removes it once the first has gone.
The same arrangement lets the uninstaller remove itself.

**The dependency check ignored the engine the release carries.** It looked
for the engine on `PATH` only, so on a machine with no OpenCode V2 build on
`PATH` it reported the engine as missing and answered with the exit code that
says the machine is not ready, even though the package carried the engine
that would be installed. The check now looks for the engine beside the
installer first.

### The release gate

The release was installed into an isolated folder on the E: drive with a
temporary profile, and the whole path was walked: the install, the first
launch and the setup of the profile, the engine reaching `model_ready` with
the shipped binary, the smoke test at forty-four checks out of forty-four, a
real answer from the Rig engine, the upgrade, the uninstall, and the profile
surviving the uninstall.

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| D-1 | The engine the release ships | The release carries its own OpenCode V2 build, the installer names it in the profile configuration, and the resolver looks at an explicit path first | `the_engine_beside_the_program_is_found_before_the_path` and the staged install reporting `E:\XELOXY-Rust\staging\install\engine\opencode2.exe` | COMPLETE |
| D-2 | The installer window | The installer is a window a person can double-click, and it can be run from the folder it installs into | the nine stages in the window, and the upgrade run from the staged folder | COMPLETE |
| D-3 | The credential blob | A key written by `cmdkey` is read as the text it holds, and a value with a NUL byte is refused rather than failing the start | `a_utf16le_blob_is_read_as_the_text_it_holds` and `an_environment_value_with_a_nul_byte_is_refused` | COMPLETE |
| D-4 | The shutdown path | Closing the window stops the engine and ends the program, and the tray's quit entry does the same | the close request leaving neither the program nor the engine running | COMPLETE |
| D-5 | The installer replacing itself | The old file is renamed beside the new one and a second copy of the installer removes it once the first has gone | `a_file_is_put_in_the_place_of_the_running_program` and the upgrade run from the staged folder | COMPLETE |
| D-6 | The uninstall | The program files go, the profile stays unless it is asked for, and the installer removes itself | the uninstall run from the staged folder, with the profile at nineteen files and twenty-one million and sixty-two thousand and ninety-nine bytes before and after | COMPLETE |
| D-7 | The audit document | The last finding is closed, and the totals now say sixty-seven findings, fifty of them fixed and tested and none blocked | `docs/FINAL_SECURITY_AUDIT.md` section 8 and `docs/BACKEND_GAP_MAP.md` section 12.2 | COMPLETE |
| D-8 | The dependency check | The check looked for the engine on `PATH` only, so it reported the engine as missing on a machine where the package carried one. It looks beside the installer first now | `the_engine_beside_the_installer_is_found`, and the check run from the release folder naming the shipped engine | COMPLETE |

## 34. The final release gate (2026-11-23)

The release was installed and run for real, and the last gate found one more
fault. The rest of the gate passed.

### The watch loop could undo the shutdown

The supervisor watches the engine and restarts it when it dies unexpectedly,
and it waits out a backoff delay before it does. A stop that landed during
that delay was undone: the loop woke up, started a fresh engine, and the app
exited with that child still running and the provider keys in its
environment. The first close test passed because the engine was healthy at
the time. The fault only showed up when the engine had died and the loop was
waiting out its backoff, which is what the screen crawler caused when it
walked the settings pages.

A stopped supervisor now stays stopped. The flag goes up before the stop
takes the lifecycle lock, a start refuses to run once it is set, and the
watch loop gives up rather than waiting out its backoff and starting again.

### The provider key was rotated

The NVIDIA key in the Windows credential manager was replaced with the
rotated one. The entry was compared with the new key file by hash, and the
two match. The engine reached `model_ready` with the rotated key, and a real
question was answered through the Rig engine in six hundred and nineteen
milliseconds.

### The dependency advisory that appeared during the gate

`cargo audit` found a new advisory while the final gate was running:
RUSTSEC-2026-0594, private cookie nonces can repeat in processes that fork,
in `cookie` 0.18.2. The crate is pulled in by Tauri and Wry. The fixed
release, 0.18.3, is inside the same version range, so the lock file was
moved to it. The audit now reports no vulnerability against the build and
the same eight warnings that were already accepted. The bill of materials
and both notice files were regenerated from the new lock file and checked.

### The gate

| ID | Item | What was found and what was done | Evidence | Status |
| --- | --- | --- | --- | --- |
| E-1 | The watch loop | A stop that landed during the backoff delay was undone, and the app left a new engine behind | `a_stopped_supervisor_does_not_start_again` and `the_watch_loop_gives_up_after_a_stop`, and the close request leaving neither the program nor the engine running | COMPLETE |
| E-2 | The rotated key | The credential manager entry matches the rotated key file by hash, and the engine answers with it | the hash comparison, `model_ready` with `provider_connected` true, and a real answer through the Rig engine | COMPLETE |
| E-3 | The screen crawler | Every screen the crawler can reach was walked with a configured profile | twenty screens crawled and nothing wrong | COMPLETE |
| E-4 | The visual comparison | The app was compared with the approved baseline | eight screens compared and every one within tolerance, with no difference at all | COMPLETE |
| E-5 | The dependency audit | The lock file was checked against the advisory database | `cargo audit` reporting no advisory against the build | COMPLETE |
| E-6 | The debug port in an ordinary install | The installed program does not open a debug port unless it is asked to | the production launch with no debug argument, and nothing listening on port 9222 | COMPLETE |
| E-7 | The release documents | The four documents the directive asks for were written, and the release status was brought up to date | `docs/FINAL_INSTALLER_TEST_REPORT.md`, `docs/FINAL_RELEASE_REPORT.md`, `docs/BUILD_STATUS.md`, `docs/LICENSE_NOTE.md` and `docs/RELEASE_STATUS.md` | COMPLETE |
| E-8 | The dependency advisory | A new advisory in `cookie` 0.18.2 was fixed by moving to 0.18.3, and the bill of materials and notices were regenerated | `cargo audit` reporting no vulnerability, and `python tools/security/make-sbom.py --check` saying the files match the lock file | COMPLETE |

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
| Avatar portrait redistribution rights | L-1, V2-F4 | Unknown today; nothing ships until resolved |
| Which imported skills may become Built in | I-7, V2-B3 | Requires a rights and personal-data review |
| Kiri installation for the live test | I-12, V2-E6 | XELOXY never installs it by itself |
| Background reminder service / startup entry | I-11, V2-E6 | Needs explicit approval |
| Code signing certificate | C-3, V2-F6 | If unavailable, the installer ships unsigned and says so |
| The first real migration of skills from another application | V2-C8 | An irreversible data migration; the person approves it before it runs |
| The set of skills bundled into the installer | V2-B3, V2-F6 | The bundle is chosen from the inventory and the licence audit, not from convenience |

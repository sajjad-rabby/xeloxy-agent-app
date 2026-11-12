# XELOXY master to-do list

This file is the single place that says what is done, what is in flight and what is
still open. It is updated at every commit. The source of truth for the UI is
`docs/UI_SPEC.md`; the record of UI decisions is `docs/UI_DECISIONS.md`; the
evidence matrix is `BUILD_STATUS.md`.

Last updated: 2026-11-12, at the WP-B mockup-parity commit.

## Status legend

| Status | Meaning |
|---|---|
| DONE | Implemented and verified with evidence (a test, a command, an API result or a screenshot). |
| IN PROGRESS | Being worked on right now. |
| OPEN | Not started. |
| CARRIED GAP | Known defect or missing evidence that survives from an earlier package. |
| NEEDS USER | Blocked on the person: a credential, hardware, a deletion approval or a missing file. |

## Packages

### WP-A: walking skeleton — DONE

Vault to providers, readiness truth, canonical store, engine router, model
selection, approval gate, chat end to end, live NIM and Rig runs.

Evidence: commits `e0b32b0` (feat) and `6a4ee3f` (docs audit). Full gate green:
`cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace` 720 passed, 0 failed, 2 ignored. Live chat verified
twice against the real sidecar. Screenshots in `docs/screenshots/`.

### WP-B: UI shell redo, B1 to B4, avatar — IN PROGRESS

| Sub-step | Status | Notes |
|---|---|---|
| B1 shell (rail, top bar, status bar, views) | DONE | The rail carries the real wordmark, a New chat button, the nav, Pinned, Recent, Projects and the profile footer. The top bar carries the project crumb, one status chip reading "OpenCode · Model ready", and the Tasks button. The status bar carries the provider state and the profile path. All five screens switch and render real content. |
| B2 chat (streaming, Stop, inline approval card, sessions CRUD and search, drafts) | IN PROGRESS | The inline approval card is done and was captured from a real pending request raised by the live gate (`fs_write`), with the real pending count in the Tasks badge. Streaming, Stop, session rename, search and drafts are still to do. |
| B3 Tools & MCP plus Settings (Providers & models, Connect a provider, Local models, Permissions) | IN PROGRESS | The Tools & MCP screen has the real table and the real add-server side sheet. The provider directory modal is the Connect-a-provider screen. The settings page has Providers & models, Engines and Permissions. A separate Local models screen and a settings sub-nav are still to do. |
| Avatar (renders at all sizes, real states, WebGL fallback) | IN PROGRESS | The face renders at 1280x720, 1000x700 and 800x600. It is now built only when its stage is on screen, because a WebGL context created in a hidden panel is dropped by the browser. The dock minimises and restores. The real states (Idle, Listening, Thinking, Speaking) are only partly wired. |
| Narrow-layout fixes | DONE | The 1000 px composer fits on one row, the 800 px layout gives the conversation the whole width with the avatar as a fixed dock above the composer, and the rail becomes a column of real icons under 800 px. |
| B4 mockup parity | DONE | Seven side-by-side images in `docs/screenshots/parity/`, the deviations and their reasons in `docs/UI_DECISIONS.md`, and the full report in `docs/WP_B_PARITY.md`. |

WP-B sub-items that are also tracked on their own:

| Item | Status | Notes |
|---|---|---|
| Remove voice, vision and usage pills from the top bar; move that information into the status chip details | DONE | The pills are gone from the top bar. Voice, vision, usage and migration are rows inside the status chip details panel. |
| Prove the model chosen in the UI is the model used for chat, shown in status details and telemetry | DONE | The frontend now sends the chosen model and effort with every message. The status details show "Model chosen" and "Model used" side by side, and the run binding records the model in telemetry. Verified live: chosen "Nemotron 3.5 Super VL 120B (NIM)", used "nvidia/nemotron-3.5-super-vl-120b-a12b". |
| First-run setup (welcome, connect a provider, pick model and effort, live test) | OPEN | |
| Empty states with one clear action | IN PROGRESS | The new-chat empty state is done: the heading, the project chip, the four starter cards and the note, all on real data. A "no provider connected" empty state is still to do. |
| Toasts | IN PROGRESS | Toasts exist and are used for background results, but none was captured from a live action in this package. |
| Remember window size, position, minimized-stage state and last project | OPEN | |
| Ctrl+K command palette and Ctrl+N new chat | OPEN | The palette and the shortcut exist in the shell; they are not yet in the mockup's visual language and are not yet covered by a screenshot. |
| Bundle Inter locally or use system-ui; no remote fonts, scripts or images | DONE | The `system-ui` stack is used. Nothing is fetched from a remote host; the favicon is an inline data-URI SVG and the select arrows are inline data-URI SVG. |
| Section 15 honesty items (effort notice for OpenCode, effort reset on model change, pending approvals survive restart, revocation truth test) | OPEN | |

### WP-C: MCP completion and Kanban — OPEN

MCP dialog behavior, supervisor states, registry in the XELOXY profile, never
hand-edit `E:\XeloxyGameFactory\opencode.jsonc`. Kanban: dependencies,
comments, events, runs, persistence tied to real tasks.

### WP-D: workspace and agent UX — OPEN

Projects, file explorer, editor, diff, terminal, Git, task timeline, approvals
inbox, revocable grants.

### WP-E: security, vision, voice, memory — OPEN

Fix the Python audit gaps (environment allowlist for voice helpers, SAPI timeout,
enforce `python_enabled`, plugin execution wired or disabled). The sidecar uses
the vault key, not the global NVIDIA key. Prompt-injection coverage. Camera and
screen consent. Speech-avatar sync. Memory governance.

### WP-F: integrations — OPEN

Slack mock now, live OAuth blocked. OpenCode Zen login. Optional Kiri detection
with no install. Python extension boundary test.

### WP-G: hardware and performance — OPEN

No PowerShell flashes, cached HAL, avatar FPS, memory and VRAM on the Arc A380,
resource governor.

### WP-H: release — OPEN

Installer defaults to `E:\XELOXY-Rust\app` and profile. Apps & Features
registration with uninstall. Correct Start Menu shortcut. Staged idempotent
install. WebView2 data dir on E:. Ship our OWN `opencode.exe` copy after a
license check. Reinstall, because the installed copy predates the phase 2b
endpoints. Smoke tests. Then the exact C: cleanup list for approval.

### WP-I: docs — OPEN

`BUILD_STATUS.md`, `ARCHITECTURE.md` with the dual-engine diagram and the
Ctrl+Alt+Space hotkey note, `REFERENCE_ANALYSIS.md`, `INSTALLATION.md`,
`THIRD_PARTY_NOTICES.md`, checksums.

## Carried gaps

| Gap | Status | Notes |
|---|---|---|
| Rig contract tests (streaming, cancellation, restart) not all green | CARRIED GAP | |
| REA of the OpenWork NSIS PE and the Hermes Python side | CARRIED GAP | The OpenWork NSIS PE returns `unsupported_target`; the Hermes full-bundle graph times out at 300 s with `provider_timeout`. The analysis rests on the installed files. |
| Hermes Kanban schema read for WP-C | CARRIED GAP | |

## Needs user

| Item | Status | Notes |
|---|---|---|
| Slack OAuth credentials | NEEDS USER | Live Slack integration cannot be tested without them. |
| Webcam and Arc A380 hardware tests | NEEDS USER | The person has to be present. |
| The C: cleanup approval | NEEDS USER | Last step of WP-H. The exact list is presented for approval before anything is removed. |
| The mockup export in `docs/ui-mockup/` | NEEDS USER | The approved mockup was supplied as a single design-tool HTML bundle. It is unpacked into `docs/ui-mockup/` as visual reference only. If a PNG or PDF export is wanted for the side-by-side comparison, the person supplies it. |

## Working rules that stay in force

- Rust-first (Tauri v2 plus Rust crates). Python only as an optional isolated
  extension.
- Evidence for every status claim in `BUILD_STATUS.md`. Mocks and test doubles
  never count as done.
- No Hermes or OpenWork code, assets, strings or pixel layout. No tokens in
  localStorage.
- WebView2 data directory on E:. Nothing new written to C:.
- XELOXY's OpenCode sidecar uses its own port, credentials and workdir, separate
  from the OpenWork sidecar.
- Never write to `D:\Xeloxy`. Keep `E:\Xeloxy` as it is.
- No install or data removal before the replacement passes smoke tests. The C:
  cleanup is last and needs approval of the exact list.
- Ask only for: deleting or moving anything the agent did not create, real
  credentials it does not have, hardware tests that need the person present, and
  security, cost or irreversible changes.

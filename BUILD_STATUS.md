# XELOXY build status

Date: 2026-11-10
Revision: WP-A commit (branch `wip/phase0-2026-11-07`)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* sections 23 and 25, plus the WP-A to WP-I package directive

This is the five-status matrix the directive asks for. Every row carries the
evidence behind it: a commit, a test name or count, a command, an API result, or
a measurement. A catalogued provider is not a connected provider. A started
process is not a ready model. A served endpoint is not a working feature. A
served asset is not a rendered one.

## The five statuses

Used verbatim, as the directive defines them:

1. **implemented and tested**: the feature exists and has automated coverage.
2. **implemented but not integration-tested**: the code exists; the live end-to-end path was not exercised.
3. **partially implemented**: some of the section's requirements are done, others are not.
4. **not implemented**
5. **blocked**: a missing credential, tool, or platform capability prevents completion; the exact blocker is named.

## The matrix

| Section | Status | Evidence |
|---|---|---|
| 0 Operating rules | implemented and tested | Every phase ended green before the next began: `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`. Branch `wip/phase0-2026-11-07`, 12 commits, each buildable on its own. No credential, profile, or binary is committed; `.xeloxy/` is gitignored (`.gitignore:4`). The legacy tree at `E:\Xeloxy` is untouched. |
| 1 Reconcile the real state | implemented and tested | `CONTINUATION_AUDIT.md` (469 lines) records the baseline, the dependency graph, the live MCP and Kanban endpoint checks, the diff stats, and the nine defects R1 to R9 with the evidence for each. The baseline was committed untouched as `88fd52b` before any change. |
| 2 Machine, paths, installation safety | implemented and tested | Commit `ed7e8a1`: `default_install_dir()` returns `E:\XELOXY-Rust\app`, `default_profile_dir()` returns `E:\XELOXY-Rust\profile`, and `packaging/windows/install.ps1` carries the same defaults. The installer refuses the legacy tree. Verified live: the install wrote to `E:\XELOXY-Rust\app` and `E:\XELOXY-Rust\profile` only, and `C:\Users\Sajjad\AppData\Local\com.xeloxy.desktop` was not recreated after the installed app ran. |
| 3 REA of Hermes and OpenWork | implemented and tested | REA extracted both targets with `analyze-javascript-application`. Hermes: the installed `resources/app.asar` (8.8 MB, sha256 `ee221701...`) gave evidence `ev_f16f1af5...` with 11,456 nodes, 1,031 files, 7,283 JavaScript modules, 278 IPC channels, a 320-member `hermesDesktop` context bridge API, 11 browser windows and 4 native addons. OpenWork: the installed `resources/app-dist` renderer (sha256 `e8dbf508...`) gave evidence `ev_8cb71c37...` with 1,520 nodes, 1,041 modules, the full route table including the workspace-scoped session routes, and 16 `openwork.*` preference keys. Neither run reported an integrity contradiction. The findings and the adoption decisions are in `REFERENCE_ANALYSIS.md`; the summaries are in `research/hermes-openwork/`. The OpenWork NSIS installer PE is still not a supported REA target, and the directive says not to spend unlimited time on it when the installed renderer is available. |
| 4 Product identity and architecture | implemented and tested | `ARCHITECTURE.md` describes the crate map, the engine adapter, the profile ownership, the Python and Kiri boundaries, and the hotkey decision. The human female nano-cube face is preserved: the likeness source is `assets/avatar/portrait.jpg`, and the generic 2D face was removed rather than substituted. No visible "Powered by OpenCode" string; the engine is named "XELOXY Agent Engine". |
| 5 Engine-agnostic conversation, data ownership | implemented and tested | The profile owns the history: transcripts live in `profile/config/sessions.json` and survive a restart (audit §9.4). The router is engine-agnostic and the model picker lists the models of the connected providers (`GET /api/models`, audit §9.3). WP-A replaced the file-backed session list with one canonical store: `xeloxy-tasks` on redb (`crates/xeloxy-tasks/src/conversation.rs`, `store.rs`), with the legacy `sessions.json` imported once. Both engines now write conversations, tasks, events and the run-id mapping to that same store; the engine adapters read history from it and own no persistence. The run binding carries the engine's own session id as adapter metadata (`RunBinding.engine_session`), so a XELOXY run maps to the engine session that served it. 40 tests in `xeloxy-tasks`, including `a_run_is_bound_to_its_task_and_conversation`. Not done: the engine's own session list is still visible in the interface, and the conversation panel is not yet bound to the task centre. |
| 6 OpenCode integration and ZEN auth | partially implemented | The engine works end to end and the readiness ladder proves it: live `model_ready`, `transport=legacy_compat`, `model=opencode/deepseek-v4.1-flash-free`, `version=1.18.30`, `api_compat="OpenAPI 3.1.0, all 13 client endpoints documented"`. The v2 prompt route (`POST /api/session/{id}/prompt`) returns HTTP 500 `UnknownError` on the live sidecar, so the legacy route is used as an isolated compatibility path and reported as such. WP-A added the real approval gate for this engine: `crates/xeloxy-ui/src/approval_bridge.rs` polls the sidecar permission endpoint, asks the shared `ApprovalHub`, and replies `once`/`always`/`reject` to the sidecar, with the answer recorded in the audit log and the grant revocable per project. OpenCode ZEN auth is **not implemented**. |
| 7 Rig integration | partially implemented | The `xeloxy-rig` crate exists and is tested (30 tests plus one ignored live test). It builds a Rig model from XELOXY's own provider definition and the vault key, gates every tool call through XELOXY's permission model and audit log before the tool runs, bridges XELOXY's MCP capabilities into Rig tools, keeps no store of its own, and binds the Rig run id to the XELOXY task and conversation ids. The engine choice is explicit (`auto`, `opencode`, `rig`) and is reported in the telemetry. A live provider call has been made through it: the ignored test `live_nvidia_nim_runs_a_real_prompt_through_rig` ran a real prompt on `nvidia-nim/nemotron-3.5-lightning` over HTTPS in 3417 ms and got the answer `ready`, with the run id bound. WP-A made the Rig path reachable from a message: the engine router (`crates/xeloxy-ui/src/engine_router.rs`) selects Auto/OpenCode/Rig, the chat path runs the selected engine, and both engines write to the same store. The Rig adapter now maps the reasoning effort to each provider's native option (`anthropic` gets `effort`, `gemini` gets `generationConfig.thinkingConfig.thinkingLevel`, everything else gets `reasoning_effort`), covered by `the_effort_travels_in_the_shape_the_provider_expects`. Not done: the Rig engine is still marked experimental in the interface, and its contract tests (streaming, cancellation, restart) are not yet green across the board. |
| 8 Rust-first hybrid audit and repair | partially implemented | Phases 1, 1b, 2a, 2, 2b, 2c, 2d and 3 are done and committed (`7ef2679` through the phase 3 commit). R1 to R9 are recorded with their fixes; R6 (the smoke residue in the repository) was closed on 2026-11-08 by removing the gitignored `.xeloxy\` folder after listing its five files. The directive's phases 4 to 11 are not done. |
| 9 Desktop UI repair | implemented and tested | The blank stage had a root cause: `nanocube.js` referenced `planet.rotation.y` in a line that survived the removal of the planet, so module evaluation threw `ReferenceError: planet is not defined` and the face was never built. Fixed and verified in a real browser over CDP: WebGL 2.0 on `ANGLE (Intel, Intel(R) Arc(TM) A380 Graphics, D3D11)`, a visible 504 by 555 canvas, 0 exceptions, 0 console errors. The layout pins each panel to its own grid track, and the dock and the conversation panel are mutually exclusive. |
| 10 Workspace experience | partially implemented | `xeloxy-workspace` has 54 tests covering the project registry, file tree, diffs, sandboxed file operations, streaming terminal sessions and git. The Kanban board is on redb with an API and a UI, and the live `/api/board` returned 4 columns. Not done: the artifact editor with syntax highlighting, the agent activity timeline, and the attachments on board items. |
| 11 MCP and connectors | partially implemented | `xeloxy-mcp` has 54 tests, including `an_http_server_without_a_network_policy_is_refused`; the registry is runtime-mutable and reconciles the supervisor. `xeloxy-connectors` has 41 tests for the Slack OAuth connector, scopes and approval gates. Live Slack OAuth is **blocked**: no Slack workspace credentials exist on this machine. |
| 12 LAI and autonomous execution | partially implemented | `xeloxy-tasks` has 30 tests for durable tasks, checkpoints and crash recovery, and the task centre API exists. The LAI decision engine itself is **not implemented**: the crate list has no LAI module, and the matches in the source are the substring inside other words. |
| 13 Memory, skills, self-improvement | partially implemented | `xeloxy-memory` has 25 tests over the BM25 and JSON graph store, and a generated or imported skill can no longer grant itself permissions. The skills library with view, edit, enable, disable and provenance is **not implemented** in the interface. |
| 14 Vision, webcam, screen, documents | partially implemented | `xeloxy-vision` has 31 tests for image validation, metadata-driven routing and privacy-aware capture. Webcam hardware capture is **blocked**: no physical camera was exercised, and the test is labelled as hardware-dependent and not run. Screen capture and document understanding are not implemented. |
| 15 Voice, speech, avatar sync | partially implemented | `xeloxy-voice` has 77 tests. All six failure modes the directive names have runtime tests: device loss, permission denial, provider outage, malformed audio, cancellation, shutdown. The session layer separates capture, transcription and playback into tasks, uses a bounded drop-oldest ring buffer, an energy VAD with an adaptive noise floor, generation-tagged playback for barge-in, and a capture loop paced by the audio clock. Not done: the session layer is not wired into the browser UI endpoints, which still use `getUserMedia` directly. |
| 16 Provider catalog, routing, costs, live tests | partially implemented | `xeloxy-router` has 84 tests plus one ignored live test. The catalogue holds 94 entries. Local Ollama discovery was verified live: 12 chat models registered from 13 discovered, the embedding model excluded. The usage ledger was verified over real HTTP: a chat through Ollama recorded 37 prompt, 958 completion, 995 total tokens, `estimated_spend_usd: 0.0` after local models were priced at zero, and the failover recorded the failed first candidate. Classifier latency was measured, not claimed: 661.3 microseconds mean, 680.6 microseconds p95 over 200 runs on 10,240-byte task descriptions. The NVIDIA NIM credential was verified live through the vault: the ignored test `live_nvidia_nim_answers_a_real_prompt` read `provider/NVIDIA_API_KEY` from the vault, probed the endpoint Healthy in 236 ms (HTTP 200) and completed a real chat in 722 ms with 24 prompt, 16 completion, 40 total tokens. Other cloud provider keys do not exist in this environment. |
| 17 Optional external Kiri runtime | partially implemented | The installer detects Kiri and reports what it found, and never installs it. On this machine Kiri is at `C:\Users\Sajjad\AppData\Local\Kiri` with a Docker CLI and a WSL2 distribution named `kiri`; its Docker API pipe `\\.\pipe\kiri` is not answering because Kiri is not running. The runtime integration itself is **not implemented**. |
| 18 Python extensions and runtime boundary | partially implemented | `xeloxy-py` manages a Python runtime through `uv` and hosts plugins, with 4 tests. The phase 2c audit is done: every Python reference in the workspace was classified. The extension runtime (`xeloxy-py`, subprocess based, no PyO3), two first-party voice helpers with no Rust replacement yet (SAPI TTS through `pyttsx3`, local `whisper` STT), a diagnostic (`find_uv` in the doctor), and detection-only installer stages. No Python process is in the control plane; the router, MCP supervisor, task scheduler, memory engine, UI server and installer are all Rust. One accidental dependency was found and removed: `xeloxy-ui` declared `xeloxy-py` without using it. Gaps recorded, not hidden: the voice helpers inherit the full parent environment (a conditional secrets exposure), the SAPI helper has no timeout, the `python_enabled` config flag is reported but never enforced, and plugin discovery exists while plugin execution is not wired. The legacy Python tree at `E:\Xeloxy` is a separate voice assistant stack and is not part of this application. |
| 19 Installer and Windows desktop delivery | implemented and tested | Commit `ed7e8a1`: the nine stages of the directive's setup flow run and print what each found, the package is verified by SHA-256, WebView2 is detected with guidance when missing, Kiri is only detected, and no provider credential is written. The uninstall entry was broken and is fixed: the value commands were missing the subcommand and the key, so only the first `reg` call did anything. The entry now carries every value, points at the desktop shell, and is written with `/f` so a second install cannot hang on a prompt. Verified live: `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY` holds DisplayName, DisplayVersion 0.1.0, Publisher, DisplayIcon, InstallLocation, UninstallString, NoModify and NoRepair. The Start Menu shortcut points at `XELOXY Desktop.exe`. The uninstaller separates program files, the person's data, logs and cache, and the external runtimes it never touches. |
| 20 Hardware governor and performance | implemented and tested | `xeloxy-hal` has 54 tests. The doctor distinguishes the detected adapter, the available graphics API, the selected inference backend and the exercised backend, and only the exercised backend may be called GPU-accelerated. Budgets come from what the runtime reported (6042 and 5325 MiB from the Ollama log), not from the nominal 6144 MiB. Thread pools are 2 interactive, 6 inference, 2 background; the tier is `full`. A regression was found and fixed: a log containing bytes that are not valid UTF-8 used to erase the exercised-backend evidence, and the log is now decoded lossily. |
| 21 Known bugs and regression checklist | partially implemented | R1 to R9 are recorded in `CONTINUATION_AUDIT.md` §4 with the evidence and the fix phase. R1, R2, R3, R4, R5, R7, R8 and R9 are closed and verified. R6 was closed on 2026-11-08. The checklist items that are still open are the ones the directive lists for the desktop shell: the avatar minimised controls and chat panel overflow, and the MCP form's remote and local field switching. |
| 22 Testing, quality gates | implemented and tested | `cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean, `cargo test --workspace` **720 passed, 0 failed, 2 ignored** after the WP-A checkpoint fixes. Per crate: router 88, voice 77, ui 56, hal 54, workspace 54, mcp 54, security 54, tasks 40, engine 36, migrate 34, rig 30, vision 31, installer 28, connectors 41, memory 25, core 13, py 4, plus 1 doc-test. Two live tests are `#[ignore]`d and run only on demand (`cargo test -- --ignored`): the router's NVIDIA NIM probe and chat, and the Rig engine's real prompt. One Windows Credential Manager test (`vault::tests::store_load_delete_round_trip`) is flaky under a fully parallel workspace run and passes on re-run and in isolation; it is recorded here rather than hidden. Gaps, named honestly: no end-to-end desktop UI test suite, no installer smoke test in CI, and no prompt-injection test. Hardware-dependent tests are labelled not run. |
| 23 Build status, reports, commit hygiene | implemented and tested | `BUILD_STATUS.md` (this file), `ARCHITECTURE.md`, `REFERENCE_ANALYSIS.md`, `INSTALLATION.md` and `THIRD_PARTY_NOTICES.md` are in the repository root. Commits are logical and buildable: `fbd4785` (engine readiness and `/doc`), `edabbec` (audit §10), `ed7e8a1` (installer). No credential, secret, local profile, analysis graph or binary is committed. |
| 24 Phased execution order | partially implemented | Phases 1, 1b, 2a, 2, 2b, 2c, 2d and 3 are complete and committed. WP-A (the walking skeleton) is complete and committed: the vault feeds the provider registry, the readiness truth is live, both engines share one canonical store, the engine router selects between them, manual model and effort selection are enforced, the approval gate is real for both engines, and the chat path runs end to end. WP-B to WP-I are not started. The C: cleanup of phase 10 is gated on the E: install passing its smoke tests, and the do-not-remove list applies: Hermes, OpenWork, REA, Ghidra, Java, Rust, MSVC, Node, Python, Ollama, and the legacy `E:\Xeloxy` tree. |
| 25 Final deliverables | partially implemented | Delivered and verified: the Rust-first desktop application installed on E: (1), the preserved human female nano-cube avatar rendering in a real browser (2), the dependency-aware Rust and PowerShell installer (11), and the five documents (12). Partially delivered: the workspace, Kanban, MCP and task interface (3), the OpenCode engine integration (4), the Rig engine adapter (4, built and tested but not yet reachable from a message), XELOXY-owned conversation history (5), the provider router with truthful connection status (7), the vision path without hardware capture (8), the voice path not wired to the UI (9), the Python extension boundary (10). Not delivered: the Kiri runtime integration (6), the verified release checksums (13), and the final report with screenshots (14). |

## Live verification, 2026-11-08

Run against the installed copy at `E:\XELOXY-Rust\app`, not a developer build.

| Check | Result |
|---|---|
| Installed CLI resolves the profile | `xeloxy.exe paths` → root `E:\XELOXY-Rust\profile`, source "the installed profile pointer (profile-path.txt)" |
| Installed CLI health | `xeloxy.exe doctor` → tier `full`, Intel Arc A380, Vulkan exercised |
| Installed app engine state | `model_ready`, `transport=legacy_compat`, `model=opencode/deepseek-v4.1-flash-free`, `provider_connected=true` |
| Engine version | 1.18.30, read from `/global/health` because `/api/health` carries no version |
| Live OpenAPI document | OpenAPI 3.1.0, 478,968 bytes, 162 paths, all 13 client endpoints present |
| WebView2 data location | `E:\XELOXY-Rust\cache\webview2\EBWebView`; `C:\Users\Sajjad\AppData\Local\com.xeloxy.desktop` absent |
| Profile writes | `board.redb`, `sessions.json` and `usage.json` under `E:\XELOXY-Rust\profile\config`; no XELOXY folder on C: |
| Apps and Features entry | `HKCU\...\Uninstall\XELOXY` present with all eight values |
| Start Menu shortcut | `…\Programs\XELOXY.lnk` → `E:\XELOXY-Rust\app\XELOXY Desktop.exe` |
| Probe sessions left behind | 0, after deleting the session the readiness check created |

## Blocked, and why

| Blocker | The exact cause |
|---|---|
| Live Slack OAuth | No Slack workspace credentials exist on this machine. |
| Webcam and capture hardware | No physical camera was exercised. The test is labelled hardware-dependent and not run. |
| Interactive browser visual confirmation | The browser control grant was denied in the earlier session. The later CDP probe over the release build did confirm the avatar renders, with 0 exceptions. |
| REA on the OpenWork NSIS PE | `unsupported_target`. The installed `app-dist` renderer was analysed instead, which is the application the person runs. |
| REA on the Hermes Python side | The REA graph covers the Electron shell. The Python core is covered by the source tree, and XELOXY leaves it alone. |
| Pure OpenCode v2 prompt route | The live sidecar returns HTTP 500 `UnknownError` on `POST /api/session/{id}/prompt`. The legacy route is used as an isolated, reported compatibility path. |
| Cold start after a rebuild | Once observed: the sidecar bound quickly but the last readiness rung (a real model request) ran longer than the 20 s startup timeout, so a healthy engine was reported `failed`, and the probe's own 120 s HTTP timeout made the failure surface late. Fixed: `startup_timeout_ms` now defaults to 90 000 so the timeout covers the model probe (`crates/xeloxy-engine/src/config.rs`), verified with a timed restart that reached `model_ready` in about 48 s. |
| Live check of the engine selection endpoint | The endpoint is new in this phase, and the installed copy at `E:\XELOXY-Rust\app` predates it. Its behaviour is covered by the crate tests, not by a live request. |
| WP-A live end-to-end chat run | Done. A real message went through the desktop app to the sidecar and back: the reply arrived as the answer text (not the reasoning), the agent steps showed `Engine: opencode`, the model and `Transport: legacy_compat`, and the activity feed recorded the run. Screenshot: `docs/screenshots/wp-a-1280x720.png`. |
| WP-A checkpoint screenshots | Done for the walking skeleton: real Tauri WebView2 captures at 1280x720, 1000x700 and 800x600 plus a minimize/restore proof (`docs/screenshots/wp-a-*.png`). Known layout issues at the two narrower sizes (the composer input collapses, the minimised avatar overlaps the reply, the top bar overflows) are recorded for WP-B, which owns the UI redo. The remaining acceptance states (approval card, model picker menu, effort menu, MCP sheet, empty and error states) are WP-B acceptance shots, because the inline approval card and the side sheet do not exist yet. |
| Reasoning effort on the OpenCode path | The sidecar exposes no documented contract for passing a reasoning effort into a provider call, and its `ModelRef.variant` is a different concept. The effort is recorded in the run binding and the Rig path maps it natively; the OpenCode path will show a visible notice in the UI rather than pretend to honour it. |

## WP-A: the walking skeleton

The package that makes the application work end to end before any UI work.
Every row carries the evidence behind it.

| WP-A item | Status | Evidence |
|---|---|---|
| 1 Vault to provider registry | implemented and tested | `ProviderRegistry::credential_name` and `resolve_credentials` (`crates/xeloxy-router/src/registry.rs`) read the provider keys from the vault at startup and on credential change. `connect_provider` and `disconnect_provider` in `crates/xeloxy-ui/src/lib.rs` store and remove the `Credential` in the vault and audit both events. Keys are never logged; only masked values are. 4 registry tests and 4 UI wiring tests. |
| 2 Readiness truth | implemented and tested | `crates/xeloxy-ui/src/readiness.rs` `assess()` and the `app` block of `/api/status`. `server_version` and `api_compat` are read live from the sidecar (`crates/xeloxy-engine/src/supervisor.rs:407-420`, `api_health()` with a `global_health()` fallback). The empty-profile cases are covered: `the_rig_path_needs_a_provider`, `the_rig_path_needs_a_model`, `auto_reports_the_missing_provider_when_the_engine_is_fine`. |
| 3 One canonical store for both engines | implemented and tested | `crates/xeloxy-tasks/src/conversation.rs` and `store.rs` on redb, with the legacy `sessions.json` imported once. Both engines write conversations, tasks, events and the run-id mapping here; the adapters own no persistence. `RunBinding.engine_session` carries the engine's own session id as adapter metadata. 40 tests in `xeloxy-tasks`. |
| 4 Engine router | implemented and tested | `crates/xeloxy-ui/src/engine_router.rs`: `EngineSelection` and `select(EngineChoice, Readiness, rig_ready)`. An explicit choice is never moved; Auto falls back only when it must and records `fallback: true` with the reason. 4 tests. |
| 5 Manual model and effort selection | implemented and tested | `GET /api/models` and `POST /api/models/select` validate that the model is connected and that the model accepts the effort level (`ModelDefinition::accepts_effort`, `crates/xeloxy-core/src/types.rs:287`), then persist `routing_mode`, `preferred_model`, `preferred_provider` and `preferred_effort`. The chat path re-validates the effort and refuses with a plain-language error when the model does not accept it (`crates/xeloxy-ui/src/chat.rs`). The Rig adapter maps the effort to each provider's native option (`effort_params` in `crates/xeloxy-rig/src/engine.rs`). |
| 6 Real approval gate | implemented and tested | `crates/xeloxy-ui/src/approval_bridge.rs` maps a tool action to a capability, asks the shared `ApprovalHub`, and replies to the sidecar. The Rig path asks the same gate. The HTTP surface is `GET /api/approvals`, `POST /api/approvals/{id}`, `GET /api/approvals/grants` and `POST /api/approvals/revoke`. 6 bridge tests plus the UI route tests. |
| 7 Chat path end to end | implemented and integration-tested | `crates/xeloxy-ui/src/chat.rs` `handle()`: resolve the model, select the engine, run OpenCode or Rig, append the user and assistant messages, bind the run, and emit the avatar events. Proven live through the desktop app: a real question got a real answer with the engine, model and transport shown in the agent steps, and the run landed in the activity feed. The reply extractor now walks the sidecar's `parts[]` and accepts only `type == "text"`, so the model's reasoning is no longer spoken as the answer (`extract_reply` in `crates/xeloxy-engine/src/client.rs`, 3 tests). Chat and voice are separated: the text path never speaks, and only the mic paths pass `spoken = true` (`askAgent`/`sendPrompt` in `crates/xeloxy-ui/src/assets/app.js`). The SAPI voice profile reports `female`, and the SAPI helper picks a female voice first, because the avatar is a young woman (`crates/xeloxy-voice/src/tts.rs`, `discovery.rs`). |

### WP-A checkpoint evidence

Captured from the real Tauri WebView2 window (driven over the Chrome
DevTools Protocol, because UIA cannot see web content) while the app ran
against `E:\XELOXY-Rust\profile-wpa`:

| Shot | What it shows |
|---|---|
| `docs/screenshots/wp-a-1280x720.png` | The full three-column layout with a live conversation: the question and the answer in the chat panel, the agent steps (`Engine: opencode`, the model, `Transport: legacy_compat`), the green engine pill, `Ready to answer` in the system status, the detected GPU, and the real activity feed. |
| `docs/screenshots/wp-a-1000x700.png` | The narrow layout: the middle status column drops out, the chat takes the centre. Known issue for WP-B: the composer input collapses to a sliver. |
| `docs/screenshots/wp-a-800x600.png` | The narrowest layout. Known issues for WP-B: the minimised avatar overlaps the reply, the composer collapses, the top bar overflows. The window minimum was lowered to 640x480 so this size is reachable (`crates/xeloxy-desktop/src/main.rs`). |
| `docs/screenshots/wp-a-restore.png` | After a real minimise and restore cycle (`IsIconic` true, then false): the app comes back intact with its geometry. |

Fixes made while producing this evidence, each covered by tests:

* The sidecar reply extractor accepts only `text` parts, so the model's
  reasoning is no longer shown or spoken as the answer.
* Chat and voice are separated: the text path never speaks; only the mic
  paths do.
* The SAPI voice profile reports `female` and the helper picks a female
  voice first.
* The engine startup timeout now covers the model probe (90 s), so a
  slow first model answer no longer reports the engine as failed.

## The next packages

WP-B next: the UI shell redo and the avatar, against `docs/UI_SPEC.md`,
which is the source of truth for every UI package. The spec is stored
verbatim in `docs/UI_SPEC.md`; the design decisions taken under its
section 11 mandate are logged in `docs/UI_DECISIONS.md`.

Each package ends with fmt, clippy, the workspace tests, one logical
commit and a record in `BUILD_STATUS.md`. Phases 2b, 2c, 2d and 3 are
done, and WP-A is done: the Rig adapter is committed, the Python audit
classified every Python reference and removed one accidental dependency,
the NVIDIA NIM credential was verified in the vault with both live tests
passing, REA extracted both reference applications, and the application
now runs a message through a selected engine into one canonical store
behind a real approval gate.

One item from WP-A is carried forward: the OpenCode path records the
chosen effort in the run binding but cannot pass it to the sidecar
provider call, because the sidecar exposes no documented contract for
reasoning effort. The UI must show that as a visible notice rather than
ignore it silently.

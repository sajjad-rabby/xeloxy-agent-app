# XELOXY build status

Date: 2026-11-08
Revision: `ed7e8a1` (branch `wip/phase0-2026-11-07`, clean tree)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* sections 23 and 25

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
| 3 REA of Hermes and OpenWork | partially implemented | The installed trees were inspected directly and the findings are in `REFERENCE_ANALYSIS.md`. REA itself is **blocked** for both targets: the OpenWork NSIS PE returns `unsupported_target`, and the Hermes full-bundle graph times out at 300 s with `provider_timeout`. The analysis therefore rests on the installed files, not on a REA graph. |
| 4 Product identity and architecture | implemented and tested | `ARCHITECTURE.md` describes the crate map, the engine adapter, the profile ownership, the Python and Kiri boundaries, and the hotkey decision. The human female nano-cube face is preserved: the likeness source is `assets/avatar/portrait.jpg`, and the generic 2D face was removed rather than substituted. No visible "Powered by OpenCode" string; the engine is named "XELOXY Agent Engine". |
| 5 Engine-agnostic conversation, data ownership | partially implemented | The profile owns the history: transcripts live in `profile/config/sessions.json` and survive a restart (audit §9.4). The router is engine-agnostic and the model picker lists the models of the connected providers (`GET /api/models`, audit §9.3). Not done: the engine's own session list is still visible in the interface, and the conversation panel is not yet bound to the task centre. |
| 6 OpenCode integration and ZEN auth | partially implemented | The engine works end to end and the readiness ladder proves it: live `model_ready`, `transport=legacy_compat`, `model=opencode/deepseek-v4.1-flash-free`, `version=1.18.30`, `api_compat="OpenAPI 3.1.0, all 13 client endpoints documented"`. The v2 prompt route (`POST /api/session/{id}/prompt`) returns HTTP 500 `UnknownError` on the live sidecar, so the legacy route is used as an isolated compatibility path and reported as such. OpenCode ZEN auth is **not implemented**. |
| 7 Rig integration | partially implemented | The `xeloxy-rig` crate exists and is tested (28 tests plus one ignored live test). It builds a Rig model from XELOXY's own provider definition and the vault key, gates every tool call through XELOXY's permission model and audit log before the tool runs, bridges XELOXY's MCP capabilities into Rig tools, keeps no store of its own, and binds the Rig run id to the XELOXY task and conversation ids. The engine choice is explicit (`auto`, `opencode`, `rig`) and is reported in the telemetry. A live provider call has been made through it: the ignored test `live_nvidia_nim_runs_a_real_prompt_through_rig` ran a real prompt on `nvidia-nim/nemotron-3.5-lightning` over HTTPS in 3417 ms and got the answer `ready`, with the run id bound. Not done: the chat path still runs every message on OpenCode, so the Rig engine is reachable from the crate and the API but not yet from a message. |
| 8 Rust-first hybrid audit and repair | partially implemented | Phases 1, 1b, 2a, 2, 2b, 2c and 2d are done and committed (`7ef2679` through the phase 2c commit). R1 to R9 are recorded with their fixes; R6 (the smoke residue in the repository) was closed on 2026-11-08 by removing the gitignored `.xeloxy\` folder after listing its five files. Phase 3 (the REA analysis) is not done. |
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
| 22 Testing, quality gates | implemented and tested | `cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean, `cargo test --workspace` **660 passed, 0 failed** at `4924ae1`. Per crate: router 84, voice 77, hal 54, workspace 54, mcp 54, security 49, connectors 41, engine 34, migrate 34, tasks 30, vision 31, installer 28, rig 28, memory 25, ui 23, core 9, py 4, plus 1 doc-test. Two live tests are `#[ignore]`d and run only on demand (`cargo test -- --ignored`): the router's NVIDIA NIM probe and chat, and the Rig engine's real prompt. Gaps, named honestly: no end-to-end desktop UI test suite, no installer smoke test in CI, and no prompt-injection test. Hardware-dependent tests are labelled not run. |
| 23 Build status, reports, commit hygiene | implemented and tested | `BUILD_STATUS.md` (this file), `ARCHITECTURE.md`, `REFERENCE_ANALYSIS.md`, `INSTALLATION.md` and `THIRD_PARTY_NOTICES.md` are in the repository root. Commits are logical and buildable: `fbd4785` (engine readiness and `/doc`), `edabbec` (audit §10), `ed7e8a1` (installer). No credential, secret, local profile, analysis graph or binary is committed. |
| 24 Phased execution order | partially implemented | Phases 1, 1b, 2a, 2 and 2b are complete and committed. Phases 2c, 2d, 3 and 4 to 11 are not started. The C: cleanup of phase 10 is gated on the E: install passing its smoke tests, and the do-not-remove list applies: Hermes, OpenWork, REA, Ghidra, Java, Rust, MSVC, Node, Python, Ollama, and the legacy `E:\Xeloxy` tree. |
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
| REA on the OpenWork NSIS PE | `unsupported_target`. The installed `app-dist` was used as the reference instead. |
| REA on the Hermes full bundle | `provider_timeout` at 300 s. The analysis is partial. |
| Pure OpenCode v2 prompt route | The live sidecar returns HTTP 500 `UnknownError` on `POST /api/session/{id}/prompt`. The legacy route is used as an isolated, reported compatibility path. |
| Cold start after a rebuild | Once observed: the sidecar took more than 20 s to bind its port, and the ladder reported `failed` with that reason. The next launch bound instantly. The failure path behaved as designed. |
| Live check of the engine selection endpoint | The endpoint is new in this phase, and the installed copy at `E:\XELOXY-Rust\app` predates it. Its behaviour is covered by the crate tests, not by a live request. |

## The next phases

Phase 3 (the REA analysis and `REFERENCE_ANALYSIS.md`), then phases 4 to 11.
Each phase ends with fmt, clippy and the workspace tests, then one logical
commit and a record in `CONTINUATION_AUDIT.md`. Phases 2b, 2c and 2d are done:
the Rig adapter is committed, the Python audit classified every Python
reference and removed one accidental dependency, and the NVIDIA NIM credential
was verified in the vault with both live tests passing.

One item from phase 2b is carried forward: the chat path still sends every
message to OpenCode. The Rig engine is built, gated and tested, and the engine
choice is settable, but no message has been routed to it yet.

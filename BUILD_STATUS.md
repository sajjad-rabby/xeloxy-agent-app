# XELOXY — Build Status and Final Report

Date: 2026-11-06
Revision: `c6495179869e78b8fc680b016ee7bd5c9300158f` (master, clean tree)
Directive: *XELOXY — Post-Build Audit, Workspace Expansion & Upgrade Directive* (§0–§16)

This document is the `BUILD_STATUS.md` required by §0 rule 6 and the final report
required by §16. Every status links to a commit, a test, a command output, or a
reproducible verification step. Nothing here is claimed without evidence, and
nothing blocked is reported as passed.

## The five statuses

Defined by §0 rule 6 and used verbatim in the matrix:

1. **implemented and tested** — the feature exists and has automated coverage.
2. **implemented but not integration-tested** — the code exists; the live end-to-end path was not exercised.
3. **partially implemented** — some of the section's requirements are done, others are not.
4. **not implemented**
5. **blocked** — a missing credential, tool, or platform capability prevents completion; the exact blocker is named.

## Feature matrix

| Section | Status | Evidence |
|---|---|---|
| §0 Operating rules | followed | Honest reporting throughout; baseline preserved as commit `88fd52b`; every phase kept the build green (fmt, clippy, tests) before the next commit; no secrets in logs, fixtures, or this report. |
| §1 Baseline audit | implemented and tested | Baseline committed untouched as `88fd52b` (11 crates, 111 tests) before any change; claims in the old report were re-verified against the repository before work began. |
| §2 OpenCode engine | implemented and tested | Commit `af3f780`: four-rung engine readiness model and OpenCode v2 API client, 24 engine tests. Live sidecar detected at version 1.18.30 (`opencode.exe --version`); doctor reports the resolved sidecar path. |
| §3 Security, trust, user control | implemented and tested | Commit `af3f780`: credential vault, redaction, permission model, safe exec, audit log. 34 security tests, including `rejects_parent_traversal`, `redacts_nvidia_keys`, `redacts_bearer_headers`, `empty_command_is_rejected`, `blocked_executable_is_rejected`, `working_directory_outside_workspace_is_rejected`, `shell_requires_approval_when_not_granted`, `network_command_requires_network_approval`, `private_addresses_are_blocked_by_default`. Vault round-trip tests run against the real Windows Credential Manager. |
| §4 Durable tasks | implemented and tested | Commit `7abf1f8`: durable task engine on a redb store with checkpoints and crash recovery; 22 task tests. |
| §5 Workspace | implemented and tested | Commit `86ebab3`: project registry, file tree, diffs, sandboxed file operations, streaming terminal sessions, git service; 54 workspace tests. |
| §6 Vision | implemented and tested | Commit `70a1b73`: metadata-driven vision routing, image validation, privacy-aware capture; 31 vision tests. Webcam hardware capture is permission-gated and labeled a hardware-dependent test not run (no physical camera was exercised). |
| §7 Slack and MCP | implemented and tested (live Slack blocked) | Commit `a5ef4d6`: native Slack OAuth connector with scope and approval gates; MCP permissions, network policy, skill manifests. 41 connector tests and 48 MCP tests, including `an_http_server_without_a_network_policy_is_refused`. Live OAuth against a real Slack workspace is **blocked**: no Slack workspace credentials exist on this machine. |
| §8 Avatar | implemented and tested (visual confirmation blocked) | Commit `ad423ee`: nano-cube female agent face with expression states and viseme lip-sync, rendered with a vendored Three.js build (WebGL, bloom addon) served from `/assets/avatar/nanocube.js`; no CDN dependency. Unit and smoke tests pass. Real-browser visual confirmation is **blocked**: interactive browser control was denied in this session and headless captures do not settle while the SSE event stream holds the page open. |
| §9 Providers, router, usage | partially implemented | Catalog: 94 entries catalogued, 0 connected (catalogued does not mean connected). Local Ollama discovery verified live: `/api/providers/discover` registered 12 chat models from 13 discovered (embedding model excluded). Usage ledger verified live over real HTTP: a chat through Ollama recorded 37 prompt / 958 completion / 995 total tokens with `estimated_spend_usd: 0.0` after local models were priced at zero; failover recorded the failed first candidate. Classifier latency measured, not claimed: 661.3 µs mean, 680.6 µs p95 over 200 runs on 10,240-byte task descriptions (debug build). Circuit breakers, budgets, and distinct 401/402/429/5xx/timeout policies are tested (75 router tests). **Blocked:** live tests against two independent cloud providers — no provider API keys exist in this environment. |
| §10 Voice and speech | implemented and tested (local fallback correctly absent) | Commits `40ecf23` (TTS/STT pipeline with visemes) and `5dea3f3` (real-time session layer). 77 voice tests. All six §10 failure modes have runtime tests: device loss, permission denial, provider outage, malformed audio, cancellation, shutdown. The session layer separates capture, transcription and playback into tasks, uses a bounded drop-oldest ring buffer, an energy VAD with an adaptive noise floor, generation-tagged playback for barge-in, and a capture loop paced to the audio clock so no lock or I/O blocks the real-time path. Local fallback is not claimed because no local STT/TTS runtime (whisper.cpp, piper) is installed — per §10 it may only be provided when installed and verified. The session layer is not yet wired into the browser UI endpoints (the browser path uses getUserMedia directly); it is the prepared path for a native shell. |
| §11 Memory, skills, storage, migrations | implemented and tested | Commits `b8e1bf2` (memory data governance), `82eeab4` (a generated or imported skill can no longer grant itself permissions), `5cb5e34` (migration importers with a published support matrix). The existing BM25 + JSON graph store was preserved as the directive required. 23 memory tests, 34 migrate tests. |
| §12 Hardware abstraction, governor | implemented and tested | Commits `3d4a9b3` and `51f708d`. The doctor distinguishes detected adapter, available graphics API, selected inference backend, and exercised backend, and only the exercised backend may be called GPU-accelerated. Budgets come from what the runtime itself reported (6042/5325 MiB from the Ollama log), not from the nominal 6144 MiB. Thread pools 2 interactive / 6 inference / 2 background; tier full. 54 hal tests. A regression found and fixed today: a log containing bytes that are not valid UTF-8 used to erase the exercised-backend evidence; the log is now decoded lossily and the measured budgets return (verified live). |
| §13 Windows desktop and deliverables | partially implemented | Done and verified: portable distribution (below), developer launchers with readiness wait and clean shutdown, loopback-only binding proven, WebView2 runtime detection (156.0.4314.58, per-machine registry), configuration template, LICENSE. **Blocked:** Tauri v2 shell and `XELOXY-Setup.exe`/MSI — the toolchain is x86_64-pc-windows-gnu only (no MSVC target installed, no MSVC link.exe), and no installer toolkit (WiX, NSIS, Inno) is installed. These are recorded as blocked, not passed. |
| §14 Tests and release gates | partially implemented | Green: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check --workspace`, `cargo test --workspace` (525 passed). Covered by suites: provider catalog/failover, security, durable tasks, MCP transport, Slack OAuth mocks, vision, avatar smoke, voice failure modes, memory, migrations. Gaps, named honestly: no end-to-end desktop UI tests (no desktop shell exists yet), no installer smoke tests (no installer exists), and no prompt-injection test. Hardware-dependent tests (webcam capture) are labeled not run. |
| §15 Phased execution order | implemented and tested | All 12 phases executed in dependency order, each committed with a green build: baseline `88fd52b`, engine/security `af3f780`, tasks `7abf1f8`, workspace `86ebab3`, voice pipeline `40ecf23`, vision `70a1b73`, connectors/MCP `a5ef4d6`, avatar `ad423ee`, storage/memory/skills/migrations/usage `82eeab4`–`ba72650`, hardware `3d4a9b3`, voice session `5dea3f3`, packaging `0d90798`. |
| §16 Final report | this document | See below. |

## Final report (§16)

### Revision and build environment

- HEAD: `c6495179869e78b8fc680b016ee7bd5c9300158f`, branch `master`, working tree clean.
- 17 commits since the baseline commit `88fd52b`.
- Toolchain: rustc 1.99.1 (58cf8f9c3 2026-10-13), cargo 1.99.1, target x86_64-pc-windows-gnu.
- OS: Windows (build served and tested on this machine), AMD Ryzen 5 5600, 16 GB RAM, Intel Arc A380.

### OpenCode engine

- Sidecar binary: `C:\Users\Sajjad\AppData\Local\Programs\@openworkdesktop\resources\sidecars\opencode.exe`, version **1.18.30** (`opencode.exe --version`).
- The engine client speaks the OpenCode v2 API and gates readiness in four rungs (process reachable, authenticated API ready, session capable, fully ready). The rung logic and its API contract are covered by 24 engine tests.
- Precise terms: the sidecar is detected and its version is read; the four rungs are unit-tested. A live authenticated round-trip against the running sidecar was not re-verified in this final session and is listed under next steps.

### Crate inventory and test totals

16 workspace crates, **525 tests passing** (524 unit + 1 doc-test), zero failures:

| Crate | Tests | | Crate | Tests |
|---|---|---|---|---|
| xeloxy-core | 0 | | xeloxy-migrate | 34 |
| xeloxy-hal | 54 (+1 doc) | | xeloxy-security | 34 |
| xeloxy-router | 75 | | xeloxy-tasks | 22 |
| xeloxy-voice | 77 | | xeloxy-ui | 3 |
| xeloxy-vision | 31 | | xeloxy-py | 4 |
| xeloxy-engine | 24 | | xeloxy-connectors | 41 |
| xeloxy-mcp | 48 | | xeloxy-workspace | 54 |
| xeloxy-memory | 23 | | xeloxy (CLI) | 0 |

(xeloxy-core is a shared-types crate with no test surface; the CLI binary's behaviour is exercised through the server and doctor commands.)

Gates, all green at HEAD: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check --workspace`, `cargo test --workspace`.

### Providers and models: tested vs requiring credentials

Actually tested live, on this machine, during the upgrade:

- **Ollama (local)**: discovery registered 12 chat models from 13 discovered; a real chat request succeeded through the router with full usage accounting (37 prompt / 958 completion / 995 total tokens; first call 33.9 s including model load into VRAM, second call 42.9 s for 995 tokens); failover was observed when a first candidate failed; local models priced at 0.0 USD.
- **Exercised backend**: the Ollama server log records `library=Vulkan` on the Intel Arc A380 with 5.9 GiB total / 5.2 GiB available, and the doctor reports the measured budgets from that record.

Requiring user credentials (blocked, not tested):

- Cloud providers generally: 94 catalog entries are metadata only. No API keys for any cloud provider exist in this environment, so the §9 requirement of live tests against two independent cloud providers is **blocked**. Nothing was claimed as connected.

### Vision inputs

- Uploaded image: validation and metadata-driven routing covered by 31 vision tests with fixtures.
- Screenshot: the capture module implements privacy-aware capture with explicit permission gating; covered by tests.
- Webcam: the permission-gated path is tested at the permission layer; no physical camera was exercised. This is a hardware-dependent test, labeled not run per §14.
- Which model processed a live vision request: no live vision inference was run in this final session; the routing layer selects among discovered models and its selection logic is tested.

### Hardware measurements

Test conditions: local machine, Windows, Ollama 0.40.14 running with the Arc A380 as the only discrete GPU, debug-build measurements unless stated.

- CPU: AMD Ryzen 5 5600, 6C/12T, 3501 MHz (doctor).
- RAM: 15.9 GB total, 7.8 GB available at doctor time.
- GPU: Intel Arc A380, driver 32.0.101.9150, Vulkan/DX12/OpenGL exposed; nominal 6144 MiB, runtime-reported 6042 MiB total / 5325 MiB available; budgets derived from the measured figures: 604 MiB reserved, 950 MiB avatar, 3771 MiB local models.
- Classifier latency (measured, 200 iterations, 10,240-byte descriptions, debug build): mean 661.3 µs, p50 657.5 µs, p95 680.6 µs, max 798.7 µs. The sub-5 ms figure in the old report was a claim; this is the measurement.
- Local chat latency: 33.9 s first call (includes loading the model into VRAM), 42.9 s second call producing 958 completion tokens (about 22 tokens/s for that model and context). No fixed tokens/s figure is promised; this is one model on one backend under these conditions.
- Avatar FPS: not measured. The governor allocates a 110,000-cube budget in the full tier; that is an allocation, not a rendered frame rate. Real-browser rendering measurement is blocked (see Screenshots).

### Security checks performed and limitations

Performed and tested:

- Credential storage in the Windows Credential Manager with round-trip tests against the real store; secrets are never logged, and `Debug` renderings of tokens and app configs are asserted to be redacted.
- Redaction of API keys (vendor-prefixed and registered arbitrary secrets), JSON secret keys, assignment shapes, and bearer headers.
- Path traversal rejection (`rejects_parent_traversal`).
- Safe process execution: empty commands rejected, blocked executables rejected, working directories outside the workspace rejected, shell and network commands gated behind explicit approval.
- SSRF posture: private addresses blocked by default with explicit user opt-in; MCP HTTP servers refused without a declared network policy.
- Audit logging of security-relevant actions (`security_context_redacts_and_audits`).
- Skill permission containment: a generated or imported skill cannot grant itself shell, filesystem, network, or connector permissions (`82eeab4`).

Limitations:

- No prompt-injection test exists yet.
- The permission model is enforced in Rust services; the browser UI is served on loopback only, and the loopback-only claim was verified by connection attempts (the LAN address 172.26.240.1 did not answer while 127.0.0.1 served).

### Windows artifacts

Produced and tested (portable path):

- `dist/XELOXY-portable.zip` — 4,904,720 bytes, SHA-256 `B4CBBC8A95C3A3BD9901761800D3032CF7634E65A1F2A6C2F56DDF3975012B81`
- `dist/XELOXY-portable/XELOXY.exe` — 15,275,553 bytes, SHA-256 `7310CC65D6D2FEAEFE5C8662862F7102D5DB05B94458A9B1BC08436DB221AD9D`
- Package contents: `XELOXY.exe`, `run_xeloxy.ps1`, `run_xeloxy.bat`, `.xeloxy/config/xeloxy.json` template, `LICENSE`, `README.txt`.
- Rebuild: `powershell -File packaging/windows/build-portable.ps1`.

Test results:

- First run from the package directory: service reached `/api/status` (version 0.1.0) after the launcher's readiness poll; browser opened.
- Loopback-only: the machine's LAN address (172.26.240.1) did not answer; 127.0.0.1 did.
- Upgrade: replacing `XELOXY.exe` in an existing package preserved the user's `.xeloxy` configuration (ui_port 4173 kept) and the new binary served with it.
- Clean shutdown: the launchers stop the service process on exit (`finally` block).
- Offline startup: the service starts without any provider connection; the provider directory reports 94 catalogued, 0 connected, and the UI remains usable.

Not produced (blocked): `XELOXY-Setup.exe` and an MSI. The Tauri v2 shell is also not produced. Blocker: the installed toolchain is GNU-only (rustup shows no MSVC target; no MSVC link.exe is available), and no installer toolkit (WiX candle/light, NSIS makensis, Inno iscc) is installed. WebView2 is present (156.0.4314.58) and the doctor reports it, so the prerequisite check exists for the future shell.

### Screenshots

**Blocked.** §16 asks for screenshots of the workspace, project files, task center, permissions/approval, provider directory, vision/camera consent, Slack connection, and the avatar. Two independent blockers:

1. Headless captures do not settle: the UI holds an SSE connection to `/api/events` open, so a headless browser never reaches the idle state screenshot tools wait for.
2. Interactive browser control was denied in this session, so no real-browser session could be driven.

Substitute evidence that was produced: served-asset checks (Three.js build, avatar module, portrait served at their routes), API responses for each panel's data, `node --check` on the frontend JavaScript, and the live doctor output quoted in this report. Visual confirmation in a real browser remains on the next-steps list.

### Known bugs, blocked items, deferred features, next steps

Bugs found and fixed during the final pass:

- A non-UTF-8 byte in the Ollama server log erased the exercised-backend evidence and reverted budgets to nominal values (`51f708d`, verified live after the fix).
- The two vault tests raced the machine-global Windows Credential Manager under parallel execution and failed one full workspace run (`c649517`, stable across repeated runs after the fix).

Blocked (with the exact missing input):

- Live cloud-provider tests (§9): needs API keys from the user.
- Tauri v2 shell, `XELOXY-Setup.exe`, MSI (§13): needs MSVC Build Tools and an installer toolkit.
- Screenshots and real-browser visual confirmation (§16): needs an interactive browser session.
- Live Slack OAuth (§7): needs a Slack workspace and app credentials.
- Webcam capture (§6): needs a physical camera.

Deferred by design, with the reason:

- Local STT/TTS fallback (§10): the directive permits a local fallback only when its runtime is installed and verified; none is installed, so none is claimed. The provider adapters are gated on availability.
- Voice session wiring into browser UI endpoints: the session layer is built and tested as the native-shell path; the browser path currently uses getUserMedia directly.

Safe next steps, in order:

1. Install MSVC Build Tools plus WiX (or NSIS), add the MSVC target, and produce the Tauri shell and installer; rerun the packaging smoke tests on Windows 11.
2. Supply two cloud provider API keys and run the §9 live-provider test suite.
3. Drive a real-browser session to capture the §16 screenshots and measure avatar rendering on the Arc A380.
4. Wire the tested voice session into the UI endpoints for the native shell.
5. Add a prompt-injection test to the security suite.

## Commit ledger

| Commit | Phase / scope |
|---|---|
| `88fd52b` | Baseline preserved (11 crates, 111 tests) |
| `af3f780` | §2/§3 engine readiness, OpenCode v2 client, vault, redaction, permissions, safe exec, audit |
| `7abf1f8` | §4 durable task engine (redb, checkpoints, crash recovery) |
| `86ebab3` | §5 workspace: registry, files, diffs, sandbox, terminal, git |
| `40ecf23` | §10 TTS/STT pipeline with lip-sync visemes |
| `70a1b73` | §6 vision routing, image validation, privacy-aware capture |
| `a5ef4d6` | §7 Slack OAuth connector, MCP permissions, network policy, skill manifests |
| `ad423ee` | §8 nano-cube avatar with expression states and visemes |
| `82eeab4` | §11 skill permission containment fix |
| `b8e1bf2` | §11 memory data governance |
| `5cb5e34` | §11 migration importers with support matrix |
| `ba72650` | §9 usage accounting, budgets, circuit breaking |
| `3d4a9b3` | §12 measured hardware layer and governor |
| `5dea3f3` | §10 real-time voice session with failure-mode tests |
| `0d90798` | §13 portable Windows distribution and desktop checks |
| `51f708d` | fix: non-UTF-8 log no longer erases exercised-backend evidence |
| `c649517` | fix: vault tests no longer race the OS credential store |

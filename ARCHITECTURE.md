# XELOXY architecture

Date: 2026-11-27
Revision: `ed5505b` (branch `wip/phase0-2026-11-07`)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* sections 4, 5, 6, 17, 18, 19

This document describes how the Rust application is put together, which parts are
adapters to something outside the repository, and where the boundaries sit. It
records the decisions that are not visible from the source alone, in particular
the three settings that keep XELOXY's engine separate from another installed agent application's sidecar
running on the same machine.

## The shape of the product

XELOXY is a Rust-first Windows desktop application. The core is Rust. Python is
an optional extension runtime, never the core. The application is two processes,
plus one helper on demand:

| Process | What it is | Lifetime |
|---|---|---|
| `xeloxy-desktop.exe` | the Rust shell: Axum server, WebView2 window, all product state | the whole session |
| `opencode2.exe` | the headless OpenCode V2 engine, a child process the shell supervises | started on demand, stopped with the shell |
| `xeloxy-computer.exe` | the native computer-use helper, one process per native lease | started on demand, reaped when its lease is released |

The Rig engine is the third path, and it is **not** a process: it runs inside
the Rust shell, in-process, through the same policy and the same store.

Everything the person sees and owns (projects, conversations, tasks, board,
memory, usage ledger, settings) lives in the Rust process and in the profile
directory. The engine is a tool the Rust process calls. It is not the product's
memory.

## The crates

Twenty-one crates. The counts are the real ones from a `cargo test --workspace`
run on 2026-11-27: 1,351 passed, 2 ignored, 0 failed, out of 1,353 in all.

| Crate | Responsibility | Tests |
|---|---|---|
| `xeloxy-core` | shared vocabulary, configuration, event bus, path resolution | 27 |
| `xeloxy-security` | credential vault, redaction, permission model, safe exec, audit log | 65 |
| `xeloxy-engine` | supervisor and client for the headless OpenCode server | 69 |
| `xeloxy-rig` | the Rig engine adapter: model, tool gating, telemetry, run ids | 43 |
| `xeloxy-router` | provider directory, autonomous router, usage ledger, budgets | 97 |
| `xeloxy-workspace` | projects, file tree, diffs, sandboxed file operations, terminal, git | 56 |
| `xeloxy-tasks` | durable task engine, checkpoints, crash recovery, task centre | 85 |
| `xeloxy-mcp` | MCP client and server hub, network policy, runtime-mutable registry | 75 |
| `xeloxy-connectors` | Slack OAuth connector, scopes, approval gates | 41 |
| `xeloxy-memory` | BM25 and JSON graph store, wiki, governance | 25 |
| `xeloxy-migrate` | importers for the setup folders of eight other agent platforms | 35 |
| `xeloxy-hal` | hardware detection, governor, budgets, tier | 58 |
| `xeloxy-vision` | image validation, metadata-driven routing, privacy-aware capture | 41 |
| `xeloxy-voice` | TTS and STT pipeline, visemes, real-time session layer | 82 |
| `xeloxy-computer` | the native Windows helper: capture, input, leases, cleanup | 45 |
| `xeloxy-disasm` | read-only PE/COFF disassembly core | 9 |
| `xeloxy-ui` | the local HTTP server, the browser UI, the API surface, the broker | 419 |
| `xeloxy-desktop` | the WebView2 shell that hosts the UI, the tray and the IPC | 21 |
| `xeloxy-py` | uv-managed Python runtime and plugin host | 4 |
| `xeloxy-installer` | the nine-stage installer, registry entry, uninstaller | 56 |
| `xeloxy` | the CLI (`xeloxy.exe`) | 0 |

`xeloxy-ui` carries the most because it is the boundary: the local API, the
browser interface, the computer broker, the engine router and the approval
bridge all meet there.

## The engine adapter

`xeloxy-engine` supervises the OpenCode sidecar and speaks its HTTP API. Three
settings decide how that conversation works, and each one has to be chosen
deliberately because another OpenCode sidecar is already running on this
machine.

### Port

The sidecar binds `127.0.0.1` on the port in `config.engine_port`, default
`4096`. The port is read from the profile configuration, so two profiles can
run two engines without colliding. Another installed agent application's sidecar uses its own port and
its own pipe; XELOXY never connects to it and never reads its configuration.

### Credentials

The shell generates a random password for the engine's HTTP server and stores
it in the Windows Credential Manager under the target
`opencode.server.password`. The password reaches the child process only as the
`OPENCODE_PASSWORD` environment variable of that process. It is never written
to a file, never put in a URL, and never logged. The inherited
`OPENCODE_SERVER_USERNAME` is removed from the sidecar's environment, so the
sidecar always authenticates as `opencode`.

The vault stores the blob as UTF-8 bytes, so any tool that reads it back (a
PowerShell `CredRead` check, for example) has to decode UTF-8. A UTF-16 read
returns half the characters and produces a false 401.


### Working directory

The engine's working directory is the workspace the person is working in. It
comes from the request, not from a constant.

This is the one setting where the legacy Python bridge sets a bad example.
`E:\Xeloxy\app\agent.py` launches another installed agent application's sidecar with
`WORKDIR = D:\Xeloxy`, which is the person's real working directory holding
their actual projects. XELOXY must not inherit that constant. The engine's
working directory is per request, and the default is the profile's own
workspace.

### The readiness ladder

The supervisor reports one of seven states, and each state names what has
actually been proven:

| State | What it proves |
|---|---|
| `stopped` | no engine process |
| `process_started` | the child process exists |
| `http_reachable` | the HTTP server answers |
| `api_authenticated` | the API accepted the credentials |
| `model_ready` | a real prompt was answered by a model |
| `degraded` | the engine works but something is wrong |
| `failed` | it did not come up, and the reason is recorded |

A reachable process is not readiness. An HTTP 401 is not readiness. Only the
fifth state means a model answered, and it is reached by sending the prompt
`Reply with the single word: ready.` and reading the answer back.

### The transport, reported honestly

The sidecar is the **OpenCode V2 engine**, and only V2. The app looks for
`opencode2`, reads the version from `GET /api/info`, and refuses to start on
anything that is not V2. The V1 `opencode` is a different program with a
different contract, and the compatibility shim that used to sit between the
two is gone.

The V2 contract is used as it is:

| Concern | How V2 does it |
|---|---|
| The configuration | The native V2 shape: `permissions` as an array of `{action, resource, effect}`, an `agents.xeloxy` entry with the system prompt, a `default_agent`, and one `providers` entry per provider with `package`, `settings.baseURL` and `settings.apiKey: "{env:XELOXY_PROVIDER_<ID>}"`. The models are keyed by the bare name and carry `modelID: "<provider>/<model>"`. |
| The provider package | `aisdk:@ai-sdk/openai-compatible`. The plain `@ai-sdk/openai` posts to the Responses API, which NVIDIA NIM does not serve. |
| The working directory | Every request carries `?location[directory]=<path>`. Without it the engine answers for a default location, so the app's own agents and permissions would not be the ones in play. |
| The agent | `POST /api/session/{id}/agent`. The agent named when the session is created is recorded, but its system prompt is not applied. |
| The answer | The global `GET /api/event` stream, not the reply to the prompt. The stream is opened **before** the message is sent, because a stream opened afterwards has already missed the answer. It carries every session's events, so only the events of the session being shown are read. |
| The server password | `OPENCODE_PASSWORD`, with the username always `opencode`. The inherited username is removed from the sidecar's environment. |

The live `/openapi.json` document is validated on every readiness check. The
client expects 14 endpoints; the live OpenAPI 3.1.0 document carries all of
them, and the summary is reported as `OpenAPI 3.1.0, all 14 client endpoints
documented`. A missing endpoint is a warning, not a failure, because the
document can change under a newer sidecar.

## The second engine

`xeloxy-rig` is a second engine, not a second product. It runs the same
tasks, through the same policy, with the same data, and it keeps no store of
its own.

| Concern | Where it comes from |
|---|---|
| the model | the router's provider catalogue and the vault's key |
| the tools | the MCP registry, through `CapabilityHub` |
| the permission | `PermissionSet` from `xeloxy-security` |
| the audit trail | `AuditLog` from `xeloxy-security` |
| the task and conversation ids | passed in, and reported back in the telemetry |

The gate is a Rig `AgentHook`. Rig asks to dispatch a tool, the hook maps the
tool to a XELOXY capability, asks `PermissionSet` what to do, writes the audit
entry, and either lets the tool run or refuses it. A tool that needs a person
and has no approval gate attached is refused, because a policy that needs a
person and has no person is a refusal.

The engine choice is explicit. `auto` keeps OpenCode primary, `opencode` and
`rig` name one, and a task may name its own engine. Nothing switches a running
task, and the telemetry records which engine ran, with which provider, model
and transport, and how long it took.

The Rig run id is bound to the XELOXY task id and conversation id in the
telemetry and in the audit entries, so a Rig run can be found from either side
without a second database.

## The profile and who owns the data

One profile directory holds everything the person owns. It is resolved in this
order:

1. `XELOXY_HOME`, if it is set.
2. `profile-path.txt`, next to the binary. The installer writes this file, so
   an installed copy finds its profile without any environment variable.
3. The working directory's `.xeloxy` folder, for a developer checkout.

The installed layout:

| Path | Holds |
|---|---|
| `%LOCALAPPDATA%\Programs\XELOXY` | the binaries, the install manifest, the profile pointer |
| `%LOCALAPPDATA%\XELOXY` | config, sessions, board, memory, usage ledger, logs |
| `%LOCALAPPDATA%\XELOXY-cache` | WebView2 data, other regenerable data |

The WebView2 user-data folder is set to `%LOCALAPPDATA%\XELOXY-cache\webview2`,
so running the installed application does not recreate
`C:\Users\Sajjad\AppData\Local\com.xeloxy.desktop`. The cache is named after
the profile rather than simply `cache`, so a profile that sits directly in a
shared folder never drops a generic `cache` folder there.

The program folder and the profile folder are both the person's own. They are
not inside `E:\XELOXY-Rust`, which holds the release artifacts, the shared
toolchains and the secrets, and is never an install location. The full map is
in [`docs/DEVELOPMENT_LAYOUT.md`](docs/DEVELOPMENT_LAYOUT.md).

The engine keeps its own session list. That list is the engine's working
state, not the product's history. XELOXY's conversations and tasks are stored
in the profile by the Rust process.

## The Python boundary

`xeloxy-py` manages a Python runtime through `uv` and hosts plugins. It is
four tests and a runtime manager today. The rule the directive sets is that
the core stays Rust: a Python extension may be offered to the person, and it
runs in its own process with its own permissions, but no product capability
depends on it. The legacy Python tree at `E:\Xeloxy` is a separate voice
assistant stack and is not part of this application.

The phase 2c audit confirmed the rule holds. Every Python reference in the
workspace is one of four kinds: the optional extension runtime (`xeloxy-py`),
two first-party voice helpers that have no Rust replacement yet (the Windows
SAPI voice through `pyttsx3` and the local `whisper` transcriber), a
diagnostic (`find_uv` in the doctor report), and detection-only installer
stages. No Python process sits in the control plane: the router, the MCP
supervisor, the task scheduler, the memory engine, the UI server and the
installer are all Rust. The audit also removed the one accidental dependency
it found: `xeloxy-ui` declared `xeloxy-py` without using it.

## The Kiri boundary

Kiri is an optional external container runtime. The installer detects it and
reports what it found. It never installs it, never starts it, and never
depends on it. On this machine Kiri is installed at
`C:\Users\Sajjad\AppData\Local\Kiri` with a Docker CLI and a WSL2 distribution
named `kiri`, and its Docker API pipe is not answering because Kiri is not
running.

## The global hotkey

The legacy Python bridge registers `Ctrl+Alt+Space` as a global wake hotkey
(`E:\Xeloxy\app\ui.py`, line 73). The Rust application registers no global
hotkey today.

If XELOXY takes a global hotkey, it cannot be `Ctrl+Alt+Space` while the
legacy bridge is running, because the `keyboard` library holds the chord
system-wide and the second registration will fail. The choice is either a
different chord or stopping the legacy bridge first. This is recorded here so
the decision is made once, deliberately, instead of discovered as a silent
failure.

## The install path

The installer is a Rust crate with a PowerShell bootstrapper in front of it.
The bootstrapper checks the machine and runs the installer; the installer does
the nine stages of the directive's setup flow and prints what each one found.
Nothing is downloaded behind the person's back. A missing WebView2 runtime is
reported with guidance, Kiri is only detected, and no provider credential is
written during setup.

The uninstaller separates four kinds of thing: the program files, the
person's own data, the logs and cache, and the external runtimes, which are
never touched. Removing the program does not remove the profile unless the
person asks for it.

## What is not built yet

The comparative analysis of other agent applications and the Python audit are not part of
this document because they are not implemented in this codebase. The NVIDIA NIM
live test is done: the vault credential was verified against the live endpoint,
and a real prompt ran through the Rig engine. `docs/BUILD_STATUS.md` carries the
status and the evidence for it.

The chat path now reaches both engines through `crates/xeloxy-ui/src/engine_router.rs`.
`auto` keeps OpenCode primary with a visible fallback to Rig when Rig is the one
that can serve the task; an explicit choice is never moved. The broker that owns
the native-helper leases lives in `crates/xeloxy-ui/src/computer_broker.rs`: one
helper process per native lease, a release only after confirmed child
termination, a bounded image store, and a fenced `claim_image`.

# XELOXY architecture

Date: 2026-11-08
Revision: `ed7e8a1` (branch `wip/phase0-2026-11-07`)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* sections 4, 5, 6, 17, 18, 19

This document describes how the Rust application is put together, which parts are
adapters to something outside the repository, and where the boundaries sit. It
records the decisions that are not visible from the source alone, in particular
the three settings that keep XELOXY's engine separate from the OpenWork sidecar
running on the same machine.

## The shape of the product

XELOXY is a Rust-first Windows desktop application. The core is Rust. Python is
an optional extension runtime, never the core. The application is two processes:

| Process | What it is | Lifetime |
|---|---|---|
| `XELOXY Desktop.exe` | the Rust shell: Axum server, WebView2 window, all product state | the whole session |
| `opencode.exe` | the headless OpenCode engine, a child process the shell supervises | started on demand, stopped with the shell |

Everything the person sees and owns (projects, conversations, tasks, board,
memory, usage ledger, settings) lives in the Rust process and in the profile
directory. The engine is a tool the Rust process calls. It is not the product's
memory.

## The crates

| Crate | Responsibility | Tests |
|---|---|---|
| `xeloxy-core` | shared vocabulary, configuration, event bus, path resolution | 6 |
| `xeloxy-security` | credential vault, redaction, permission model, safe exec, audit log | 49 |
| `xeloxy-engine` | supervisor and client for the headless OpenCode server | 34 |
| `xeloxy-router` | provider directory, autonomous router, usage ledger, budgets | 84 |
| `xeloxy-workspace` | projects, file tree, diffs, sandboxed file operations, terminal, git | 54 |
| `xeloxy-tasks` | durable task engine, checkpoints, crash recovery, task centre | 30 |
| `xeloxy-mcp` | MCP client and server hub, network policy, runtime-mutable registry | 54 |
| `xeloxy-connectors` | Slack OAuth connector, scopes, approval gates | 41 |
| `xeloxy-memory` | BM25 and JSON graph store, wiki, governance | 25 |
| `xeloxy-migrate` | importers for Dot, OpenWork and Laya/LAI setups | 34 |
| `xeloxy-hal` | hardware detection, governor, budgets, tier | 55 |
| `xeloxy-vision` | image validation, metadata-driven routing, privacy-aware capture | 31 |
| `xeloxy-voice` | TTS and STT pipeline, visemes, real-time session layer | 77 |
| `xeloxy-ui` | the local HTTP server, the browser UI, the API surface | 23 |
| `xeloxy-desktop` | the WebView2 shell that hosts the UI | 0 |
| `xeloxy-py` | uv-managed Python runtime and plugin host | 4 |
| `xeloxy-installer` | the nine-stage installer, registry entry, uninstaller | 28 |
| `xeloxy` | the CLI (`xeloxy.exe`) | 0 |

629 tests pass across the workspace at `ed7e8a1`.

## The engine adapter

`xeloxy-engine` supervises the OpenCode sidecar and speaks its HTTP API. Three
settings decide how that conversation works, and each one has to be chosen
deliberately because another OpenCode sidecar is already running on this
machine.

### Port

The sidecar binds `127.0.0.1` on the port in `config.engine_port`, default
`4096`. The port is read from the profile configuration, so two profiles can
run two engines without colliding. The OpenWork sidecar uses its own port and
its own pipe; XELOXY never connects to it and never reads its configuration.

### Credentials

The shell generates a random password for the engine's HTTP server and stores
it in the Windows Credential Manager under the target
`XELOXY/opencode.server.password`. The password reaches the child process only
as the `OPENCODE_SERVER_USERNAME` and `OPENCODE_SERVER_PASSWORD` environment
variables of that process. It is never written to a file, never put in a URL,
and never logged. The vault stores the blob as UTF-8 bytes, so any tool that
reads it back (a PowerShell `CredRead` check, for example) has to decode UTF-8.
A UTF-16 read returns half the characters and produces a false 401.

### Working directory

The engine's working directory is the workspace the person is working in. It
comes from the request, not from a constant.

This is the one setting where the legacy Python bridge sets a bad example.
`E:\Xeloxy\app\agent.py` launches the OpenWork sidecar with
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

The OpenCode v2 prompt route (`POST /api/session/{id}/prompt`) returns HTTP
500 `UnknownError` on the live sidecar, version 1.18.30. The legacy route
(`POST /session/{id}/message`) answers normally.

XELOXY therefore uses the legacy route as an isolated compatibility path and
reports it as such. The status carries `transport: legacy_compat` and the
reason carries the engine's own error reference. The product does not claim a
pure v2 path while quietly routing through v1, and the compatibility path is
opt-in rather than the default for every request.

The live `/doc` document is validated on every readiness check. The client
expects 13 endpoints; the live OpenAPI 3.1.0 document carries all of them, and
the summary is reported as `OpenAPI 3.1.0, all 13 client endpoints documented`.
A missing endpoint is a warning, not a failure, because the document can
change under a newer sidecar.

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
| `E:\XELOXY-Rust\app` | the three binaries, the install manifest, the profile pointer |
| `E:\XELOXY-Rust\profile` | config, sessions, board, memory, usage ledger, logs |
| `E:\XELOXY-Rust\cache` | WebView2 data, other regenerable data |

The WebView2 user-data folder is set to `E:\XELOXY-Rust\cache\webview2`, so
running the installed application does not recreate
`C:\Users\Sajjad\AppData\Local\com.xeloxy.desktop`. Verified after the install
of 2026-11-08: the folder does not exist and the cache directory does.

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

The Rig adapter, the NVIDIA NIM live test, the REA analysis of Hermes and
OpenWork, and the Python audit are not part of this document because they are
not implemented. `BUILD_STATUS.md` carries their status and the evidence for
it.

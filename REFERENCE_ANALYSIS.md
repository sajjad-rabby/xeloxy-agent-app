# Reference analysis: Hermes and OpenWork

Date: 2026-11-08
Revision: `ed7e8a1` (branch `wip/phase0-2026-11-07`)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* section 3

This document records what the two reference installations are, what XELOXY
takes from them, and what it leaves alone. The directive asks for a REA
analysis of both.

## How the analysis was done, and what it could not do

REA could not extract either target. The OpenWork NSIS installer PE returns
`unsupported_target`, and the Hermes full-bundle graph times out at 300 s with
`provider_timeout`. Both are recorded as blocked in `BUILD_STATUS.md`.

The analysis therefore rests on the source trees, which are cached under
`.research_cache/` and were read directly:

| Tree | Path | What it is |
|---|---|---|
| Hermes | `.research_cache/hermes-agent` | the full source, with its `.git` history |
| OpenWork | `.research_cache/openwork` | the full source, with its `.git` history |

The OpenCode engine's live OpenAPI document is cached alongside them at
`.research_cache/opencode-1.18.30-openapi.json`.

## Hermes

### What it is

A Python agent platform from Nous Research, MIT licensed
(`Copyright (c) 2025 Nous Research`). It requires Python 3.11 to 3.14 and
manages its environment with `uv` through its own `pm` tool manager.

### Its shape

The repository is large and organised by concern:

| Area | What lives there |
|---|---|
| `hermes_state_*.py` | about 60 modules covering sessions, messages, usage, WAL, FTS search, compaction, timeline, todo, terminal, media, identity, repair |
| `hermes_cli`, `hermes_platform` | the command line and the platform layer |
| `agent`, `gateway`, `tui_gateway` | the agent loop and its gateways |
| `apps/desktop`, `apps/bootstrap-installer` | an Electron desktop app and a bootstrap installer |
| `web`, `ui-tui` | the web and terminal interfaces |
| `plugins`, `skills`, `optional-mcps`, `plugin-catalog` | the extension surfaces |
| `providers`, `cron`, `pm`, `native`, `acp_adapter` | providers, scheduling, tooling, native helpers, the Agent Client Protocol adapter |
| `evals`, `tests`, `tests-js` | the test suites |

### Its Windows path

`setup-hermes.ps1` is the developer entry point. It
stages a pinned `uv` from `pm/lock.json` with a SHA-256 check, uses `uv` to
install a bootstrap interpreter, then hands over to `python -m pm.cli install`,
which owns the final interpreter and the tool store. `docker-compose.windows.yml`
covers the container path.

### What XELOXY takes

The idea of a pinned, checksum-verified tool store is worth having, and
XELOXY's installer already half has it: stage 2 verifies the package by
SHA-256. The Python runtime stage (stage 7) should follow Hermes and pin the
interpreter it stages rather than accepting whatever `uv` resolves. That is a
change to make in phase 2c, not code to copy.

The split of the state layer into one module per concern is a good shape, but
XELOXY's state is already split by crate (`xeloxy-tasks`, `xeloxy-memory`,
`xeloxy-workspace`), so there is nothing to port.

### What XELOXY leaves alone

The Python core. Hermes is a Python application
and XELOXY is a Rust application; the directive forbids replacing Rust core
functionality with Python. The Electron desktop shell is also left alone:
XELOXY's shell is Tauri v2, which gives a smaller binary and uses the
WebView2 runtime already present on the machine.

## OpenWork

### What it is

A TypeScript monorepo from Different AI, Inc. It uses pnpm
11.4.0, Node 24.22.1, and Turborepo.

### Its licence, and the boundary it draws

The root `LICENSE` is MIT for
everything outside the `/ee` directory. The `/ee` directory is under the
OpenWork Enterprise Edition License, which requires a subscription for
production use, with two exceptions: production use by an organisation of up
to five users excluding the Enterprise Features, and internal evaluation for up
to thirty days from first deployment.

That boundary decides what can be adopted. Anything under `/ee`, and the
`enterprise-mcp-client`, `enterprise-mcp-mock-server` and `free-auto`
packages, is off limits for XELOXY without a subscription. Everything else is
MIT and can be read, learned from, and adapted with attribution.

### Its shape

Thirty-five packages and four applications:

| Area | Packages |
|---|---|
| Surfaces | `ui`, `app`, `desktop`, `review`, `server`, `freestyle` |
| Agent runtime | `world`, `headless-threads`, `codemode`, `opencode-plugin`, `openwork-bootstrap` |
| Capability | `documents`, `workbook`, `presentation`, `computer-use`, `browser-tabs`, `calendar`, `email` |
| Integration | `connect-link`, `mcp-apps`, `openwork-ui-mcp`, `remote-sessions`, `enterprise-mcp-client` |
| Execution | `sandbox`, `sandbox-daytona`, `sandbox-freestyle`, `sandbox-differently` |
| Support | `sdk`, `types`, `features`, `paths`, `install-config`, `docs`, `evidence-provider`, `daytona-evidence`, `free-auto`, `world` |

The desktop application is Electron, with `electron-builder` configurations for
the cloud, demo, and enterprise variants.

### What XELOXY takes

The `mcp-apps` idea is the strongest one. An MCP App is a tool that carries its
own interface, so the interface opens beside the conversation instead of
forcing the person into a settings form. XELOXY's MCP hub is a server and
client with a permission model, and it has no interface of its own. The App
concept is the natural next step for the MCP work in phase 4.

The `codemode` package is the closest thing in either tree to the local agent
intelligence the directive asks for in section 12, and it is worth reading
before that phase is designed.

The `headless-threads` package is a reference for the task centre, where
XELOXY's `xeloxy-tasks` already has durable tasks and checkpoints.

The `paths` package is a reminder of a problem XELOXY has already solved
differently. OpenWork resolves paths through its own package; XELOXY resolves
them through `XELOXY_HOME`, then `profile-path.txt` beside the binary, then
the working directory's `.xeloxy`. The installed copy has to find its profile
with no environment variable set, which is why the pointer file exists.

The `install-config` and `openwork-bootstrap` packages are a reference for the
installer stages, and the `evidence-provider` package is a reference for how
the audit records evidence.

### What XELOXY leaves alone

The Electron shell, the Turborepo and pnpm
toolchain, the remote sandbox providers (Daytona, Freestyle, Differently),
which are hosted services XELOXY has no account with, and everything under
`/ee`.

## Rig

Rig is not a reference installation. It is a dependency, and it is the
framework under the second engine.

| | |
|---|---|
| What it is | a Rust framework for building agents, with providers, tools, hooks and a serialisable run |
| Version | 0.46.0 |
| Licence | MIT, `Copyright (c) 2024 Playgrounds Analytics Inc.` |
| Where it came from | `https://github.com/0xPlaygrounds/rig` |

The source was read before anything was written, because the directive asks
for the real APIs to be inspected first. Four findings shaped the adapter.

| Finding | What it changed |
|---|---|
| `AgentHook::on_dispatch` sees every tool call before it runs | the permission gate is a hook, not a wrapper around each tool |
| a denial of kind `Cancelled` cancels the run, any other kind becomes the result the model sees | the denial uses `ErrorKind::Denied`, so the model is told the tool was refused |
| a run gets one turn by default | the adapter asks for eight, because a task that calls a tool needs more than one |
| a completed run does not hand back its `AgentRun` | the caller stores the run, and the adapter never keeps a store of its own |

## The adoption decisions

| Reference | Decision | Reason |
|---|---|---|
| Hermes `pm` pinned, checksum-verified tool store | adopt the idea | The Python runtime stage should pin what it stages. Hermes proves the pattern on Windows. |
| Hermes `hermes_state_*` decomposition | no action | XELOXY's state is already split by crate. |
| Hermes Python core | reject | The directive requires a Rust core. |
| Hermes Electron shell | reject | XELOXY's shell is Tauri v2 and the WebView2 runtime is already installed. |
| OpenWork `mcp-apps` | adopt the idea | An MCP tool that carries its own interface fits the MCP work in phase 4. |
| OpenWork `codemode` | read before phase 12 | It is the nearest reference for local agent intelligence. |
| OpenWork `headless-threads` | read as a reference | The task centre already exists in Rust; the reference is for the design, not the code. |
| OpenWork `paths` | no action | XELOXY's own resolution is already better for an installed copy. |
| OpenWork `install-config`, `openwork-bootstrap` | read as a reference | The installer stages are already implemented; the reference is for the remaining stages. |
| OpenWork `evidence-provider` | read as a reference | The audit already records evidence in a consistent shape. |
| OpenWork Electron shell, Turborepo, pnpm | reject | A Rust workspace with Cargo is the right build for this product. |
| OpenWork remote sandbox providers | reject | Hosted services with no account on this machine. |
| OpenWork `/ee` and the enterprise packages | reject | The EE licence requires a subscription for production use. |

## What this analysis does not cover

The REA graph of the Hermes bundle, which timed out, and the REA extraction of
the OpenWork installer, which is not a supported target. Both are recorded as
blocked. The analysis above is complete for the source trees and says nothing
about the compiled installers.

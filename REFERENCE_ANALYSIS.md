# Reference analysis: Hermes and OpenWork

Date: 2026-11-09
Revision: `07384c5` (branch `wip/phase0-2026-11-07`)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* section 3

This document records what the two reference installations are, what XELOXY
takes from them, and what it leaves alone. The directive asks for a REA
analysis of both.

## How the analysis was done, and what it could not do

REA extracted both targets. The command that works for an Electron
application is `analyze-javascript-application`, which takes an ASAR or an
extracted application directory and returns a `JavaScriptApplicationGraph`
with typed nodes, SHA-256 digests and per-observation provenance.

| Target | Command input | Evidence id | Nodes | Output |
|---|---|---|---|---|
| Hermes | `resources/app.asar` (8.8 MB) | `ev_f16f1af5dd5d498f5cc129cb560e7a4c0a5ff3c346e5fa3bf34404830b8f31f4` | 11,456 | `research/hermes-openwork/hermes-extract.md` |
| OpenWork | `resources/app-dist` (extracted renderer) | `ev_8cb71c37a23164dadc6b8ef320d8f185fa092386507a09aa8b24916f9c2cad17` | 1,520 | `research/hermes-openwork/openwork-extract.md` |

The root digests are `ee2217011e79985a45d01eedfd8dc941803b172da1092dc2a9f420ad12a20120`
for the Hermes ASAR and
`e8dbf50896148eec6d57c9353a208329bd0ef8b19a6dc4a80e98c8ecbd025190`
for the OpenWork renderer directory. Neither run reported an integrity
contradiction. The full graphs are 245 MB and 383 MB, so they are kept out of
git and only the summaries are committed.

The earlier attempt that timed out was the full-bundle graph, not this
command. The ASAR is the right unit of work for an Electron application, and
it is the same application the user runs.

Two things are still not covered. The OpenWork installer PE
(`E:\LANDrop\openwork-win-x64-0.18.58.exe`) is an NSIS installer, which REA
does not support as a target, and the directive says not to spend unlimited
time on it when the installed renderer is available. The Hermes bundle as a
whole, including the Python side, is not a JavaScript application and is not
analysed by this command; the Hermes source tree covers that part.

The analysis also rests on the source trees, which are cached under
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

### What REA found in the installed Hermes app

The installed Electron shell is a single ASAR with 1,031 files and 48 MB of
content. The graph holds 7,283 JavaScript modules, 1,006 assets, 641 chunks,
19 source maps, 11 browser windows, 4 native addons and 3 packages.

The part that matters for XELOXY is the desktop surface. The renderer is
given one context bridge API, `hermesDesktop`, with 320 members, and the main
process answers 278 IPC channels. The channel names follow one convention,
`hermes:<domain>:<action>`, and the split is clean: the handlers live in
`dist/electron-main.mjs` and the renderer side in `dist/electron-preload.js`.

| Domain | What the channels do |
|---|---|
| `hermes:connections:*` | list, save, remove, test, probe, set primary, set last used, set launch mode, update all, update managed, OAuth login and logout |
| `hermes:connection-config:*` | get, save, apply, probe, test, OAuth login and logout |
| `hermes:bootstrap:*` | get, cancel, continue local, repair, reset, and an event stream |
| `hermes:cloud:*` | discover, login, logout, status, agent sign-in |
| `hermes:updates:*` | the update surface, with an update hold |
| `hermes:context-menu:*` | copy image, edit, spellcheck, guest add word |
| `hermes:backend:*` | exit and recycle |

The bridge API shows the same shape from the renderer side. Its grouped
members are `git` (22), `hud` (22), `connections` (10), `quickEntry` (10),
`petOverlay` (9), `profile` (8), `terminal` (8), `updates` (7), `cloud` (5),
`pluginFiles` (5), `hudModifier` (4), `uiPreferences` (4), `windowControls`
(4), `zoom` (4), `desktopMetrics` (3), `mcpOauth` (3), `minimizeToTray` (3),
`preparedSubmissions` (3), `settings` (3), `uninstall` (3), `updateHold` (3)
and `wakeIndicator` (3), plus 166 top-level functions.

Three observations follow from that surface, and they are the reason the
analysis was worth running.

The connection model is the most valuable part. Hermes keeps a list of
connections, marks one primary, remembers the last used one, records a launch
mode per connection, can update all of them at once, and separates the
managed ones from the user's own. XELOXY's provider registry has a connected
flag and a key per provider, and nothing else. The list, the primary, the
last used and the managed distinction are all worth having, and they are
small.

The bootstrap surface is the second. Hermes can report its own boot progress,
cancel a bootstrap, continue locally when the network is not there, repair a
broken install and reset it. XELOXY's readiness ladder reports a state, but
there is no repair or reset path. The directive asks for a dependency-aware
setup and verification model, and this is the shape of one.

The third is the window model. Eleven browser windows are created from
`electron-main.mjs`, five of them with dynamic options. XELOXY's shell has
one window and a dock, and the directive asks for a stage that can be
minimised and restored. Hermes creates separate windows for previews and
popouts rather than swapping the stage in place.

The native side is small and worth naming: `node-pty` 1.1.0 with the
ConPTY prebuilds for `win32-x64`, and `get-windows` 9.3.0. The terminal
surface in the bridge API is built on `node-pty`. XELOXY's terminal is in
`xeloxy-workspace` and runs `git` and a shell through Rust, so there is
nothing to port, but the ConPTY choice confirms that a Windows terminal in an
Electron shell needs the native prebuild rather than a pipe.

### What XELOXY takes

The idea of a pinned, checksum-verified tool store is worth having, and
XELOXY's installer already half has it: stage 2 verifies the package by
SHA-256. The Python runtime stage (stage 7) should follow Hermes and pin the
interpreter it stages rather than accepting whatever `uv` resolves. That is a
change to make in the installer phase, not code to copy.

The split of the state layer into one module per concern is a good shape, but
XELOXY's state is already split by crate (`xeloxy-tasks`, `xeloxy-memory`,
`xeloxy-workspace`), so there is nothing to port.

The connection model is worth adopting in the provider registry: a list of
connections, one primary, the last used one, and a managed flag. The
bootstrap surface is worth adopting in the readiness ladder: progress, cancel,
continue locally, repair and reset.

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

### What REA found in the installed OpenWork renderer

The installed renderer is an extracted directory rather than an ASAR. The
graph holds 1,041 JavaScript modules, 374 assets, 3 chunks and one
`electron-renderer` entrypoint, which resolves `index.html` to itself. The
largest file is `assets/app-wParlLfH.js` at 5.7 MB, and the rest is the
language and diagram grammars that a code editor needs.

The route table is the useful part, and it is complete in the evidence:

| Route | What it is |
|---|---|
| `/`, `/welcome`, `/onboarding`, `/signin` | the entry and the first run |
| `/dashboard`, `/dashboard/apps/:appId` | the dashboard and one app |
| `/apps`, `/apps/:appId` | the app list and one app |
| `/activity` | the activity view |
| `/automations` | the automations view |
| `/calendar` | the calendar view |
| `/session`, `/session/:sessionId` | a session outside a workspace |
| `/workspace/:workspaceId/session`, `/workspace/:workspaceId/session/:sessionId` | the same, scoped to a workspace |
| `/workspace/:workspaceId/extensions/*`, `/workspace/:workspaceId/settings/*` | the workspace-scoped extension and settings surfaces |
| `/extensions/*`, `/settings/*`, `/settings/ai` | the global extension and settings surfaces |

That confirms the workspace-scoped routing the directive names, and it shows
the shape of it: the same session route exists twice, once bare and once
under a workspace, and the workspace form is the one that carries the
extensions and settings. XELOXY's workspace crate has a project registry and
a file tree, and the UI has no workspace-scoped route at all.

The renderer keeps its preferences in `localStorage` under one prefix,
`openwork.`, and the keys are worth reading because they are the whole
preference surface:

| Key | What it holds |
|---|---|
| `openwork.preferences` | the preference blob |
| `openwork.modelChoice.explicit` | whether the model was chosen by hand |
| `openwork.server.active`, `openwork.server.list`, `openwork.server.token`, `openwork.server.urlOverride` | the local server connection |
| `openwork.acknowledgedProviders`, `openwork.seenProviderIds` | which providers the person has already answered for |
| `openwork.developerMode` | the developer mode flag |
| `openwork.debug.disableLogger`, `openwork.debug.enableLoggerInProd`, `openwork.debug.profiler`, `openwork.debug.profilerOverlay`, `openwork.debug.renderOverlay` | the debug switches |
| `openwork.orgOnboardingSeen`, `openwork_mode_pref` | the first-run state |

Two things follow. The server connection is four keys, not a settings form:
the active server, the list, the token and a URL override. XELOXY's
`/api/providers/connect` is per-process and the vault holds the key, so the
shape to adopt is the list and the active marker, not the token in
`localStorage`. And the debug switches are separate keys rather than one
blob, which is the right call for anything a person turns on to diagnose a
problem.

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

The workspace-scoped route shape is worth adopting in the UI: a session route
that exists both bare and under a workspace, with the workspace form carrying
the extensions and settings. The server connection keys are worth adopting in
the provider registry, minus the token in `localStorage`.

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
| Hermes connection model (list, primary, last used, managed) | adopt the idea | The REA graph shows 10 connection channels and 10 bridge members doing this. XELOXY's registry has a connected flag and nothing else. |
| Hermes bootstrap surface (progress, cancel, continue local, repair, reset) | adopt the idea | The REA graph shows the whole surface. XELOXY's readiness ladder reports a state but cannot repair or reset. |
| Hermes separate preview and popout windows | adopt the idea | The REA graph counts 11 browser windows. XELOXY has one stage and a dock. |
| Hermes `node-pty` ConPTY prebuilds | no action | XELOXY's terminal is Rust and runs the shell directly. The prebuild only matters inside Electron. |
| OpenWork `mcp-apps` | adopt the idea | An MCP tool that carries its own interface fits the MCP work in phase 4. |
| OpenWork `codemode` | read before phase 12 | It is the nearest reference for local agent intelligence. |
| OpenWork `headless-threads` | read as a reference | The task centre already exists in Rust; the reference is for the design, not the code. |
| OpenWork `paths` | no action | XELOXY's own resolution is already better for an installed copy. |
| OpenWork `install-config`, `openwork-bootstrap` | read as a reference | The installer stages are already implemented; the reference is for the remaining stages. |
| OpenWork `evidence-provider` | read as a reference | The audit already records evidence in a consistent shape. |
| OpenWork workspace-scoped route shape | adopt the idea | The REA graph has the session route twice, bare and under a workspace. XELOXY's UI has no workspace-scoped route. |
| OpenWork server connection keys | adopt the list and the active marker | The token stays in the vault, not in `localStorage`. |
| OpenWork Electron shell, Turborepo, pnpm | reject | A Rust workspace with Cargo is the right build for this product. |
| OpenWork remote sandbox providers | reject | Hosted services with no account on this machine. |
| OpenWork `/ee` and the enterprise packages | reject | The EE licence requires a subscription for production use. |

## What this analysis does not cover

The OpenWork installer PE is not covered. It is an NSIS installer, which REA
does not support as a target, and the directive says not to spend unlimited
time on it when the installed renderer is available. The renderer is the
application the person runs, so the analysis covers the product.

The Hermes Python side is not covered by the REA graph, because the graph
covers the Electron shell. The Python core is covered by the source tree
instead, and XELOXY leaves it alone.

The REA evidence is static. Every observation carries the limitation that
static syntax does not prove a relationship runs at runtime, and the AST
coverage is partial, so an absent fact is not proof of absence. The route
table and the storage keys are read from the shipped bundle, not from a
running session.

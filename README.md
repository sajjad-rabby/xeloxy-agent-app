# XELOXY

**The world's first dual-engine based agent app: one desktop application, two agent engines, one identity — written in Rust for Windows.**

[![License: MIT](https://img.shields.io/badge/License-MIT-2ea44f.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.100.1%20(MSVC)-f74c00.svg)](rust-toolchain.toml)
[![Platform](https://img.shields.io/badge/Platform-Windows%20x64-0078D4.svg)](INSTALLATION.md)
[![Engines](https://img.shields.io/badge/Engines-OpenCode%20V2%20%2B%20Rig-7C3AED.svg)](ARCHITECTURE.md)
[![Tests](https://img.shields.io/badge/Tests-1351%20passing-success.svg)](docs/BUILD_STATUS.md)

![A live XELOXY conversation with the holographic avatar beside it](docs/screenshots/chat-session.png)

XELOXY is a Rust-first agent workbench. The desktop shell, the local API, the
memory, the task board, the permission model and the credential vault are all
Rust. Two agent engines sit behind one interface, and a holographic avatar
stands beside the conversation.

Everything the person owns — conversations, projects, board, memory, skills,
settings — stays on their machine. Provider keys live in the Windows
Credential Manager, never in a config file and never in the browser.

---

## What makes XELOXY different

### 1. Two engines, one identity

Most agent apps pick an engine. XELOXY runs **both** and lets the router
choose per task. That is what makes it the world's first dual-engine based
agent app: the engine is a decision the router makes, not a decision the
person made once at install time.

| | **OpenCode V2** | **Rig** |
|---|---|---|
| Shape | supervised sidecar process | in-process Rust engine |
| Strengths | full plugin ecosystem, sessions, sub-agents | no child process, low latency, native tools |
| Tools | the sidecar's own, plus the shipped computer plugin | XELOXY's own native tools (`read_file`, `write_file`, `list_directory`, `run_command`, `app_status`) and every MCP server |
| Where it runs | `opencode2.exe`, supervised, restarted with backoff | inside the desktop process |

Both engines answer as XELOXY: they share one system prompt
(`crates/xeloxy-ui/src/agent_prompt.rs`), one permission model, one approval
gate, one audit log and one credential vault. A run never silently changes
engine — the engine that answered is recorded in the telemetry and shown in
the interface.

The router is autonomous: it classifies the task, scores every candidate
provider on capability fit, health, time-to-first-token and cost tier, and
fails over on `401`, `402`, `408`, `425`, `429` and any `5xx`.

### 2. A holographic avatar that is part of the product

The right panel is a live WebGL stage, not a decoration. The avatar is
driven by the voice engine's viseme frames on the audio clock, so the mouth
moves in step with what is being said. It collapses to a 72 px round tile
that stays inside its panel, and it is only built when the stage is actually
on screen — a WebGL context created inside a hidden panel is dropped by the
browser.

![The XELOXY avatar stage](docs/screenshots/avatar-panel.png)

The stage is governed by the VRAM budget (`xeloxy-hal`): 950 MB for the
avatar, 4,400 MB for local models on a 6 GB card.

### 3. Native computer takeover, written from scratch

XELOXY can see and drive the Windows desktop through its own Rust native
helper — no screen-recording library, no automation framework:

- **One helper process per lease.** The lease is released only after the
  child's termination is *confirmed*.
- **Exact-pixel rectangular zoom.** The helper keeps exactly one source PNG
  per observation and crops those pixels; it never re-captures.
- **A bounded image store.** 8 MiB per image, 64 MiB in total, keyed by
  `ImageId`, with a fenced `claim_image` so two sessions cannot claim the
  same frame.
- **An authenticated loopback bridge.** A fresh bearer token per launch,
  compared in constant time, with the Host header and the `Origin` checked
  before any broker state is touched.

The OpenCode engine reaches it through seven plugin tools:
`computer_discover`, `computer_open`, `computer_observe`, `computer_act`,
`computer_zoom`, `computer_status`, `computer_close`.

### 4. Privacy is a design constraint, not a setting

- Provider keys are stored in the **Windows Credential Manager**, never on
  disk in the profile.
- The local API binds to `127.0.0.1` and refuses a foreign `Origin`.
- The computer bridge uses a per-launch bearer token on a separate channel
  and never puts a secret in a plugin's output.
- Every tool call is judged by a capability, gated by one approval rule, and
  written to an audit log before the tool runs.
- Nothing is uploaded. There is no account, no telemetry and no billing.

### 5. A 94-provider directory and a real voice stack

The catalog carries **94 providers** — cloud frontier models, local engines
(Ollama, Laya/LAI) and everything between — each with its limits, its cost
tier, its capabilities and its effort levels. Voice is not a tacked-on
feature: TTS and STT across NVIDIA, MiniMax, OpenAI, Groq, ElevenLabs and
local engines, an FFT analyser, viseme frames and a ranked voice catalogue.

### 6. It comes with the rest of the workbench

| | |
|---|---|
| **Memory** | a markdown wiki with a BM25 index and a JSON knowledge graph, with governance, backup and restore |
| **MCP hub** | stdio and remote servers, heartbeats, OAuth, a network policy, and a runtime-mutable registry |
| **Projects** | a workspace registry, a file tree, diffs, sandboxed file operations, a terminal and git |
| **Board** | a durable task engine with checkpoints, crash recovery and a card board |
| **Automations** | schedules and reminders that run on this machine |
| **Skills** | skills are synthesised from the memory wiki and marked with a review state |
| **Migration** | imports from OpenCode, Claude Code, OpenClaw, Cursor, Windsurf, Cline, Dot and Laya/LAI |
| **Disassembler** | bounded, read-only PE inspection with byte, instruction and time budgets |

---

## Screens

| | |
|---|---|
| ![The new-session screen](docs/screenshots/new-session.png) | ![Tools and MCP](docs/screenshots/tools-and-mcp.png) |
| **The composer names the model, the workspace and the effort** — and the avatar stage stands beside it. | **The MCP hub** — local and remote servers, OAuth on this device, and a connection test before a server is added. |
| ![The settings hub](docs/screenshots/settings-hub.png) | ![The engines screen](docs/screenshots/settings-engines.png) |
| **Settings are a hub of cards**, grouped into workspace, global and profile. | **Both engines are shown with their real state** — the sidecar, the in-process engine and the runtime health. |

---

## Quick start

### Windows

```powershell
git clone https://github.com/sajjad-rabby/xeloxy-agent-app.git
cd xeloxy-agent-app

# The toolchain is pinned in rust-toolchain.toml. The desktop shell needs
# the MSVC host; this script installs it and proves it is the compiler that
# answers (the same script CI runs).
powershell -NoProfile -ExecutionPolicy Bypass -File tools/ci/install-toolchain.ps1

cargo build --release --workspace

# Start the UI, the engine supervisor and the MCP hub.
.\run_xeloxy.ps1
```

Then open **http://127.0.0.1:4173**.

> The launch scripts use the Rust toolchain already on your `PATH`. If your
> toolchain lives somewhere other than the default, set
> `XELOXY_RUSTUP_HOME` and `XELOXY_CARGO_HOME` before running them.

### Linux and macOS

```bash
cargo build --release --workspace
./run_xeloxy.sh
```

### The installer

A per-user Windows setup is built with NSIS 3.13 and installs the program,
the pinned OpenCode V2 engine and the computer plugin:

```text
<release directory>\XELOXY-Setup-<version>-x64.exe
```

The program goes to `%LOCALAPPDATA%\Programs\XELOXY`, the profile to
`%LOCALAPPDATA%\XELOXY`, and an uninstall never deletes the profile.
See [INSTALLATION.md](INSTALLATION.md).

Ready-made setups are published on GitHub Releases:

- **[0.1.1](https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.1)** — the stable release.
- **[0.1.2-beta.2](https://github.com/sajjad-rabby/xeloxy-agent-app/releases/tag/v0.1.2-beta.2)** — the current beta, published for testing.

> `0.1.2-beta.1` was published shortly before `beta.2` and is **superseded —
> do not install it**. Its setup was staged from the previous build by a
> packaging defect, so it does not contain the code its tag points at.
> `beta.2` is the one to install.

Download the `.exe` and its `.sha256` sidecar, check the hash against the
sidecar, and only then run the setup. The setups are **not code signed**, so
Windows will show an "unknown publisher" warning; see
[docs/DISTRIBUTION.md](docs/DISTRIBUTION.md) for what that means and what
the release does and does not claim.

---

## The CLI

```text
xeloxy serve                       # UI + engine supervisor + MCP hub
xeloxy doctor                      # hardware, toolchain and provider audit
xeloxy paths                       # where XELOXY keeps its files
xeloxy providers [--connected]     # the 94-provider directory
xeloxy voices                      # discover voices across connected providers
xeloxy memory "<query>"            # BM25 search over the memory wiki
xeloxy skills                      # synthesised skills
xeloxy migrate --from opencode     # dry-run import (add --apply to write)
xeloxy engine status|start|stop    # OpenCode engine control
```

---

## Architecture at a glance

```text
┌──────────────────────────────────────────────────────────────────────┐
│  xeloxy-desktop.exe — the WebView2 shell                            │
│  ├── xeloxy-ui       Axum server, API surface, the browser UI        │
│  ├── xeloxy-engine   supervises opencode2.exe  ──► OpenCode V2      │
│  ├── xeloxy-rig      the in-process engine    ──► Rig               │
│  ├── xeloxy-computer native helper  ◄── broker ◄── authenticated     │
│  │                                     bridge      loopback API      │
│  └── xeloxy-security vault, permissions, approval gate, audit log    │
└──────────────────────────────────────────────────────────────────────┘
```

The engine is a tool the Rust process calls. It is not the product's memory.

## The crates

| Crate | Responsibility |
|---|---|
| `xeloxy-core` | shared vocabulary, configuration, event bus, path resolution |
| `xeloxy-security` | credential vault, redaction, permission model, safe exec, audit log |
| `xeloxy-engine` | supervisor and client for the OpenCode V2 sidecar |
| `xeloxy-rig` | the Rig adapter: model, tool gating, telemetry, run ids |
| `xeloxy-router` | the 94-provider directory, the autonomous router, usage ledger, budgets |
| `xeloxy-workspace` | projects, file tree, diffs, sandboxed file operations, terminal, git |
| `xeloxy-tasks` | the durable task engine, checkpoints, crash recovery, the board |
| `xeloxy-mcp` | the MCP client and server hub, network policy, runtime registry |
| `xeloxy-connectors` | the Slack OAuth connector, scopes, approval gates |
| `xeloxy-computer` | the native Windows helper: capture, zoom, input, clean shutdown |
| `xeloxy-disasm` | bounded, read-only PE inspection |
| `xeloxy-memory` | the BM25 and JSON graph store, the wiki, governance |
| `xeloxy-migrate` | importers for nine other agent applications |
| `xeloxy-hal` | hardware detection, the VRAM governor, budgets, tiers |
| `xeloxy-vision` | image validation, metadata-driven routing, privacy-aware capture |
| `xeloxy-voice` | the TTS and STT pipeline, visemes, the real-time session layer |
| `xeloxy-py` | the uv-managed Python runtime and plugin host |
| `xeloxy-ui` | the local HTTP server, the browser UI, the API surface |
| `xeloxy-desktop` | the WebView2 shell that hosts the UI |
| `xeloxy-installer` | the nine-stage installer, the registry entry, the uninstaller |
| `xeloxy` | the CLI (`xeloxy.exe`) |

---

## Development

```powershell
# the gates
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast   # 1351 passed, 0 failed, 2 ignored

# the interface
node --test tools/ui-smoke/*.test.mjs
```

The workspace is 21 crates and 1,351 passing tests. `docs/BUILD_STATUS.md`
records the exact commands and results for the published release, and
`docs/DEVELOPMENT_LAYOUT.md` explains the three trees the work lives in:
the repository, a release tree (release, tools, secrets) and `.local/`
(everything throwaway).

### Repository layout

```text
crates/      the Rust workspace (21 crates)
plugins/     the OpenCode computer plugin (TypeScript)
installer/   the NSIS setup sources, branding and licence
packaging/   the release staging and verification scripts
tools/       the UI smoke tests, capture tools and audits
docs/        the documentation, the audits and the release records
```

## Documentation

| | |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | how the application is put together, and where the boundaries sit |
| [CONTRIBUTING.md](CONTRIBUTING.md) | the four gates, the branch rules, and how to release |
| [docs/UI_CONTRIBUTING.md](docs/UI_CONTRIBUTING.md) | how to work on the interface, and what a UI change has to prove |
| [INSTALLATION.md](INSTALLATION.md) | installing, the profile, the cache and the uninstaller |
| [docs/README.md](docs/README.md) | the index of every document |
| [docs/DEVELOPMENT_LAYOUT.md](docs/DEVELOPMENT_LAYOUT.md) | the three trees and the release build order |
| [docs/FINAL_SECURITY_AUDIT.md](docs/FINAL_SECURITY_AUDIT.md) | 68 findings with their severity and their outcome |
| [docs/RELEASE_STATUS.md](docs/RELEASE_STATUS.md) | what was published, what was verified, and what is still open |
| [docs/RELEASE_NOTES.md](docs/RELEASE_NOTES.md) | the release notes for the current release |
| [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md) | how XELOXY is delivered, and the disclosures that travel with it |

## License

MIT — see [LICENSE](LICENSE). The bundled OpenCode engine is a separate
upstream project and keeps its own licence; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

---

*An open-source repository for the XELOXY contributor team. The 0.1.1 setup
is published on GitHub Releases, with 0.1.2-beta.2 published beside it as a
prerelease for testers.*

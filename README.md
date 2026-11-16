# XELOXY — Dream • Plan • Execute

A local-first, holographic AI agent platform built in pure Rust on the OpenCode
server engine. Ships a 94-provider directory, an autonomous model router, a
multi-provider voice stack, a markdown-wiki memory engine, an MCP hub, a
universal migration engine and a 60 FPS holographic interface.

```
┌──────────────────────────────────────────────────────────────────┐
│  XELOXY   Dream • Plan • Execute        ⚡ Powered by OpenCode    │
├────────┬──────────────┬─────────────────────────┬────────────────┤
│ Home   │ Active Agent │                         │ Quick Actions  │
│ Agents │ Capabilities │   3D Holographic        │ Connected MCP  │
│ Skills │ System Status│   Avatar Stage          │ Recent Activity│
│ ...    │              │   + voice waveform      │                │
├────────┴──────────────┴─────────────────────────┴────────────────┤
│  🎙  Talk or type your message...                          ⬆     │
└──────────────────────────────────────────────────────────────────┘
```

## Quick start

```powershell
# Windows (E: drive toolchain, already provisioned)
.\run_xeloxy.ps1

# or
.\run_xeloxy.bat

# Linux / macOS
./run_xeloxy.sh
```

Then open **http://127.0.0.1:4173**.

## CLI

```
xeloxy serve                       # UI + engine + MCP hub
xeloxy doctor                      # hardware, toolchain and provider audit
xeloxy providers [--connected]     # 94-provider catalog
xeloxy voices                      # discover voices across connected providers
xeloxy memory "<query>"            # BM25 search over the memory wiki
xeloxy skills                      # synthesised skills
xeloxy migrate --from opencode     # dry-run import (add --apply to write)
xeloxy engine status|start         # OpenCode engine control
```

## Workspace layout

| Crate | Purpose |
|---|---|
| `crates/xeloxy-core` | Shared types, config, paths, event bus |
| `crates/xeloxy-hal` | GPU/CPU detection, VRAM governor (Intel Arc A380 first, NVIDIA second) |
| `crates/xeloxy-router` | 94-provider catalog, task classifier, routing score, failover, health probes |
| `crates/xeloxy-voice` | Voice discovery (NVIDIA/MiniMax/OpenAI/Groq/ElevenLabs/local), TTS/STT, FFT lip-sync |
| `crates/xeloxy-engine` | `opencode serve` supervisor with backoff restarts + REST/SSE client |
| `crates/xeloxy-mcp` | MCP stdio/HTTP hub, heartbeats, the 4 core capability tools |
| `crates/xeloxy-memory` | Markdown wiki, BM25 index, knowledge graph, 12 lifecycle hooks, skill synthesis |
| `crates/xeloxy-py` | uv-managed Python runtime and plugin host |
| `crates/xeloxy-migrate` | Import from OpenCode/Claude/OpenClaw/Hermes/Cursor/Windsurf/Cline/Dot/OpenWork/Laya |
| `crates/xeloxy-ui` | Axum server + embedded holographic UI (HTML/CSS/JS) |
| `crates/xeloxy` | CLI binary |

## Hardware profile (this machine)

- AMD Ryzen 5 5600 (6C/12T) — 4 worker threads pinned for background work
- 16 GB RAM — UI idle target < 110 MB
- Intel Arc A380 6 GB — Vulkan backend, VRAM budget 6144 MB
  (avatar ≤ 950 MB, local models ≤ 4400 MB)
- NVIDIA GPUs auto-detect via `nvidia-smi` and switch to CUDA

## Routing score

```
Score = (TaskCapabilityFit × HealthReliability) / (TTFT_Latency × CostTierWeight)
```

Local models get ×1.25, voice-capable models get ×1.1 for voice tasks.
Failover triggers on HTTP 401/402/408/425/429 and any 5xx.

## Tests

```powershell
cargo test --workspace   # 111 tests
```

## Notes

- All tooling lives on `E:` (`E:\Rust`, `E:\Tools\protobuf`); nothing was
  installed on `C:`.
- The bundled OpenWork sidecar (`opencode2.exe`, the V2 engine) answers `401`
  on health until a client presents credentials; the supervisor treats any HTTP
  response as proof the daemon is up.
- Voice discovery performs live network calls only for connected providers;
  local engines (Kokoro, Piper, whisper.cpp) are detected on `PATH`.

# OpenWork 0.18.72 parity baseline

Date: 2026-11-27

This document records the source-backed comparison between OpenWork and
XELOXY. It is an implementation record, not a claim that the two products are
identical.

## Baselines

| Source | Revision |
|---|---|
| OpenWork shipped release | `v0.18.72` — `5febd7c1337a94b008f039da172afe7556e68954` |
| OpenWork upstream `dev` | `05edd3704a265f260445a3e3adf7c7cd23876770` (2026-11-24) |
| XELOXY | `wip/phase0-2026-11-07` — `5e09539bffac4aeb3653e29799047833e713e94a` plus the working tree described below |

The core local-desktop behaviours compared here—drafts, pending conversations,
visible reasoning, provider discovery, provider logos, subagent tracking, and
computer-agent visibility—are unchanged between the shipped release and the
upstream `dev` tip. The implementation target is therefore `v0.18.72`.

The XELOXY version under preparation is `0.1.1` (workspace package version).
The local computer-takeover and crew foundation described here—the native
helper, broker, production adapter, authenticated bridge, OpenCode plugin and
durable engine-session binding—is implemented and covered by focused tests in
the working tree. Desktop IPC commands and frontend computer controls are not
claimed complete by this comparison. The `0.1.1` release build and its
verification have not happened; this document does not state that `0.1.1` has
been built, installed, tested as a release, signed or published.

## Product boundary

OpenWork Cloud, Den, the OpenWork Gateway, cloud sign-in, billing, usage,
telemetry, and analytics are deliberately outside XELOXY's local-first product
scope. They are **OpenWork-only or intentionally excluded**, not failed ports.

XELOXY keeps its Rust process as the owner of conversations, settings,
credentials, and the durable task store. OpenCode remains the external engine
adapter, and Rig remains the in-process second engine.

## Feature matrix

Statuses use: **implemented**, **partial**, **missing**, **intentional
divergence**, and **no upstream baseline**.

| Capability | OpenWork 0.18.72 | XELOXY baseline | Status | Required action |
|---|---|---|---|---|
| Conversation ownership | Engine session plus pending-conversation publication and route identity | Rust-owned conversation store; one global active chat | Intentional divergence | Keep Rust ownership; document the single-chat workbench as deliberate unless a retained-tab/split roadmap is approved |
| Draft persistence | Per-workspace/session browser draft store with revision checks | Disk-backed, conversation-keyed drafts with revision-aware save and restore | Implemented / intentional divergence | Keep XELOXY's durable Rust store rather than browser `localStorage` |
| Failed-send recovery | Restores an unchanged submission or exposes task recovery | Failed submissions are restored without overwriting a newer edit | Implemented / intentional divergence | Preserve the durable failed-run record and composer recovery |
| Follow-up queue/steer | Typed `send`, `queue`, and `steer` flow | Send and stop only | Missing | Add typed API/UI behavior and server-side admission rules |
| Runtime session sync | Reconciles session created/updated/deleted events and admits child sessions | Polls the session list and uses live run events | Partial | Reconcile lifecycle events; keep polling only as fallback |
| Session groups | Server-backed groups with event synchronization | No equivalent grouping model | Missing | Add only as a scoped roadmap slice |
| Archive/undo | Guarded archive with optimistic update and undo | Delete only | Missing | Add guarded archive and undo as a separate slice |
| Provider connection | Desktop-managed provider inventory with per-provider connect and refresh | Native local registry, OS vault, provider configuration, and Ollama discovery | Partial / intentional divergence | Preserve the native registry; validate and persist provider connection behavior |
| Provider logos | Simple-icon, provider-domain, and base-URL favicon resolution | Deterministic local resolver: licensed vendored marks, an original local-runtime mark, and an unknown-provider monogram | Implemented / intentional divergence | Keep resolution local-only; never fetch or infer a mark from a remote URL |
| Reasoning visibility | Explicit metadata plus provider-specific request patches | Returned reasoning can be shown by a global preference | Partial | Preserve display behavior; document the metadata boundary |
| Reasoning effort/variant | Catalog variants, model-specific valid variants, and provider request mapping | Rig maps effort natively; validated OpenCode V2 effort is sent as the model variant | Implemented / intentional divergence | Preserve the validated `{id, providerID, variant}` request contract |
| Fast mode | Provider/model-specific fast variants | No equivalent provider variant | Missing | Treat as a variant feature rather than a cosmetic toggle |
| Chat-visible subagents | Child-session tracker with current/earlier turns and open/stop controls | Stop events are recorded in memory only | Missing | Add child-session inventory and tracker controls |
| Computer-agent authority core | Root-session/agent naming, lease inventory, polling, thumbnails | Grants, leases, focus, observations, generations, bounded image store, FIFO eviction, fenced `claim_image`, take/continue/stop/end-turn, fake and production adapters | Implemented | Keep the Rust-owned authority core in `crates/xeloxy-ui/src/computer_broker.rs` and `crates/xeloxy-ui/src/computer_ndjson_adapter.rs`; covered by focused tests |
| Desktop takeover/resume core | Takeover/resume invalidates observations and pauses agents | Native helper (capture, input, zoom, exact-pixel crop, confirmed exit), broker takeover/continue/stop/end-turn, authenticated loopback bridge, OpenCode plugin, engine-session binding | Implemented | Keep the local core in `crates/xeloxy-computer/`, `crates/xeloxy-ui/src/computer_bridge.rs`, `plugins/xeloxy-computer/` and `crates/xeloxy-ui/src/chat.rs`; covered by focused tests |
| Desktop computer IPC and controls | Electron desktop IPC and visible crew/takeover controls | Six Tauri IPC commands restricted to the `main` webview, typed DTOs, and a four-button composer cluster that stays hidden outside the desktop shell | Implemented | Keep the authority in `crates/xeloxy-desktop/src/computer.rs` and the interface in `crates/xeloxy-ui/src/assets/modules/computer.js`; covered by focused tests |
| Interactive disassembler | No tracked upstream implementation | No implementation | No upstream baseline | Do not call this parity; it needs a separate product specification |

## Evidence map

### OpenWork

- `apps/app/src/react-app/domains/session/sync/draft-store.ts`
- `apps/app/src/react-app/domains/session/chat/new-task-composer.tsx`
- `apps/app/src/react-app/domains/session/surface/composer/composer-submit.ts`
- `apps/app/src/react-app/domains/session/sync/runtime-sync.tsx`
- `apps/app/src/react-app/domains/session/surface/composer/composer-subagent-tracker.tsx`
- `apps/app/src/react-app/domains/session/computer/computer-panel.tsx`
- `apps/app/src/components/chat/computer-crew.tsx`
- `apps/server/src/opencode-plugins/openwork-visible-reasoning-v2.ts`
- `apps/desktop/electron/main.mjs`
- `packages/opencode-plugin/src/providers.ts`
- `packages/ui/src/react/provider-logo-src.ts`

### XELOXY

- `crates/xeloxy-tasks/src/conversation.rs`
- `crates/xeloxy-tasks/src/store.rs`
- `crates/xeloxy-ui/src/sessions.rs`
- `crates/xeloxy-ui/src/chat.rs`
- `crates/xeloxy-ui/src/engine_router.rs`
- `crates/xeloxy-engine/src/compat.rs`
- `crates/xeloxy-ui/src/assets/modules/actions.js`
- `crates/xeloxy-ui/src/assets/modules/state.js`
- `crates/xeloxy-ui/src/assets/modules/components/composer.js`
- `crates/xeloxy-ui/src/assets/modules/drafts.js`
- `crates/xeloxy-ui/src/assets/modules/provider-marks.js`
- `crates/xeloxy-router/src/registry.rs`
- `crates/xeloxy-ui/src/engine_config.rs`
- `crates/xeloxy-ui/src/rig_readiness.rs`
- `crates/xeloxy-ui/src/computer_broker.rs`
- `crates/xeloxy-ui/src/computer_ndjson_adapter.rs`
- `crates/xeloxy-ui/src/computer_bridge.rs`
- `crates/xeloxy-desktop/src/computer.rs`
- `crates/xeloxy-ui/src/assets/modules/computer.js`
- `crates/xeloxy-ui/src/assets/modules/subagents.js`
- `crates/xeloxy-ui/src/assets/modules/followups.js`
- `crates/xeloxy-ui/src/assets/modules/disassembler.js`
- `crates/xeloxy-disasm/src/`
- `crates/xeloxy-computer/src/protocol.rs`
- `crates/xeloxy-computer/src/crop.rs`
- `crates/xeloxy-computer/src/helper.rs`
- `crates/xeloxy-computer/src/platform/windows.rs`
- `crates/xeloxy-computer/src/main.rs`
- `plugins/xeloxy-computer/src/tools.ts`
- `plugins/xeloxy-computer/src/validation.ts`
- `plugins/xeloxy-computer/src/index.ts`
- `plugins/xeloxy-computer/src/bridge.ts`
- `docs/PROVIDER_MARKS.md`
- `tools/ui-smoke/provider-marks.test.mjs`

### Computer-agent implementation notes

- The native helper speaks typed newline-delimited JSON over stdin/stdout,
  identifies a window by `HWND + PID + process start time`, retains one source
  PNG per observation, and crops zoom regions from those exact pixels without
  re-capturing or consuming the observation. A helper is reaped only after
  stdin EOF and a confirmed child exit.
- The broker keeps grants, leases, focus, observations, generations, receipts
  and cleanup state in Rust. Image bytes live in a separate bounded store (8
  MiB per image, 64 MiB total); receipts carry metadata only, pixels are
  claimed through fenced `claim_image`, observations evict in FIFO order, and
  orphan images are removed.
- The production NDJSON adapter bounds request lines to 1 MiB, response lines
  to 16 MiB and decoded PNGs to 8 MiB. It correlates responses by request id
  across worker threads, maps the complete adapter trait, batches input,
  discovers through a reaped transient helper and shuts every helper down.
- The bridge uses protocol `xeloxy.computer-use/1`, a fresh per-launch bearer
  token, constant-time SHA-256 comparison and a non-2xx `{error:{...}}`
  failure body. It independently verifies bounded `parentID` ancestry against
  the persisted engine-session binding and selects one lease per conversation.
- The OpenCode plugin registers exactly seven model-facing tools, validates
  closed argument schemas and rejects authority or credential fields. Its
  trusted scope is only a hint; the bridge verifies it. The bearer URL and
  token travel through `EngineConfig.runtime_env` and are redacted from plugin
  output.
- OpenCode V2 loads the plugin as a directory named by an absolute,
  forward-slash path. The engine handles encoded spaces and non-ASCII path
  characters, ignores package `exports`, imports the root `index.ts`,
  `index.js` or `server.js` entry eagerly, and calls the plugin's lazy
  `setup()` when a session is created; an observed `setup()` call is the
  functional load check. `GET /api/plugin` does not list local file plugins
  and is not a load check.
- Forward and reverse engine-session bindings are written in one transaction;
  replacing a conversation's session removes the old reverse binding. The
  first-turn OpenCode binding is stored before prompt dispatch.

The desktop IPC commands (`crates/xeloxy-desktop/src/computer.rs`) and the
frontend computer controls (`crates/xeloxy-ui/src/assets/modules/computer.js`)
are implemented. The commands are restricted to the `main` webview, answer in
typed DTOs, and never carry a native identity or a credential; the cluster
stays hidden in a plain browser tab. A live desktop check of the controls
against a real native helper has not run yet.

Provider-mark visual verification on 2026-11-25 rendered the AI Providers
settings screen and connection modal from the local build. The captured DOM
contained licensed marks, one deterministic unknown-provider monogram, and the
original local-runtime mark; the resolver issued no remote request.

## Implementation order

Completed slices:

1. Fixed provider routing/connection, NVIDIA credential-family persistence,
   independent second-engine readiness, and the unwanted `General` workspace.
2. Restored durable per-conversation drafts and failed-send recovery.
3. Sent validated effort variants through the OpenCode prompt contract.
4. Added deterministic, local-only provider-mark resolution and verified its
   licensed, local-runtime, and monogram paths in the provider views.
5. Added the child-session inventory and the subagent tracker, with exact
   `parentID` ownership, bounded descendant traversal, and a direct interrupt
   path that does not reuse the parent run's cancel route.
6. Added the typed follow-up queue and steer behaviour, with durable queue
   rows, Rust-owned admission rules, and the queue's terminal event ordered
   before the run's `ChatDone`.
7. Implemented the local native computer foundation (broker, NDJSON adapter,
   authenticated bridge, native helper, OpenCode plugin, engine-session
   binding) and the desktop IPC commands and frontend computer controls. The
   foundation is prepared for `0.1.1`, which is under preparation and has not
   been release-built or verified.
8. Implemented the interactive disassembler as a separate XELOXY feature, not
   as OpenWork parity: PE32/PE32+ parsing, Intel-syntax decoding, exact
   workspace authorization, and a redacted audit trail.

Remaining work:

9. Run focused tests, the full workspace gate, the frontend smoke/visual gates,
   and an installed-build smoke test before any private push.
10. Drive the desktop takeover controls against a real Windows application on
    a live desktop. The payload was built and verified and the plugin load was
    proved against the pinned engine, but the controls themselves have not
    been exercised against a running window.

## Verification standard

A feature is not marked implemented because a control is visible. Each row
needs a source-backed route or data contract, a regression test, and—when the
feature changes visible behavior—a live or captured UI check.

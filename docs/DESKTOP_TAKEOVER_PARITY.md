# XELOXY desktop takeover and crew parity

Date: 2026-11-27

Reference: OpenWork `v0.18.72`, commit
`5febd7c1337a94b008f039da172afe7556e68954`.

This record describes the mandatory authority and safety contract for XELOXY's
local desktop takeover and crew work. The native helper, broker, production
adapter, authenticated bridge, OpenCode plugin and durable engine-session
binding layers are implemented in the XELOXY working tree (branch
`wip/phase0-2026-11-07`, version `0.1.1` under preparation). It is
source-backed against the OpenWork archive at
`F:\Compressed\OpenWork\openwork-dev` for the reference behaviour, and against
the Rust sources under `crates/xeloxy-computer/`, `crates/xeloxy-ui/src/` and
`plugins/xeloxy-computer/` for the XELOXY implementation. The desktop IPC
commands and the frontend computer controls are implemented and covered by
focused tests; they are described in this record. Presentation-only features
are optional; the ownership rules are not.

The `0.1.1` release has been built and verified locally: the staged release
folder, the release layout against the pinned OpenCode engine, and the
install, upgrade and uninstall of the setup. This document describes work
that is implemented and unit-tested in the tree and prepared for the `0.1.1`
release; it does not state that `0.1.1` has been signed or published, and it
does not claim that the takeover controls have been driven against a running
Windows application.

## Source-backed reference behaviour

| Area | OpenWork source | XELOXY implementation |
| --- | --- | --- |
| OpenCode tool boundary | `packages/computer-use/computer-control.mjs` | `plugins/xeloxy-computer/src/tools.ts`, `plugins/xeloxy-computer/src/validation.ts` |
| Trusted OpenCode plugin boundary | `apps/server/src/opencode-plugins/openwork-computer-use.ts` | `plugins/xeloxy-computer/src/index.ts`, `plugins/xeloxy-computer/src/bridge.ts` |
| Trusted child ancestry | `apps/server/src/opencode-plugins/openwork-context-v2.ts` | `crates/xeloxy-ui/src/computer_bridge.rs` (`verify_scope`, `ancestry`) |
| Desktop IPC commands | `apps/desktop/electron/main.mjs` | `crates/xeloxy-desktop/src/computer.rs` (six Tauri commands, main-webview sender check, typed DTOs) |
| Native Windows helper | `packages/computer-use/computer-windows-driver.mjs` and `packages/computer-use/windows/ComputerUse.cs` | `crates/xeloxy-computer/src/` (`protocol.rs`, `crop.rs`, `helper.rs`, `platform/windows.rs`, `main.rs`) |
| Broker (leases, focus, images, cleanup) | — | `crates/xeloxy-ui/src/computer_broker.rs` |
| Production NDJSON adapter | — | `crates/xeloxy-ui/src/computer_ndjson_adapter.rs` |
| Engine-session binding | — | `crates/xeloxy-ui/src/chat.rs` (`store_opencode_binding`), `crates/xeloxy-tasks/src/store.rs` (`put_engine_session`) |

OpenWork exposes seven model-facing tools:

- `computer_discover`
- `computer_open`
- `computer_observe`
- `computer_act`
- `computer_zoom`
- `computer_status`
- `computer_close`

XELOXY exposes the same seven model-facing tools, and the OpenCode V2 plugin
(`plugins/xeloxy-computer/src/tools.ts`) registers them under exactly those
names. The model never supplies a crew-root id, native-session id, helper
command, receipt id, or bridge credential. The plugin supplies trusted caller
scope separately from model arguments; the Rust bridge independently verifies
crew ownership from trusted `parentID` ancestry and the persisted conversation
binding.

## Mandatory XELOXY contract

### Authority

1. One grant exists per trusted OpenCode session.
2. A child session belongs to exactly one canonical root conversation.
3. A root grant controls the crew; a child grant controls only its own lease.
4. Root hints from a plugin are verified against trusted ancestry and the
   persisted XELOXY conversation binding.
5. Orphans, cycles, duplicate bindings and excessive ancestry are rejected.
6. Native ids and receipt ids are broker-created and are never model-selected.

### Leases and focus

1. A native lease is exclusive on the first Windows implementation.
2. The broker data model still permits multiple applications per grant so a
   future parallel adapter does not require a redesign.
3. One chat operation is active at a time.
4. One computer focus slot is active at a time; waiters are served FIFO and an
   aborted waiter leaves the queue without blocking the next caller.

### Observations

1. An observation records lease identity, native identity, handoff generation,
   observation generation, frame identity and expiry.
2. Observations expire after 60 seconds.
3. Coordinate input requires a live, unconsumed observation.
4. An action consumes the observation. Zoom is read-only and does not unlock
   input.
5. Moving or resizing a target invalidates its coordinate mapping.
6. Takeover and Continue both invalidate prior observations.
7. Images live in a separate bounded broker store keyed by a broker-generated
   `ImageId` (per-image limit 8 MiB, total store limit 64 MiB). Receipts carry
   `ImageSnapshot` metadata only; bytes are claimed through the fenced
   `claim_image` API, which re-checks the grant, lease, observation generation,
   expiry, single-use state and cleanup state before returning pixels. True
   FIFO eviction applies to observations, and orphan images are cleaned up.

### Takeover, Continue, Stop and end-turn

1. Takeover aborts active input, invalidates observations, increments the
   handoff generation, pauses the crew and records the human handoff.
2. Continue is accepted only for the matching live paused lease when the native
   control reports that continuation is safe and the handoff generation has not
   changed.
3. Continue invalidates observations again. The agent must observe again and
   interrupted input is never replayed.
4. Stop is crew-wide. It disables grants and cleans every lease.
5. End-turn is local to one session. It releases that session's leases but keeps
   its grant and the human handoff state.
6. A lease is removed only after native termination is confirmed. An uncertain
   cleanup keeps the reservation and reports `cleanup_pending`.

### Generation fencing and receipts

1. Grant revision, native identity and handoff generation are checked before a
   control action is dispatched.
2. Observation ownership additionally checks observation generation.
3. A late result is withheld when ownership changed while the operation was in
   flight.
4. The broker generates request ids. Repeating an id with identical input
   returns the original receipt; repeating it with different input returns
   `request_conflict` and dispatches nothing.
5. Partial or uncertain input reports `may_have_acted` and always reports
   `actions_replayed: false`.

### Local-only boundary

The computer path is local-only. It has no network fallback, remote symbol
lookup, or cloud-control path. The dedicated bridge binds to `127.0.0.1` and
requires a fresh per-launch bearer token. The ordinary webview origin guard is
not sufficient proof that a sidecar caller owns XELOXY authority.

The native Windows helper (`crates/xeloxy-computer/`) is a separate process. It
speaks newline-delimited JSON over stdin/stdout, opens no listener, receives no
credential, and identifies a window by `HWND + PID + process start time` so a
reused handle cannot resolve to an old application. Typed deserialization covers
`ErrorCode`, `ErrorPayload`, `Response`, `PhysicalRect`, `WindowInfo` and
`AppInfo`. Rectangular zoom is canonical
(`Command::Zoom { source_frame_id, rect: {x, y, width, height} }`);
`CropRect::MIN_EDGE = 8` and containment uses checked-add. Exact-pixel cropping
lives in `crates/xeloxy-computer/src/crop.rs`. The helper retains exactly one
source PNG per observation; zoom crops those exact pixels, never re-captures,
and never consumes the observation.

One helper process is started per native lease. The process is reaped only
after stdin EOF and a confirmed child exit: exit code 0 means cleanup confirmed,
non-zero or timeout means the lease stays reserved.

### Authenticated bridge

The loopback bridge (`crates/xeloxy-ui/src/computer_bridge.rs`,
`POST /v1/computer/calls`) mints a fresh per-launch bearer token. The
`Authorization: Bearer <token>` header is checked with a constant-time
comparison over SHA-256 digests, returning `401` before any broker state is
touched. The envelope is
`{protocol, operation, trusted_scope:{session_id,
canonical_root_session_id, parent_session_id?}, arguments}` with
`protocol` fixed to `xeloxy.computer-use/1`. A success body is only `content`
(text and/or image parts) plus optional `isError`; an error body is
`{error:{code, message, next?, fresh_observation_required?,
actions_replayed?, may_have_acted?}}` with a non-2xx status.

Scope verification independently walks upward `parentID` ancestry through the
engine client, bounded to `MAX_ANCESTRY_DEPTH = 4` (chain length at most 5),
finds the topmost bound session via
`SessionStore::conversation_for_engine_session("opencode", id)`, requires every
bound chain element to map to the same conversation, and requires the plugin's
claimed `canonical_root_session_id` and `parent_session_id` to appear in the
verified chain. The bridge's own immediate parent (`chain[1]`) is used for crew
parentage.

Lease selection keeps one lease per conversation, falling back to the canonical
root's leases; a descendant acts on the conversation's lease, and a sibling's or
another conversation's lease is never selected.

`POST /v1/computer/calls` bypasses the browser Origin check (the Host loopback
check still applies) and is authenticated by the bearer token.

## Error envelope

Broker failures use a stable flat envelope internally:

```json
{
  "ok": false,
  "code": "observation_required",
  "message": "Observe the target again before acting.",
  "next": "observe",
  "fresh_observation_required": true,
  "actions_replayed": false
}
```

The authenticated bridge returns that broker error under `error` in a
non-2xx `{error:{...}}` response. The plugin converts it to text content with
OpenCode V2 error metadata.

The required code set includes `invalid_arguments`, `missing_session`,
`session_unknown`, `session_required`, `session_open`, `computer_busy`,
`window_busy`, `session_paused`, `observation_required`,
`observation_expired`, `out_of_bounds`, `request_conflict`, `window_moved`,
`window_closed`, `focus_lost`, `person_interrupted`, `dispatch_uncertain`, and
`cleanup_pending`.

## XELOXY integration sequence

Layers 1 through 6 below are implemented in the working tree and covered by
focused tests. None of them has been release-built as `0.1.1`. Desktop route
and frontend-control integration is deliberately not included in this
completion statement.

1. **Native helper** — `crates/xeloxy-computer/`: newline-delimited JSON over
   stdin/stdout, typed commands, one retained source PNG per observation,
   exact-pixel rectangular zoom crop, stable window identity
   (`HWND + PID + process start time`), one helper process per native lease,
   confirmed exit before reap.
2. **Broker core** — `crates/xeloxy-ui/src/computer_broker.rs`: Rust-owned
   grants, leases, focus, observations, generations, receipts, handoff and
   cleanup state, plus a separate bounded image store (8 MiB per image, 64 MiB
   total) with FIFO observation eviction, orphan image cleanup and fenced
   `claim_image`, with a fake adapter for tests.
3. **Production NDJSON adapter** —
   `crates/xeloxy-ui/src/computer_ndjson_adapter.rs`: one helper process per
   lease, bounded request (1 MiB) and response (16 MiB) lines, 8 MiB decoded
   PNG limit, responses correlated by request id across worker threads, full
   `ComputerAdapter` trait mapping (open, observe, act, zoom, status, pause,
   resume, close, abort_input), batch `input` dispatch, discovery via a
   transient helper's `apps` command with reap, and `shutdown_all()`.
4. **Authenticated bridge** — `crates/xeloxy-ui/src/computer_bridge.rs`:
   dedicated loopback listener at `POST /v1/computer/calls`, fresh per-launch
   bearer token, constant-time SHA-256 comparison returning `401` before any
   broker state is touched, strict operation envelopes, bounded `parentID`
   ancestry verification against the persisted engine-session binding, one
   lease per conversation.
5. **OpenCode plugin** — `plugins/xeloxy-computer/`: seven model-facing tools
   (`computer_discover`, `computer_open`, `computer_observe`, `computer_act`,
   `computer_zoom`, `computer_status`, `computer_close`), strict argument
   validation, trusted scope forwarded as a hint only (verified by the Rust
   bridge), and bearer values passed solely through
   `EngineConfig.runtime_env`.
6. **Engine-session binding** — one engine session per conversation per engine,
   persisted before the first-turn prompt dispatch so computer-use tools can
   resolve trusted caller scope; child sessions inherit conversation authority
   through the verified ancestry, so only the canonical root needs a binding.
7. **Desktop IPC** — `crates/xeloxy-desktop/src/computer.rs`: six Tauri
   commands (`computer_snapshot`, `computer_crew`, `computer_takeover`,
   `computer_continue`, `computer_stop`, `computer_end_turn`). Only the
   webview labelled `main` may ask; the conversation is named and nothing
   else, so the engine session, the lease and the native identity are
   resolved on the desktop side of the wire. The answers are typed DTOs
   (`available`, `code`, `message`) and never carry a native session id, a
   bearer token, a provider key or a raw adapter error. A conversation with
   no engine session answers `not_available` rather than a parseable error
   string, and the stop answer keeps `cleanup_confirmed` and
   `cleanup_pending` apart.
8. **Frontend computer controls** — `crates/xeloxy-ui/src/assets/modules/computer.js`
   and the composer cluster in
   `crates/xeloxy-ui/src/assets/modules/components/composer.js`: one quiet
   rail above the composer with four real buttons (`Take over`, `Give back`,
   `End agent turn`, `End computer session`). The cluster stays hidden and
   silent in a plain browser tab, where there is no desktop shell to ask.
   The four labels are deliberately unlike the chat's `Stop` and the Rig's
   `Continue`: one of those stops a run and the other asks a model to carry
   on, while these four act on the computer itself.
9. **Presentation** — optional crew cards, thumbnails, watch-follow and window
   staging; deferred and not part of the authority and safety contract.

### OpenCode V2 plugin loading

The plugin directory (`plugins/xeloxy-computer/`) is loaded by the shipped
OpenCode V2 2.0.26 engine as a local file plugin. Empirically verified loading
constraints:

- The OpenCode config key is `plugin` (an array of strings; the engine
  normalizes it to `plugins`).
- The spec is an absolute path to a plugin **directory**, written with forward
  slashes. The engine handles the path's URL encoding, including spaces and
  characters outside ASCII.
- A spec that points to a file does not load. The package `exports` field is
  ignored for a local file plugin.
- The directory must contain a root entry: `index.ts`, `index.js`, or
  `server.js`. XELOXY ships `index.ts` as that entry.
- The module import is eager. The plugin export is
  `{ id, async setup(context) }`; `setup()` is lazy and runs when a session is
  created, and an observed `setup()` call is the functional load check.
- `GET /api/plugin` does not list local file plugins, so its absence is not a
  load failure.

XELOXY's `engine_config` writes the discovered directory as the single
`plugin` entry. It searches beside the program first, then bounded ancestor
paths from the program and current directory. It does not stage the plugin
into a space-free profile path.

## Required scenarios

- A child agent cannot name or act under another conversation's crew.
- A second chat cannot take the same computer or window.
- Takeover during an observation withholds the image.
- Takeover during typing stops remaining characters and reports partial or
  uncertain dispatch without replay.
- Continue requires a fresh observation.
- Stop closes every crew lease and confirms termination.
- End-turn does not stop sibling crew grants.
- A duplicate request id with different input dispatches nothing.
- An uncertain helper cleanup keeps the lease reserved.
- Invalid or missing bridge credentials receive `401` before broker state is
  touched.

## Deliberate boundary

A durable XELOXY task checkpoint may preserve a task and its idempotency
keys. It does **not** restore a native computer lease, observation, receipt or
keyboard authority after a process exit. Native computer-session resume is not
implemented and must not be claimed.

Crew cards, live thumbnails, floating views, watch-follow, window staging,
multiple parallel Windows applications, Mac automation and remote-computer
placement may be deferred. They do not change the mandatory ownership and
cleanup semantics above.

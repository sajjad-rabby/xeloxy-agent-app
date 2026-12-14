# XELOXY typed `send`/`queue`/`steer` implementation plan

Status: specification (no code changes yet)
Target: XELOXY local-first app, preserving Rust ownership of the conversation
store, the OpenCode V2 engine, and the Rig in-process engine.

## 1. Purpose

Add a typed three-way submission flow to XELOXY:

- `send`: admit the message into the session and run it now (current behaviour).
- `queue`: hold the message durably until the current run finishes, then run it.
- `steer`: admit the message into an **active** OpenCode V2 session so the agent
  adjusts mid-task (OpenCode V2 `delivery: "steer"`).

XELOXY keeps Rust ownership: the queue, admission state, and persistence live in
Rust (`tasks.redb`), not in the renderer. The frontend renders what the backend
publishes. The reference application is the behavioural reference only; its
renderer-owned store is not ported.

## 2. The reference behaviour used as a model

Source files read:
- `composer-submit.ts` — `resolveComposerSubmit`: busy + not editing → `steer`
  when `(followUpDefault === "steer") !== modifier`, otherwise `queue`; not
  busy → `send` (unless stopping, then `send` unless submission is preparing).
- `queued-drain-machine.ts` — drain phase machine: `ready`, `sending`,
  `admission_unknown`, `awaiting_observation`, `running`, `halted`.
- `global-queue-drainer.ts` — claims the next queued item, dispatches send,
  observes admission, probes, retries, never blindly resends unknown admission.
- `composer-state-store.ts` — `queuedDrafts` per session, monotonic
  `steer.order` per session-process, `getNextComposerQueuedDraft` picks
  requested (steer) items first by `order`, then ordinary items.
- `queued-draft-persistence.ts` / `draft-store.ts` — the reference
  application's `session-drafts.v2` key in `localStorage`; only queued text
  survives restart, restored as composer content (not auto-dispatched).

The reference application's phases and rules carried into XELOXY where applicable:
- Ordinary (`queue`) items require observed idle before admission.
- Steer items may be admitted while running or awaiting observation.
- Monotonic `steer.order` decides which steer runs first.
- Unknown admission → persist message ID, probe admission, never blindly resend.
- Stop clears the in-flight send generation (claim fails → item stays queued).

## 3. Typed contracts (API, receipt, persisted item, SSE event)

All types live in `crates/xeloxy-core` so both the UI crate and tests share
them. Serialise with `#[serde(rename_all = "snake_case")]`.

### 3.1 `ChatRequest` additions (`crates/xeloxy-ui/src/chat.rs`)

Add one optional field:

```rust
/// How the message enters the session.
/// - "send": admit and run now (default).
/// - "queue": hold durably until the current run finishes, then run.
/// - "steer": admit into an active OpenCode V2 session so the agent adjusts
///   mid-task. Rig has no native steer; use RigStopThenContinue (section 4.2).
#[serde(default, skip_serializing_if = "Option::is_none")]
pub delivery: Option<Delivery>,
```

`Delivery` is defined in `xeloxy-core`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    Send,
    Queue,
    Steer,
}

impl Default for Delivery {
    fn default() -> Self { Delivery::Send }
}
```

`follow_up_default` is a user preference (queue vs steer for Enter when busy),
stored in settings and sent with `ChatRequest` when the user explicitly picks
the modifier (Shift+Enter or the queue button). It is not part of `Delivery`.

### 3.2 `ChatReply` additions

Add one optional field:

```rust
/// Whether the message was queued instead of sent immediately.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub queued: bool,
```

`queued: true` tells the frontend to show the queue panel entry rather than
waiting for `chat_done` on this run id.

### 3.3 Persisted queue item (`xeloxy-tasks`)

New table `queued_messages` in `tasks.redb`, keyed
`<conversation_id>#<item_id>`. One row per queued message, owned by Rust:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedMessage {
    /// Stable id, e.g. `qmsg_<uuid>`.
    pub id: String,
    /// XELOXY conversation the message belongs to.
    pub conversation_id: String,
    /// The message text.
    pub text: String,
    /// How the message was admitted: "send", "queue", or "steer".
    pub delivery: Delivery,
    /// For steer items: the owner/session that requested it, so a steer from
    /// an earlier run is not re-admitted under a newer generation.
    pub steer_owner: Option<String>,
    /// Generation at which the steer was requested (invalidated by stop).
    pub steer_generation: Option<u64>,
    /// Monotonic order among steer items in this conversation.
    pub steer_order: Option<u64>,
    /// Attachments carried with the message (names/mime/paths, not file bytes).
    #[serde(default)]
    pub attachments: Vec<QueuedAttachment>,
    /// When the item was queued.
    pub created_at_ms: u64,
    /// Last admission transition.
    pub status: QueuedMessageStatus,
    /// Terminal reason when halted/failed.
    #[serde(default)]
    pub reason: Option<String>,
    /// Admission message id (OpenCode V2 inbox id) when admission is observed
    /// or unknown.
    #[serde(default)]
    pub admission_message_id: Option<String>,
    /// Number of admission/delivery attempts.
    #[serde(default)]
    pub attempts: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuedMessageStatus {
    Queued,      // waiting to be admitted
    Sending,     // delivery in flight
    Admitted,    // accepted into the session inbox
    Running,     // session reports busy for this item
    Unknown,     // admission not yet confirmed (never blindly resend)
    Completed,   // terminal reply observed
    Failed,      // terminal failure
    Cancelled,   // stopped by the user
}
```

### 3.4 `AppEvent` additions (`crates/xeloxy-core/src/events.rs`)

```rust
/// A message was queued durably.
Queued { run_id: String, conversation_id: String, item_id: String },
/// A queued item was admitted into the session.
Admitted { run_id: String, item_id: String },
/// Admission of a queued item is not yet confirmed; it will be probed.
AdmissionUnknown { run_id: String, item_id: String, message_id: String },
/// A queued item finished (reply or terminal failure).
QueuedDone { run_id: String, item_id: String, outcome: QueuedOutcome },
/// The queue for a conversation changed (item added/removed/reordered).
QueueChanged { conversation_id: String },
```

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuedOutcome { Completed, Failed, Cancelled }
```

### 3.4 Server-side admission precedence (`crates/xeloxy-ui/src/chat.rs` + `crates/xeloxy-tasks`)

The backend owns admission. For each conversation there is one logical drain
machine, persisted in `tasks.redb` and held in memory while the conversation is
open. Precedence rules:

1. **Only one item is admitted at a time** per conversation. The in-flight run
   owns the session until `chat_done` / stop / terminal failure.
2. **Ordinary (`queue`) items** require the session to be observed idle before
   admission. The backend probes session status (OpenCode `/api/session/{id}`
   or Rig equivalent) and admits the next ordinary item only when idle.
3. **Steer items** (`delivery: "steer"`) may be admitted while the session is
   running or awaiting observation, because OpenCode V2 accepts
   `delivery: "steer"` into an active session. Among steer items, the lowest
   `steer.order` goes first.
4. **Generation fencing**: every stop bumps the conversation's send generation.
   A queued claim stores the generation at claim time; if the generation differs
   at delivery, the claim is aborted and the item stays queued (never silently
   delivered under a newer run).
5. **Unknown admission**: when OpenCode V2 returns an ambiguous receipt
   (admission not confirmed), the item moves to `Unknown`, the message id is
   persisted, and admission is probed (read the inbox message). The item is
   never blindly resent. Probe retry interval 5s; admission observation timeout
   10s (mirrors the reference implementation's constants).
6. **Stop race**: a stop during admission cancels the in-flight send and bumps
   generation; queued items keep their status. A stop while a steer item is
   admitted in an active session interrupts that session turn.

`claim_queued_send(conversation_id, item_id, delivery, generation) -> bool`
returns true only when the drain phase is `ready` (or `running`/`awaiting`
for steer) and the claim transitions the phase to `sending`. A failed claim
leaves the item queued.

### 3.5 Persistence and crash recovery (`tasks.redb` tables + `chat.rs`)

New table `queued_messages` (section 3.3) plus a `conversation_queue_generation`
counter stored on the conversation record (or a new `conversation_queue_state`
column). All transitions are single redb write transactions:

- `queue(message)` → insert row status `Queued`, publish `Queued` event.
- `claim(item_id, generation)` → update status `Sending` inside the same
  transaction that checks generation.
- `admit(item_id, message_id)` → status `Admitted`, store
  `admission_message_id`, publish `Admitted`.
- `admission_unknown(item_id, message_id)` → status `Unknown`, publish
  `AdmissionUnknown`; start probe timer.
- `admission_observed(item_id)` → status `Admitted`/`Running`, publish
  `Admitted`.
- `completed(item_id)` → status `Completed`, publish `QueuedDone`, remove row.
- `failed(item_id, reason)` → status `Failed`, publish `QueuedDone`, keep row
  for the failure-recovery UI.
- `cancelled(item_id)` → status `Cancelled`, publish `QueuedDone`, remove row.

**Crash recovery**: on startup, the backend reconciles `queued_messages` rows
whose status is not terminal (`Queued`, `Sending`, `Admitted`, `Running`,
`Unknown`). `Queued` items are re-admitted by the drainer. `Sending`/`Admitted`
/`Running`/`Unknown` items whose run has no corresponding active run binding
are returned to `Queued` (their engine session may be gone after restart, so
they are re-seeded like `run_on_opencode` re-seeds history). `Unknown` items
are re-probed rather than resent. This improves on the reference implementation,
where queued metadata was not fully restart-durable.

Idempotency: each queue submission carries an idempotency key
(`queue:<conversation_id>:<item_id>`); a replayed submit is a no-op.

### 3.6 Frontend submission resolution (`assets/modules/actions.js`)

The composer send button resolves to one of `send`/`queue`/`steer`:

- Not busy → `send`.
- Busy + user pressed queue modifier → `queue`.
- Busy + user pressed steer modifier (or default `steer` and no modifier) →
  `steer`, but only advertised when the active engine is OpenCode V2; when Rig
  is active, `steer` maps to `stop-then-continue` (section 4.2).

`state.run` remains "one global run". When busy, the send button changes label
to "Queue" or "Steer" and a queue panel shows the waiting items. The current
stop button stops the in-flight run; stopping bumps the send generation so any
in-flight queued claim fails and items stay queued.

## 4. OpenCode and Rig execution paths

### 4.1 OpenCode V2 steer dispatch (`crates/xeloxy-engine/src/compat.rs` + `client.rs`)

`PromptDispatcher::send` gains a `delivery: Option<Delivery>` parameter and
forwards it to `EngineClient::prompt_v2(session_id, text, delivery)`:

- `None` / `Some(Delivery::Send)` → ordinary prompt (current behaviour, body
  has no `delivery` key).
- `Some(Delivery::Steer)` → body includes `"delivery": "steer"`. The backend
  only allows steer when the session is known active (running or awaiting
  observation); otherwise the item is queued and admitted when the session
  becomes idle, then re-delivered as steer. This matches the reference
  implementation's `delivery: "steer"` only for prompts admitted into an active
  V2 session.
- `Some(Delivery::Queue)` → not sent now; the queue/drainer owns it. The
  dispatcher returns an outcome telling `chat.rs` to persist and publish
  `Queued` instead of waiting for a stream.

`PromptReceipt.delivery` is echoed back so the caller can confirm the transport
honored the requested delivery.

### 4.2 Rig equivalent: stop-then-continue (`crates/xeloxy-ui/src/chat.rs` `run_on_rig`)

Rig has no native prompt-inbox or `delivery` steering API. XELOXY must define
its own interruption and continuation semantics and must **not** advertise Rig
steer as native engine steering:

- `queue` on Rig: persist the item, wait for the current Rig run to finish
  (`chat_done`), then feed the queued message as the next turn with the full
  history (the `synced_messages` prefix mechanism already exists).
- `steer` on Rig: stop the current Rig run (cancel token → `EngineClient`
  interrupt equivalent / drop the stream), then immediately run the steer
  message as a new turn with history. The transcript shows a stop boundary and
  a new user turn. The UI labels this "steer" but documents it as
  stop-and-continue, not mid-task adjustment of a live turn.

Rig `run_on_rig` already accepts `control.cancel`; steer reuses that token to
stop, then re-invokes the engine with the steer message appended to `history`.

## 5. Frontend UX (`assets/modules/actions.js`, `composer.js`, `app.js`)

- Composer send button: when not busy, "Send" → `send`. When busy, label
  becomes "Queue" (queue modifier) or "Steer" (steer modifier / default
  `follow_up_default === "steer"`). Steer is shown only when the active engine
  is OpenCode V2; with Rig the button offers "Queue" (and steer maps to
  stop-then-continue if the user explicitly chooses it).
- Queue panel: mounted in the composer accessory area when `queuedItems.length >
  0` (mirrors the reference implementation's queued-messages panel). Each row shows text, status
  (Waiting / Sending / Admitted / Unknown / Failed / Cancelled), a "Send now"
  button for failed items, remove, and edit. Drag to reorder.
- Steer items in an active session show "Sending..." while admitted.
- `state.run` stays one global run; `state.runId` gates `chat_delta`/`chat_done`
  as today. Queue transitions publish `Queued`/`Admitted`/`QueuedDone` events
  which `app.js` handles to update the panel and the transcript (queued items
  appear as pending user messages; `QueuedDone` replaces them with the answer or
  a failure notice).
- Failure recovery: a failed queued item can be retried ("Send now"), which
  re-queues it as a fresh claim. The failed text is never silently overwritten
  by a newer composer edit (the reference implementation's non-overwrite rule).

## 6. Regression matrix

| Case | Expected behaviour |
|------|-------------------|
| Idle session, `send` | Admits and runs immediately; `chat_done` ends the run. |
| Busy session, `queue` | Item persisted, `queued: true` reply, panel shows Waiting; runs after `chat_done`. |
| Busy session, `steer` (OpenCode V2 active) | `delivery: "steer"` into the active session; no wait for idle. |
| Busy session, `steer` (Rig) | Stop current run, run steer as next turn (stop-then-continue). |
| Two steer items while running | Lower `steer.order` admitted first; second waits. |
| Stop while item sending | Generation bumped; claim fails; item stays queued (not delivered under newer run). |
| OpenCode V2 unknown admission | Item → `Unknown`, message id persisted, probed every 5s up to 10s; never blindly resent. |
| Probe confirms accepted | Item → `Admitted`; no resend. |
| Probe confirms absent | Item → `Failed`; recovery offered. |
| Restart with non-terminal queued items | `Queued` re-admitted; `Sending`/`Admitted`/`Running`/`Unknown` returned to `Queued` and re-seeded; `Unknown` re-probed. |
| Newer composer edit while a failed queued item waits | Failed text kept; not overwritten by the newer draft. |
| Rig `queue` while Rig running | Waits for `chat_done`, then runs with full history. |

## 7. Files to touch (no changes yet)

- `crates/xeloxy-core/src/events.rs` — `AppEvent` queue variants + `QueuedOutcome`.
- `crates/xeloxy-core/src/lib.rs` (or new `delivery.rs`) — `Delivery` enum.
- `crates/xeloxy-tasks/src/conversation.rs` — `QueuedMessage`, `QueuedMessageStatus`.
- `crates/xeloxy-tasks/src/store.rs` — `queued_messages` table + CRUD + generation counter.
- `crates/xeloxy-ui/src/chat.rs` — `ChatRequest.delivery`, `ChatReply.queued`, `handle`
  queue/steer resolution, drainer calls, `run_on_opencode`/`run_on_rig` delivery
  passing, crash-recovery reconciliation at startup.
- `crates/xeloxy-ui/src/chat_cancel.rs` — stop bumps per-conversation send generation.
- `crates/xeloxy-engine/src/compat.rs` — `PromptDispatcher::send(delivery)`.
- `crates/xeloxy-engine/src/client.rs` — `prompt_v2` already accepts `delivery`;
  confirm `PromptReceipt.delivery` is surfaced.
- `crates/xeloxy-ui/src/lib.rs` — no new route (queue is handled inside `/api/chat`);
  SSE already carries `AppEvent`.
- `crates/xeloxy-ui/src/assets/modules/actions.js` — send/queue/steer resolution,
  queue panel driver, `chat_done` gating, failure recovery.
- `crates/xeloxy-ui/src/assets/modules/components/composer.js` — send/queue/steer
  button labels and queue-modifier chord.
- `crates/xeloxy-ui/src/assets/app.js` — handle new `AppEvent` types (`queued`,
  `admitted`, `admission_unknown`, `queued_done`, `queue_changed`).
- The comparison record this plan was written from has been removed from the
  project and is not distributed with it.

## 8. Open questions (deferred, not blocking)

- Per-conversation vs global queue: the plan uses per-conversation queues (one
  active run per conversation matches XELOXY's single `state.run`).
- Attachment bytes for queued items: only names/mime/paths are persisted; file
  bytes are re-read from disk at delivery time (XELOXY attachments are local
  files, not browser blobs).
- `follow_up_default` settings UI: a settings row for queue vs steer default
  (reference precedent) is a follow-up slice.

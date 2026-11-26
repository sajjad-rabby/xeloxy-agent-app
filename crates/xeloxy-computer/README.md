# xeloxy-computer

`xeloxy-computer` is an isolated Windows helper process for XELOXY's future native adapter. It has no listener, credential input, shell, or arbitrary process-execution feature.

## Transport

- One JSON request object per line on stdin.
- One JSON response object per line on stdout.
- The process exits when stdin closes.
- `--check` writes one readiness object and performs no desktop enumeration, capture, focus, or input.

Requests use an optional string `id` and a `command`:

```json
{"id":"1","command":"windows"}
```

Responses preserve the request `id` and contain exactly one of `result` or `error`:

```json
{"id":"1","ok":true,"result":{"windows":[]}}
{"id":"2","ok":false,"error":{"code":"invalid_arguments","message":"..."}}
```

## Stable window identity

Every target is an object containing all three identity fields:

```json
{
  "hwnd": "140234",
  "pid": 8124,
  "process_start_time": "133552612345678901"
}
```

`hwnd` and `process_start_time` are decimal strings so a JSON adapter cannot lose integer precision. A PID-only target is invalid. Resolution requires the current HWND, PID, and process creation time to match, so an HWND reused after a process restart does not resolve to the old app.

## Commands

- `windows`: visible top-level windows, titles, physical bounds, and stable identities.
- `apps`: running main-window processes with stable identity and executable path.
- `focus`: foreground the exact stable identity.
- `capture`: capture only that window. The result contains `frame_id` (SHA-256 of the frame), physical `width`/`height`/`bounds`, and `png_base64`.
- `input`: execute one bounded batch against a capture.
- `status`: report phase (`ready`, `working`, `paused`, `ended`), selected window, cleanup/termination state, cancel epoch, and continuation availability.
- `cancel`: idempotently cancel remaining input and release held keys/buttons. Does not terminate the helper.
- `pause`: explicitly pause the helper. Rejects input until `resume` is called. Releases held keys/buttons.
- `resume`: resume a paused helper. Rejects if not paused or if a cancel is pending.
- `close`: close the helper with confirmed termination. Releases held keys/buttons and sets phase to `ended`.
- `zoom`: read-only zoom of a target window. Takes `target` and a positive finite `factor`. Returns a capture frame with the zoom factor recorded.

Capture coordinates are **capture-relative physical pixels**. A matching input must use the capture's `target` and `frame_id`; the helper revalidates identity, geometry, minimization, and the current frame before dispatch.

## Input actions

The `input` command accepts at most 8 actions:

```json
{
  "id":"3",
  "command":"input",
  "target":{"hwnd":"140234","pid":8124,"process_start_time":"133552612345678901"},
  "frame_id":"<capture frame_id>",
  "actions":[
    {"action":"move","x":100,"y":200},
    {"action":"click","x":100,"y":200},
    {"action":"double_click","x":100,"y":200},
    {"action":"triple_click","x":100,"y":200},
    {"action":"right_click","x":100,"y":200},
    {"action":"scroll","x":100,"y":200,"delta_x":0,"delta_y":120},
    {"action":"drag","points":[{"x":10,"y":20},{"x":30,"y":40}],"duration_ms":100},
    {"action":"type","text":"hello"},
    {"action":"key","key":"ctrl+a"},
    {"action":"wait","duration_ms":100}
  ]
}
```

Limits: text 8000 characters, key spelling 16 characters, drag 256 points, wait/drag 5000 ms, and scroll delta +/-12000. The complete batch is parsed and validated before anything is dispatched. A matching capture is consumed by the input batch.

## Interruption and cleanup

Low-level mouse/keyboard hooks detect physical person activity while ignoring injected events, including XELOXY's own injection. The helper checks before each action and between typed characters. On interruption it stops the batch, releases held input, and returns `person_interrupted` with `may_have_acted: true` and `actions_replayed: false`.

Cancellation, errors, and EOF release held keys/buttons. `cancel` does not terminate the helper and is safe to repeat. `pause` explicitly stops input and sets the phase to `paused`; `resume` returns it to `ready`. `close` terminates the helper with confirmed or uncertain cleanup state.

Cancellation epochs: every `cancel` increments a cancel epoch. `input` captures the epoch before resetting the cancel flag; if a cancel was requested between the epoch capture and the reset, the reset is refused and the input batch returns `cancelled`. This guarantees a cancel-before-input-reset cannot be erased.

Paused-specific semantics: `input` is rejected while paused (`person_interrupted` with `may_have_acted: false`, `actions_replayed: false`). `status` reports `continuation_possible: true` only when the helper is paused with no pending cleanup. `resume` requires the matching epoch to proceed.

EOF cleanup uncertainty: when stdin closes, `end()` runs cleanup. If `release_all` cannot confirm all injected keys/buttons were released, `termination.cleanup_uncertain` is set to `true` and the process exits with status code 1. The broker can observe this via `status` before EOF.

## Lifecycle state machine

```
ready --(input)--> working --(dispatch ok)--> ready
ready --(input)--> working --(person_interrupted)--> paused
ready --(input)--> working --(cancelled)--> paused
ready --(cancel)--> paused
paused --(resume)--> ready
paused --(input)--> rejected (person_interrupted)
any --(close)--> ended
```

## Stable errors

`invalid_arguments`, `unsupported_action`, `target_unknown`, `target_moved`, `target_closed`, `observation_required`, `observation_expired`, `out_of_bounds`, `person_interrupted`, `dispatch_uncertain`, `cleanup_pending`, `cancelled`, and `unsupported_platform`.

Non-Windows targets compile to an explicit unsupported stub.

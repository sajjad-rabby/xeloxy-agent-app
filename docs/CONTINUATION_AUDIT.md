# XELOXY continuation audit

Written 2026-11-20 against the master continuity directive of the same date.
This records what is actually in the repository and on the machine, with the
evidence for each claim. It is not a plan; the plan is in
`docs/PLAN_RECHECK.md`.

## Method

Every row below was checked against a file, a route, a test run or a live
response. Where a claim comes from an earlier report rather than from a check
run today, the row says so.

The reference was compared byte for byte with the attached file:

| File | Bytes | SHA-256 |
|---|---|---|
| Attached `XELOXY_UI_REFERENCE.html` | 76,019 | `D738B02240C50D940D643237D0BF4DEDD36CD9D88BB53EA0BBABCBBC78518747` |
| Installed `docs/ui-reference/XELOXY_UI_REFERENCE.html` | 76,019 | `D738B02240C50D940D643237D0BF4DEDD36CD9D88BB53EA0BBABCBBC78518747` |

The two are the same file, so the installed copy was left alone.

## Evidence base

Commits on `wip/phase0-2026-11-07`:

| Commit | What it carries |
|---|---|
| `149c329` | Bounded child capture for `/api/hal`; settings merge for todos |
| `8d97a8b` | P1 rework snapshot before the frontend rebuild |
| `e03100e` | Reference installed; avatar module contract |
| `fbad023` | Master todo rewritten; frontend boundary recorded |
| `df8539b` | Frontend rebuilt as modules; engine run ends on the V2 execution event |

Gate run on 2026-11-20 against `df8539b`:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `cargo test --workspace` | 881 passed, 0 failed, 2 ignored |
| `cargo build --release --workspace` | exit 0, 1m46s |
| `tools/ui-smoke/smoke.js` | 38 of 38 checks passed |
| `tools/ui-crawl/crawl.js` | 20 screens crawled, 0 problems |
| `tools/visual/compare.js` | 8 screens compared, all within the 0.05 % tolerance |
| Secret scan on the staged diff | clean, 12 rules |

The visual comparison result per screen: new 0 %, dash 0.033 %, auto 0 %,
board 0 %, skills 0 %, tools 0 %, chat 0 %, settings 0 %.

## Completed and verified

### The frontend rebuild

`crates/xeloxy-ui/src/assets/modules/` holds 24 modules. The whole app is
drawn into `#root` from one store, the screens are reached through `[data-a]`
actions, and the profile gate comes first when the profile has a password.
`crates/xeloxy-ui/src/lib.rs` serves the modules through
`/assets/modules/{*path}` and reads them from disk when `XELOXY_DEV_UI` is on.

Verified by the smoke test (38 of 38), the crawler (0 problems) and the
visual comparison (8 of 8 within tolerance).

### The engine response delay

The V2 server ends a run with `session.execution.succeeded`. The old code
waited for `session.idle`, which the server never sends, so every answer ran
to the 300 second deadline.

`crates/xeloxy-engine/src/client.rs` now ends the wait on
`session.execution.succeeded` or `session.idle`, and turns
`session.execution.failed` or `session.error` into an error carrying the
reason the server gave. `crates/xeloxy-engine/src/tests.rs` covers both
paths.

Measured on the live sidecar: a chat reply now completes in 2 seconds. The
earlier run took 299 seconds.

### The board column rename

`POST /api/board/columns/rename` was added in
`crates/xeloxy-ui/src/board_api.rs` with `RenameColumnRequest { id, title }`.
It refuses an empty title, refuses a column that is not on the board, and
keeps the column id and the cards in it. Three tests cover it;
`cargo test -p xeloxy-ui board_api` passes 10 of 10.

### Provider connect and disconnect

`pc` opens the in-app prompt for an API key and calls
`POST /api/providers/connect` with `{ id, key }`. `pd` calls
`POST /api/providers/disconnect` with `{ id }`. The id comparison bug
between the string id from the catalog and the number from the button was
fixed.

Live check: `nvidia-nim` and `nvidia-riva` both read the one vault credential
`XELOXY/provider/NVIDIA_API_KEY` and both report connected. The crawler
confirms the connected set is the same before and after a crawl.

### The in-app prompt

Every `window.prompt` is gone. `state.prompt` holds the request,
`promptModal()` in `modules/views/modals.js` draws it on its own overlay, and
`pok` in `modules/actions.js` dispatches on the requested action. Enter
submits, Escape closes, and the typed text survives a redraw.

### The tool order

`tools/ui-smoke/smoke.js` and `tools/ui-crawl/crawl.js` now open the app at
its own address without the development fixtures, so they can be run in any
order. The smoke test also drops the log entries that `Log.enable` replays
from an earlier run, which had been counted against the current one.

## Completed but not integration-tested

### The Rig adapter

`crates/xeloxy-rig/` holds the engine, the permission layer, the provider
layer, the tools and 21 KB of tests. The adapter is not exercised by the
live sidecar test, and no live Rig run has been recorded.

### The voice and vision routes

`/api/voice/speak`, `/api/voice/transcribe`, `/api/vision/analyze_images`,
`/api/vision/capture` and `/api/hardware/microphone` exist and are wired to
the frontend. No live microphone or camera test has been run, because both
need the person present.

### The MCP supervisor

`crates/xeloxy-mcp/` and the `/api/mcp/*` routes cover add, update, remove,
test, permissions and the OAuth callback. The OAuth start route is missing,
so the sign-in flow cannot be driven from the UI. No fixture OAuth server
test has been written.

### The connector registry

`/api/connectors` lists the connectors. The registry does not yet carry the
full lifecycle the directive asks for: identity, transport, authentication,
readiness, retry, tool discovery, permission integration, secret storage,
removal and audit history.

## Partially implemented

### The board

Comments persist. `POST /api/board/comments` writes to the board store and
`GET /api/board/cards/{id}` reads them back, but the frontend never calls
the detail route. `modules/loader.js` sets `cm: []` on every card, so a
comment posted in the UI disappears from the screen on the next refresh even
though it is in the database.

Checklists do not persist at all. `UpdateCardRequest` in
`crates/xeloxy-ui/src/board_api.rs` has no checklist field, and the
`ckt` and `cka` actions post `{ id }` alone.

### The model popover

`modules/components/composer.js` is a faithful copy of the reference, which
means it carries the reference's own limits. The Engine button is drawn only
when `state.view === "new"`, so an existing chat has no engine choice. The
whole popover scrolls, so the Effort and Engine rows scroll out of reach
when the model list is long. The popover is positioned with a fixed
`left:18px;bottom:100%` and is not anchored to the chip or clamped to the
viewport.

### The sidebar

`modules/views/shell.js` matches the reference. The reference scrolls the
whole sidebar, so the profile row moves when the workspace list is long.
There is no draggable separator and no persisted width.

### The session rows

The right-click menu works: `app.js` opens `state.pop = { t: "chat" }` on
`contextmenu` over a `[data-a=chat]` row, and the menu offers Pin, Rename
and Delete with a confirmation. The three-dot button is still drawn on every
row, and the hover pin and delete icons the directive asks for are not there.

### The avatar panel

`modules/components/avatar-panel.js` draws the real canvas and keeps the
reference's bar and footer. The header still says "Avatar", the footer still
uses the reference's chips, and the Speak button is a label rather than a
call into the voice route.

### The MCP detail screen

`modules/views/tools.js` draws the detail screen as a screen, not a modal,
which is what the directive asks for. The Edit permissions button, the Sign
in button and the Retry button are all `data-a="T"` toasts.

### The settings

Every page in the reference's navigation exists in
`modules/views/settings.js`. The toggles that have no field in
`SaveSettingsRequest` toast "This setting is not saved yet." rather than
pretending to save.

### The dashboard

The counters come from the live session list, the live board and the live
provider list. The to-do list persists through `SaveSettingsRequest.todos`.
The Windows notification and the alarm are not implemented, and the
reference's "Test reminder in 5 s" button is not wired.

### The automations screen

`modules/views/automations.js` draws the reference's list, detail and create
modal. There is no scheduler in the Rust backend, so the screen has nothing
to read and write. A search of `crates/*/src/*.rs` for `automation`,
`scheduler` and `cron` returns only the frontend file name.

### The skills screen

`modules/views/skills.js` draws the reference's list, detail view, filters
and add modal. `GET /api/skills` returns the real skills on the machine.
The Add skill sheet does not write a skill folder, and the Edit and Remove
actions on a skill are toasts.

### The Kiri integration

`modules/views/settings.js` draws the reference's Integrations page, and the
Kiri toggle is disabled with a reason when Kiri is not found. The detection
is not real: the state comes from the frontend, and the only genuine Kiri
check in the repository is in `crates/xeloxy-installer/src/stages.rs`, which
looks for the `\\.\pipe\kiri` pipe and the data directory.

## Not implemented

- The automations scheduler, its run history and its missed-run handling.
- Windows notifications, the alarm sound, dismiss and snooze.
- A dashboard aggregate route.
- A runtime Kiri detection route and the Docker Engine API client.
- Container execution for shell commands, local MCP servers and skill
  scripts.
- The MCP OAuth start route and the fixture OAuth server test.
- A working MCP permissions editor.
- Model pin persistence and per-session model, engine and effort restore.
- Streaming and cancellation in the chat path.
- The file explorer, editor, diff, Git panel, terminal, task timeline and
  approvals inbox.
- The skill folder import, the skill front matter validation and the skill
  security tests.
- The licensing audit, the SBOM, the third-party notices and the installer.
- `docs/UI_WIRING.md`, `docs/openwork-ui/UI_WIRING.md` and
  `docs/openwork-ui/COVERAGE.md`.

## Blocked

| Item | Why | What unblocks it |
|---|---|---|
| NVIDIA-shaped fixture in `crates/xeloxy-security/src/redact.rs` | Rewriting history is irreversible | The person's decision. The fixture is fixed forward and left in place. |
| Avatar portrait redistribution rights | No licence or permission has been produced | A licence or written permission. The avatar is unchanged in the development build. |
| Which imported skills become built in | The choice changes what ships | The person's decision. |
| Kiri live test | Kiri is not installed | The person installs Kiri and is present. |
| Background reminder service | It would run without the person watching | Approval for a background service or a Windows startup entry. |
| Code signing | No certificate is available | An authorised certificate. Without one the installer ships unsigned and says so. |
| Slack live credentials | No credentials are held | The person supplies them. Slack is reached through an MCP connector only. |
| Webcam and Arc A380 hardware tests | Both need the person present | The person is present. |
| C: cleanup | It must follow a working E: install and reinstall | Approval after the installer passes. |

## Next actions

1. Implement the P1 overrides the directive names: remove the three-dot
   button, add the hover pin and delete icons, split the sidebar into three
   regions with a draggable separator, show Engine in existing chats, split
   the model list from the fixed action area, and rework the avatar panel
   header and footer.
2. Read the board card detail route so comments come back, and add a
   checklist field to the card store.
3. Write the automations scheduler, the notification path and the dashboard
   aggregate route.
4. Add the runtime Kiri detection route and the MCP OAuth start route.
5. Write the licensing audit, the SBOM and the installer.

The order follows the directive's P2 priority list. The engine delay is
already fixed and measured, so it no longer blocks the rest.

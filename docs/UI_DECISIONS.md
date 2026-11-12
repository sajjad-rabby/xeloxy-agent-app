# XELOXY UI DECISIONS

Log of design decisions made under the UI SPEC section 11 mandate (and implementation choices the spec left open). Format: Addition | Why | Evidence (test or screenshot) | Priority.

| Addition | Why | Evidence (test or screenshot) | Priority |
| --- | --- | --- | --- |
| Unknown tool actions map to the Connector capability in the approval gate | Fail closed: an action the mapper does not recognize gets the broadest gate instead of slipping through ungated | `unknown_actions_fall_back_to_the_connector_capability` (crates/xeloxy-ui/src/approval_bridge.rs) | P0 |
| Approval answers map Once/Always/Reject to the sidecar replies "once"/"always"/"reject" | The sidecar permission reply endpoint expects exactly these strings; the hub stores the richer enum | `the_answer_maps_to_the_sidecar_reply` (approval_bridge.rs) | P0 |
| Approval poller asks the sidecar permission endpoint every 750 ms and asks each request id once | The sidecar has no push channel; a short poll keeps the approval card near-instant without hammering the API; the seen-set prevents duplicate prompts for the same request | `each_request_is_asked_once` (approval_bridge.rs); poller wired in crates/xeloxy/src/main.rs and crates/xeloxy-desktop/src/main.rs | P0 |
| Approval REST surface: GET /api/approvals, POST /api/approvals/{id}, GET /api/approvals/grants, POST /api/approvals/revoke | The UI needs list, answer, grant listing and revocation over HTTP; revocation backs the spec P0 item "grants are listed and revocable in Settings -> Permissions" | `answered_requests_leave_the_pending_list`, `grants_list_and_revoke_round_trip` (crates/xeloxy-ui/src/lib.rs tests) | P0 |
| Rig effort mapping is family aware: Anthropic gets `effort`, Gemini gets `generationConfig.thinkingConfig.thinkingLevel`, everything else gets `reasoning_effort` | Spec section 10 requires engine adapters to map effort to their native option; a blanket `reasoning_effort` would be ignored or rejected by Anthropic and Gemini | `the_effort_travels_in_the_shape_the_provider_expects` (crates/xeloxy-rig/src/tests.rs) | P0 |
| OpenCode path records the chosen effort in the RunBinding but does not inject it into sidecar provider calls yet | No documented sidecar contract for passing reasoning effort through; the sidecar `ModelRef.variant` is a different concept. Guessing a parameter would be a silent no-op, which the spec forbids; the honest state is recorded and a visible notice is planned for WP-B | `a_run_is_bound_to_its_task_and_conversation` (crates/xeloxy-tasks/src/store.rs) | P0 |
| Chat refuses to send when the selected model does not accept the chosen effort level | Spec section 10: changing the model re-validates the effort; a visible error beats a silent substitution | effort validation in crates/xeloxy-ui/src/chat.rs (`ChatError::NoModel` with a plain-language message) | P0 |
| Effort is dropped (not errored) when the model is unknown or reports no levels | Spec section 10: if the model reports no levels, hide the control entirely; a missing model id means no effort contract exists | effort validation in crates/xeloxy-ui/src/chat.rs | P0 |
| The composer shows the engine that is actually running, and the effort chip only appears when the chosen model declares effort levels | The mockup's chip row is a promise about the truth of the app, not a decoration. All 88 catalogue models report `effort_levels: []`, so an effort chip would offer levels the backend refuses (`crates/xeloxy-ui/src/chat.rs` rejects a level the model does not accept) | `GET /api/models` on the live app: `effort_levels: []` for every model; the Effort control is absent from `docs/screenshots/wp-b-home.png` | P0 |
| The status chip reads `<engine> · <readiness>`, e.g. "OpenCode · Model ready" | The mockup names the engine and its state on one chip; the app must name the engine that answered, not a product label | `docs/screenshots/wp-b-home.png`; the smoke test reads `#engine-pill-label` and expects "OpenCode · Model ready" | P0 |
| The engine choice is spelled `opencode` in the API, the config file and the telemetry; `open_code` is still read | `EngineChoice::as_str` said `opencode` while serde wrote `open_code`, so the same value had two spellings and the UI had to guess which one the API would send | `crates/xeloxy-core/src/config.rs`: `#[serde(rename = "opencode", alias = "open_code")]`; live `GET /api/status` now returns `"engine_choice":"opencode"` | P0 |
| One global `[hidden] { display: none !important }` rule | Every author rule that sets `display` beats the browser's `[hidden]` rule. That is how the avatar's "needs WebGL" notice was drawn over a face that was working, and how the empty state stayed on screen under a live conversation | `docs/screenshots/wp-b-home.png`: the face is clean and the empty state is gone; the smoke test asserts `isEmpty === false` after a reply | P0 |
| The empty conversation is one grid column, and the stage leaves the flow entirely | Hiding the stage with `display:none` does not remove its track, so the panel landed in a zero-width column and every control was crushed | `docs/screenshots/wp-b-new-chat.png`; the smoke test asserts four visible starter cards | P0 |
| The avatar is built only when the stage is on screen | A WebGL context created inside a hidden panel is dropped by the browser, which left the stage claiming the face could not run | `ensureAvatar` in `crates/xeloxy-ui/src/assets/app.js`; `docs/screenshots/wp-b-home.png` | P0 |
| The reply bubble only appears when the avatar is docked | With the face on the stage the transcript already carries the reply; a bubble over the face only hid it | `docs/screenshots/wp-b-home.png` | P1 |
| The attach button reads a local file as text and puts it in the composer, capped at 256 KB | The desktop shell has no native file dialog and the API has no upload endpoint, so the only honest way to "attach" is to read the file on this machine and show the person the text before it is sent. The cap keeps one paste from filling the transcript | `docs/UI_SPEC.md` section 13; the file is read with `File.text()` in `app.js` | P1 |
| Fonts are the `system-ui` stack; the favicon is an inline data-URI SVG | The directive allows bundling or system fonts and forbids remote fonts, scripts and images | `crates/xeloxy-ui/src/assets/styles.css` `--font`; `index.html` favicon link | P0 |
| The rail's Recent list scrolls on its own so the Projects group stays in sight | With a dozen conversations the rail grew past the window and pushed the projects off the bottom | `#rail-sessions { max-height: 38vh; overflow-y: auto; }`; `docs/screenshots/wp-b-home.png` | P1 |
| The nav items carry inline SVG icons that replace the labels when the rail is narrow | The spec asks for icons only under 800 px. Without icons the collapsed rail was a column of empty buttons, which are invisible controls | `docs/screenshots/wp-b-800x600.png` | P0 |
| At 900 px and below the conversation takes a single grid column and the avatar becomes a fixed dock above the composer | The stage leaves the flow at that width, so a zero-width first column would crush the conversation into the rail; the dock also needs to clear the composer | `docs/screenshots/wp-b-800x600.png` | P0 |
| The add sheet has no "Permissions & network" row and no network or permission fields | See the clarification row below. The permissions and the network are the app's safe defaults, decided by the backend, not choices the form asks for | `docs/screenshots/wp-b-tools-and-mcp-sheet-remote.png`; `tools/ui-smoke/smoke.js` checks that the sheet has no permissions row | P0 |
| A new server gets the safe defaults from the backend, and the choices the client sends are ignored | The add form must not be able to widen a server's reach by accident. The allowed origin is derived from the server's own URL, the permissions are empty, a local server may not reach the network, and a private address is refused until the person allows it | `a_new_remote_server_gets_the_safe_defaults` and `a_new_local_server_may_not_reach_the_network` (crates/xeloxy-ui/src/tests.rs) | P0 |
| A server the network policy refuses is recorded, and its details offer "Allow this address" | A refused server has to be visible and explainable, or the person cannot act. The address is only allowed by an explicit click, it applies to that one server, and it is never loosened silently | `a_refused_server_keeps_its_reason_and_its_state` (crates/xeloxy-mcp/src/tests.rs); `docs/screenshots/wp-b-tools-and-mcp-details-failed.png` | P0 |
| The status column reads in plain words ("Connected", "Could not reach the server", "Needs sign-in") and the raw error is only in the details | The table is for scanning. The full supervisor message, including the HTTP status and the URL, belongs in the details panel where it can be read properly | `docs/screenshots/wp-b-tools-and-mcp.png`; `tools/ui-smoke/smoke.js` checks that no raw HTTP status, URL or transport error appears in the status column | P0 |
| The MCP status comes from the supervisor, which records a state and a reason for every server | The supervisor is the only thing that knows whether a server is running. The interface used to derive a state from two booleans, which could claim a server was connected while it was not | `McpServerState` and `classify_start_failure` (crates/xeloxy-mcp/src/supervisor.rs); the live table shows Connected, Failed and Needs sign-in from real servers | P0 |
| A static access token is stored in the vault and sent with every request; the browser sign-in flow is not built | The MCP crate has no OAuth client: there is no token-endpoint discovery, no client registration and no refresh, so a Client ID and a Client secret would do nothing. The token path is real and is the alternative the interface offers. The browser flow belongs to WP-C | `mcp-echo-server.js` and `mcp-unauthorized-server.js` (tools/ui-smoke/fixtures); `an_access_token_never_reaches_the_registry_file` and `a_secret_is_only_ever_shown_masked` (crates/xeloxy-ui/src/tests.rs) | P0 |
| The row action follows the state: Disable and Details when connected, Sign in and Details when the server wants a sign-in, Retry and Details when it failed, and no button while it is starting | A row must offer the action that works for that state. The Sign in button opens the server's sign-in section; it never pretends a flow that does not exist | `docs/screenshots/wp-b-tools-and-mcp.png`; `tools/ui-smoke/smoke.js` checks the actions per state | P0 |
| The interface says a local server is not put in a sandbox | A local MCP server is a process that runs with the account of the person who started the app. The permissions it declares are checked against each tool call and the approval gate asks first; they do not confine the process | `docs/screenshots/wp-b-tools-and-mcp-details-signin.png`; `docs/UI_DECISIONS.md` below | P0 |

### Clarification: where the "Permissions & network" row came from, and the Rig adapter

**Where it came from.** The row was in the add sheet because the approved
mockup shows it, and because the earlier WP-B instruction repeated the
mockup's wording ("OAuth and Permissions & network collapsed with safe
defaults"). `docs/UI_SPEC.md` section 3 says the same thing: "Add-server side
sheet: ... OAuth and Permissions & network collapsed with safe defaults (no
shell, no file writes), allowed origin auto-filled from the URL". So it was a
requirement carried from the spec and the mockup into the first build of the
sheet, not an idea that came from the code.

**The Rig adapter has no bearing on it.** Rig does not read that row and does
not depend on it. Rig needs HTTPS to the providers that are already connected
through the router, and its tool calls, including MCP tool calls, use the
same registry, the same approval gate and the same audit log as every other
path. The network policy and the declared permissions of an MCP server are
enforced by the MCP supervisor and the approval hub, not by Rig, so Rig
neither needs nor is affected by per-server network fields in a form.

**What changed, and why.** The row is gone from the add sheet. The
permissions and the network are the app's safe defaults: a new server starts
with no shell, no file writes and no network grants, the allowed origin comes
from the server's own URL, and a private address is refused until the person
allows that one address from the server's details. The Permissions section
moved to the details view, where it changes a server's defaults later. The
reason for the change is the mechanism, not taste: the registry, the gate and
the audit log are shared, so the per-server choices do not need to be made in
a form that could widen a server's reach by accident.

**What is ENFORCED for a local stdio server, and what is only RECORDED.**

| | What happens |
|---|---|
| ENFORCED | The process is started only when the server is enabled, and it is stopped when the server is disabled or removed. It is killed with the app. The configuration is validated before the process starts. The server may not reach the network. A skill-provided server is refused until the person reviews it. Each tool call is checked against the declared permissions and the approval gate asks before one is used; a standing grant can be revoked in Settings -> Permissions. |
| RECORDED | The command line and its arguments. The permissions the server declares. The allowed origin. The access token, which lives in the vault and is never written to the registry file. |
| NOT PRESENT | There is no sandbox. The process runs with the account of the person who started the app, with the file access that account has. The interface says so in the server's details rather than implying a confinement that does not exist. |

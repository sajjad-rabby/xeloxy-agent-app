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
| The whole shell is rebuilt on the OpenWork desktop structure, after the OpenWork renderer was read with REA and then looked at in the running app | The person asked for the OpenWork interface and its features, with XELOXY's own ideas in it. The structure, the layout and the interaction model are followed; no OpenWork code, asset, string or icon is copied | `research/openwork-ui/structure.md` (814 lines) and the screenshots beside it; `docs/screenshots/parity/parity-openwork-session.png` | P0 |
| The settings are a hub of cards with a grouped navigation, the way the OpenWork settings are | The OpenWork settings are a card hub, not a flat list of tabs. The cards open the screens: Preferences, Permissions, Library, Advanced, Engines, Ollama, Appearance, Voice & avatar | `docs/screenshots/wp-b-shell-settings.png`; `tools/ui-smoke/smoke.js` checks the hub and every screen | P0 |
| The avatar moved into the right panel | The OpenWork frame has a right panel for the workspace; the avatar needs a home that does not take the conversation's width, and a collapsed tile keeps it on screen | `docs/screenshots/wp-b-shell-session.png`; `tools/ui-smoke/smoke.js` checks that the panel collapses and comes back | P0 |
| The profile is local: a name, an optional password in the vault, and a local sign-in | XELOXY has no cloud account. The name is in the profile directory; the password is in the OS credential store, and the interface only ever reports that one is set | `crates/xeloxy-ui/src/profile_api.rs`; `the_local_profile_is_stored_and_read_back` (crates/xeloxy-ui/src/tests.rs) | P0 |
| The workspaces are named folders that can be added, renamed and removed | The OpenWork sidebar groups the sessions under workspaces. XELOXY keeps the conversations bound to a folder and names the folder in the registry, so renaming a label never touches the history | `crates/xeloxy-ui/src/settings_api.rs`; `the_settings_round_trip_through_the_profile_directory` | P0 |
| The mouth is driven by the voice engine's viseme frames on the audio clock | The backend already returns the viseme frames with the audio, and nothing was calling the avatar with them, so the lips could not be in step with the sound | `docs/screenshots/wp-b-shell-settings-voice.png`; `tools/ui-smoke/smoke.js` checks that the mouth moves while the voice speaks | P0 |
| The cloud voice providers are offered in the voice screen, with a connect action for the ones that need a key | The catalogue already carries ElevenLabs, OpenAI, MiniMax, NVIDIA NIM, Groq, Deepgram and Cartesia. A cloud voice needs its provider key, and the key is the only thing missing | `docs/screenshots/wp-b-shell-settings-voice.png` | P1 |
| The engine update card is built and the updater is not | The card, the mode and the note are real; the check and the install buttons are disabled with the reason, because the updater itself belongs to WP-H. With the mode Off the app makes no request at all, and a test proves the mode is stored and that Off allows no request | `docs/screenshots/wp-b-shell-settings-engines.png`; `the_update_mode_is_stored_and_off_means_no_request` | P0 |
| The composer's add menu offers files, skills and connectors | The OpenWork add menu carries those entries. Only the ones with a real backend are here | `docs/screenshots/wp-b-shell-session.png`; `tools/ui-smoke/smoke.js` checks the menu | P1 |
| The effort levels come from the provider's own documentation, and the interface says where they were read and that they are not yet proven | The levels are the provider's vocabulary, not the app's. A catalogue entry is not a promise, so every one of them carries its source URL, the date it was read, and the words "Catalog, unverified until a live call proves them" | `crates/xeloxy-router/src/effort.rs`; `docs/screenshots/wp-b-effort-menu.png`; `tools/ui-smoke/smoke.js` checks the chip and the menu | P0 |
| A model with no documented levels gets no effort control at all | The spec says never show a dead control. AI21's chat API has no effort parameter, and the Llama 4 cards document no thinking mode, so those models get nothing | `docs/screenshots/wp-b-effort-none.png` | P0 |
| With OpenCode the effort chip says the effort is not applied; with Rig it says the adapter maps it | The OpenCode sidecar contract does not carry an effort, so a level would be a silent no-op. The Rig adapter maps the level to the provider's own option by family | `docs/screenshots/wp-b-effort-chip.png` | P0 |
| The local runtime's own ladder is preferred over the catalogue when it reports one | The Ollama API reports a `thinking` object with the exact `values` and the `default` for a model at runtime, which is proof rather than a catalogue entry | `docs/UI_DECISIONS.md`, effort row above; the runtime path is queued for the provider work | P1 |
| The bottom status bar is gone, and its facts moved into the status chip's details | The OpenWork frame has no bottom bar. The provider state and the profile path are in the details panel behind the chip, which lists every fact the bar used to carry | `docs/DATA_HONESTY.md`; `docs/screenshots/wp-b-shell-session.png` | P0 |
| The first run asks for the local profile before anything else | XELOXY has no cloud account, so there is nothing to sign in to until the person says who they are. The password is optional and lives in the vault | `docs/screenshots/wp-b-first-run.png` | P0 |
| The nav items carry inline SVG icons that replace the labels when the rail is narrow | The spec asks for icons only under 800 px. Without icons the collapsed rail was a column of empty buttons, which are invisible controls | `docs/screenshots/wp-b-800x600.png` | P0 |
| The collapsed avatar panel clips its contents and shows a round tile | The panel was 72 px wide but the canvas inside it was 71 x 720, so the face was drawn as a tall dark ellipse that painted over the interface next to the panel. The panel now clips, and the stage becomes a 72 px circle when collapsed | `docs/screenshots/wp-b-avatar-collapsed.png`; `tools/ui-smoke/smoke.js` checks that the canvas is square and inside the panel | P0 |
| The camera button sits in the avatar panel, and the capture note sits with it | The webcam is the face's eyes, so the control belongs with the face and not in a separate settings screen. The backend owns the consent: the capture starts in `awaiting-permission` and only runs after the person grants it | `crates/xeloxy-ui/src/vision_api.rs`; `crates/xeloxy-ui/src/assets/app.js` `toggleCamera` | P0 |
| Auto picks the engine by what the task needs, and the manual switch stays | The person asked for a manual switch apart from Auto, and for Auto to follow the decision about the task. The router already classifies the task, so Auto uses that: a task that needs tools goes to OpenCode, because the in-process engine has no tools registered; a task with an effort level goes to Rig, because that is the engine that applies the level; anything else goes to OpenCode when it is ready. The wider decision engine that scores engines against a task is not built, and the interface does not claim it is | `crates/xeloxy-ui/src/engine_router.rs` `select_for_task`; the tests `a_task_that_needs_tools_goes_to_the_opencode_engine`, `a_task_that_needs_tools_never_falls_back_to_the_engine_without_tools`, `an_effort_level_goes_to_the_engine_that_applies_it` | P0 |
| Slack is reached through an MCP server, and the app has no Slack feature of its own | The person decided this. One registry, one approval gate and one audit log serve every path, so a first-class Slack panel would be a second way into the same thing | `docs/MASTER_TODO.md` WP-F | P0 |
| At 900 px and below the conversation takes a single grid column and the avatar becomes a fixed dock above the composer | The stage leaves the flow at that width, so a zero-width first column would crush the conversation into the rail; the dock also needs to clear the composer | `docs/screenshots/wp-b-800x600.png` | P0 |
| The add sheet has no "Permissions & network" row and no network or permission fields | See the clarification row below. The permissions and the network are the app's safe defaults, decided by the backend, not choices the form asks for | `docs/screenshots/wp-b-tools-and-mcp-sheet-remote.png`; `tools/ui-smoke/smoke.js` checks that the sheet has no permissions row | P0 |
| A new server gets the safe defaults from the backend, and the choices the client sends are ignored | The add form must not be able to widen a server's reach by accident. The allowed origin is derived from the server's own URL, the permissions are empty, a local server may not reach the network, and a private address is refused until the person allows it | `a_new_remote_server_gets_the_safe_defaults` and `a_new_local_server_may_not_reach_the_network` (crates/xeloxy-ui/src/tests.rs) | P0 |
| A server the network policy refuses is recorded, and its details offer "Allow this address" | A refused server has to be visible and explainable, or the person cannot act. The address is only allowed by an explicit click, it applies to that one server, and it is never loosened silently | `a_refused_server_keeps_its_reason_and_its_state` (crates/xeloxy-mcp/src/tests.rs); `docs/screenshots/wp-b-tools-and-mcp-details-failed.png` | P0 |
| The status column reads in plain words ("Connected", "Could not reach the server", "Needs sign-in") and the raw error is only in the details | The table is for scanning. The full supervisor message, including the HTTP status and the URL, belongs in the details panel where it can be read properly | `docs/screenshots/wp-b-tools-and-mcp.png`; `tools/ui-smoke/smoke.js` checks that no raw HTTP status, URL or transport error appears in the status column | P0 |
| The MCP status comes from the supervisor, which records a state and a reason for every server | The supervisor is the only thing that knows whether a server is running. The interface used to derive a state from two booleans, which could claim a server was connected while it was not | `McpServerState` and `classify_start_failure` (crates/xeloxy-mcp/src/supervisor.rs); the live table shows Connected, Failed and Needs sign-in from real servers | P0 |
| A static access token is stored in the vault and sent with every request; the browser sign-in flow is not built | The MCP crate has no OAuth client: there is no token-endpoint discovery, no client registration and no refresh, so a Client ID and a Client secret would do nothing. The token path is real and is the alternative the interface offers. The browser flow belongs to WP-C | `mcp-echo-server.js` and `mcp-unauthorized-server.js` (tools/ui-smoke/fixtures); `an_access_token_never_reaches_the_registry_file` and `a_secret_is_only_ever_shown_masked` (crates/xeloxy-ui/src/tests.rs) | P0 |
| The row action follows the state: Disable and Details when connected, Sign in and Details when the server wants a sign-in, Retry and Details when it failed, and no button while it is starting | A row must offer the action that works for that state. The Sign in button opens the server's sign-in section; it never pretends a flow that does not exist | `docs/screenshots/wp-b-tools-and-mcp.png`; `tools/ui-smoke/smoke.js` checks the actions per state | P0 |
| The interface says a local server is not put in a sandbox | A local MCP server is a process that runs with the account of the person who started the app. The permissions it declares are checked against each tool call and the approval gate asks first; they do not confine the process | `docs/screenshots/wp-b-tools-and-mcp-details-signin.png`; `docs/UI_DECISIONS.md` below | P0 |
| A reply streams in as fragments, and the finished answer replaces them | The Rig engine emits text as it is produced, and waiting for the whole answer made a slow model look frozen. Each fragment carries the run id, so a fragment from an abandoned run cannot land in the next one. The fragments are provisional: the final reply is the authority and replaces them, so a provider that rewrites its text mid-stream cannot leave a wrong half on screen | `the_fragments_stream_in_order_and_the_final_text_wins` (crates/xeloxy-rig/src/tests.rs); `a_chat_fragment_carries_its_run_id_and_text` and `every_subscriber_receives_each_fragment` (crates/xeloxy-core/src/events.rs); live CDP probe: 9 `chat_delta` events joining to the exact reply | P0 |
| Streaming is real only on Rig, and the OpenCode sidecar answers in one piece | The sidecar's transport returns a complete JSON reply and offers no SSE channel, so there is nothing to stream. Claiming otherwise would be a false promise, so the interface simply fills the row when the answer arrives; the difference is in the engine, not in a setting | `crates/xeloxy-ui/src/chat.rs`: `run_on_rig` publishes deltas, `run_on_opencode` does not | P0 |
| With `XELOXY_DEV_UI` set, the UI files are served from the source tree instead of the embedded copies | Every HTML/CSS/JS change otherwise needed a full 80-second release rebuild before it could be looked at. The mode is off unless the variable is set, sends `Cache-Control: no-store`, and never reads the vendored Three.js files from disk, so a release build behaves exactly as before | live check on the release binary: `cache-control: no-store`, a marker appended to `styles.css` appeared on reload with no rebuild, and vanished again after the file was restored | P1 |
| The chat reply is read out of the server's `{ok, reply: {...}}` envelope | The server wraps the answer, the model and the engine in an object; reading `data.reply` as the text rendered `[object Object]` and left the status saying "No reply yet". The smoke test now fails if a reply is ever a serialised object, and if the model that answered is left unset | `tools/ui-smoke/smoke.js`: "the reply is the answer text, not a serialised object"; 72/72 on the release build | P0 |
| A conversation row carries a `⋯` menu with Rename, Pin and Delete, instead of a hover `×` that deleted on the spot | The `×` was one click from destroying a transcript, with the browser's own `confirm()` as the only guard. A row menu puts the destructive action behind a named item, and the three actions a person wants on a conversation are reachable without opening it | `docs/UI_DECISIONS.md` row below; `tools/ui-smoke/smoke.js`: "a conversation row offers rename, pin and delete" | P0 |
| Deleting a conversation asks in the app's own dialog, and cancelling leaves it alone | A native `confirm()` cannot be styled, cannot say what is lost, and on some hosts can be suppressed by the webview. The dialog says the transcript is removed from this machine and cannot be recovered | `tools/ui-smoke/smoke.js`: "deleting asks in the app's own dialog before anything is removed", "cancelling the delete leaves the conversation in place" | P0 |
| A pinned conversation has its own group above Recent, and pinning does not touch the recency stamp | Pinning is a display choice, not an edit: if it bumped `updated_at_ms` the conversation would jump to the top of Recent the moment it was unpinned, which is the opposite of what the person asked for. The store therefore has a metadata write that leaves the timestamp alone | `a_pinned_session_comes_first` (crates/xeloxy-ui/src/sessions.rs); `update_conversation_meta` (crates/xeloxy-tasks/src/store.rs); `tools/ui-smoke/smoke.js`: "pinning moves a conversation into its own group and out of Recent" | P1 |
| A blank name is refused by the backend, and a new conversation is named from its first message | A conversation with no name is a row that cannot be told from the next one, so the rule lives in the store rather than in the dialog. Naming it from the first message means the rail reads like a list of what the person was working on | `a_blank_rename_is_refused` and `a_session_can_be_renamed` (crates/xeloxy-ui/src/sessions.rs); `sessionTitleFrom` in `app.js` | P1 |
| A draft is stored on the conversation, not in browser storage | The shell serves on a random port, so the page origin changes on every launch and `localStorage` would not survive a restart. The conversation is already on disk, so the draft goes there with it | `crates/xeloxy-tasks/src/conversation.rs`; `crates/xeloxy-ui/src/sessions.rs` | P1 |
| Typing a draft does not touch the conversation's recency stamp | A draft is not activity. If it bumped `updated_at_ms`, a conversation would jump to the top of Recent because someone was still writing in it | `a_draft_is_kept_and_does_not_reorder_the_rail` | P1 |
| The draft is saved a moment after typing stops, and the composer is cleared when the message is sent | A keystroke is not a request: saving on every character would write the conversation file on every character. The draft is cleared on send because what was typed is now in the transcript | `tools/ui-smoke/smoke.js`: "a draft stays with its conversation when you come back to it" | P1 |
| Ctrl+K opens the command palette, Ctrl+N opens a new session and Ctrl+Shift+F opens the session search | The spec asks for the palette and the new-chat shortcut, and the rail's search button has always promised Ctrl+Shift+F without binding it. A shortcut named in the interface and not bound is a promise the app does not keep | `tools/ui-smoke/smoke.js` checks all three | P1 |
| The palette offers the screens that work, the conversations and the actions, and nothing else | The screens are read from the rail itself, so the palette cannot offer a screen the rail does not. An entry that does nothing is worse than no entry | `tools/ui-smoke/smoke.js`: "Ctrl+K opens the command palette with the screens, the conversations and the actions" | P1 |
| The shortcuts do nothing while the profile gate is up | The gate is a lock screen: the app behind it is there, but the person cannot use it until they sign in. A shortcut that works through the lock screen would act on an app nobody is looking at | `tools/ui-smoke/smoke.js` signs in before it drives the interface | P1 |

### The effort levels, and where they come from

The levels were read from each provider's own documentation on 2026-11-12.
They are a catalogue, not a promise: every model that carries levels also
carries the URL they were read from, and the interface says "Catalog,
unverified until a live call proves them".

| Family | Levels | Source |
|---|---|---|
| OpenAI | none, minimal, low, medium, high, xhigh, max | https://developers.openai.com/api/docs/guides/reasoning |
| Anthropic | low, medium, high, xhigh, max | https://platform.claude.com/docs/en/build-with-claude/effort |
| Google Gemini | minimal, low, medium, high | https://ai.google.dev/gemini-api/docs/thinking |
| DeepSeek | none, low, high, max | https://api-docs.deepseek.com/api/create-chat-completion |
| Groq | none, default, low, medium, high, xhigh | https://console.groq.com/docs/reasoning |
| xAI | none, low, medium, high, xhigh | https://docs.x.ai/developers/model-capabilities/text/reasoning |
| Mistral | none, minimal, low, medium, high, xhigh, max | https://docs.mistral.ai/inference/conversations/reasoning |
| Cohere | none, high | https://docs.cohere.com/docs/compatibility-api |
| Together | low, medium, high | https://docs.together.ai/docs/inference/chat/reasoning |
| Fireworks | none, low, medium, high, xhigh, max | https://docs.fireworks.ai/guides/reasoning |
| Meta (Muse) | minimal, low, medium, high, xhigh, max | https://dev.meta.ai/docs/reasoning |
| NVIDIA NIM | low, medium, high | https://docs.nvidia.com/nim/large-language-models/latest/reasoning-model.html |

**Families that document no levels.** AI21's Jamba chat API has no effort
parameter (its `budget` belongs to Maestro, an orchestrator, not a chat
model), and the Llama 4 model cards document no thinking mode. Those models
get no effort control.

**How many models have them.** Across the first-party catalogues of those
families, roughly 167 model entries publish a named ladder. In XELOXY's own
catalogue 4 of the 88 models carry levels today, all of them the NVIDIA
Nemotron models this machine actually has.

**The local runtime can prove them.** Ollama's `/api/show` returns a
`thinking` object with the exact `values` and the `default` for a model, and
its `capabilities` array names `thinking`. That is a live per-model ladder
rather than a catalogue entry, and it is the preferred source when a local
runtime reports one.

**Where the effort goes.** OpenCode's sidecar contract does not carry an
effort, so the chip says so instead of implying a level was applied. The Rig
adapter maps the level to the provider's own option by family: Anthropic
gets `effort`, Gemini gets `thinkingLevel`, everything else gets
`reasoning_effort`.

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

**Why the row is gone.** The permissions and the network are the app's safe
defaults now: a new server starts with no shell, no file writes and no
network grants, the allowed origin comes from the server's own URL, and a
private address is refused until the person allows that one address from the
server's details. The Permissions section moved to the details view, where it
changes a server's defaults later. The reason is the shared mechanism, not
taste: the registry, the gate and the audit log are one thing, so the form
does not need to be able to widen a server's reach by accident.

**What is ENFORCED for a local stdio server, and what is only RECORDED.**

| | What happens |
|---|---|
| ENFORCED | The process is started only when the server is enabled, and it is stopped when the server is disabled or removed. It is killed with the app. The configuration is validated before the process starts. The server may not reach the network. A skill-provided server is refused until the person reviews it. Each tool call is checked against the declared permissions and the approval gate asks before one is used; a standing grant can be revoked in Settings -> Permissions. |
| RECORDED | The command line and its arguments. The permissions the server declares. The allowed origin. The access token, which lives in the vault and is never written to the registry file. |
| NOT PRESENT | There is no sandbox. The process runs with the account of the person who started the app, with the file access that account has. The interface says so in the server's details rather than implying a confinement that does not exist. |

**On Rig and the add sheet.** No network or permission field is in the add
sheet, and Rig is not the reason: Rig has nothing to do with the sheet's
fields. The reason is that one registry, one gate and one audit log serve
every path, Rig included, so the per-server choices belong to the details
view where they can be changed with their consequences in view.

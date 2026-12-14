# XELOXY master to-do list


> **The captures this record names were replaced on 2026-11-27.** They
> showed the pre-glass interface. The current set is in
> `docs/screenshots/`, and the mapping is in
> `docs/screenshots/README.md`. The findings below are unchanged; a state
> that is no longer captured on its own is asserted by
> `tools/ui-smoke/smoke.js` in the running application.
This file is the single place that says what is done, what is in flight and what is
still open. It is updated at every commit. The source of truth for the UI is
`docs/UI_SPEC.md`; the record of UI decisions is `docs/UI_DECISIONS.md`; the
evidence matrix is `BUILD_STATUS.md`.

Last updated: 2026-11-18, at the smoke-fixes and answer-cap commit.

## Status legend

| Status | Meaning |
|---|---|
| DONE | Implemented and verified with evidence (a test, a command, an API result or a screenshot). |
| IN PROGRESS | Being worked on right now. |
| OPEN | Not started. |
| CARRIED GAP | Known defect or missing evidence that survives from an earlier package. |
| NEEDS USER | Blocked on the person: a credential, hardware, a deletion approval or a missing file. |

## Packages

### WP-A: walking skeleton — DONE

Vault to providers, readiness truth, canonical store, engine router, model
selection, approval gate, chat end to end, live NIM and Rig runs.

Evidence: commits `e0b32b0` (feat) and `6a4ee3f` (docs audit). Full gate green:
`cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace` 720 passed, 0 failed, 2 ignored. Live chat verified
twice against the real sidecar. Screenshots in `docs/screenshots/`.

### WP-B: UI shell redo, B1 to B4, avatar — IN PROGRESS

The shell is now the reference desktop structure, read with REA and then
looked at in the running application. The evidence that was read at the time
is not kept in this repository; the side-by-side images are in
`docs/screenshots/parity/`.

| Sub-step | Status | Notes |
|---|---|---|
| B1 shell (rail, top bar, status bar, views) | DONE | The reference frame: a 256 px sidebar, a 40 px top bar, the content and the right panel. The rail carries the titlebar row, the brand row, New session, the navigation, the workspace groups, "Show N more" and the profile footer. |
| B2 chat (streaming, Stop, Retry, Copy, inline approval card, sessions CRUD and search, drafts) | IN PROGRESS | The inline approval card is done and was captured from a real pending request. Stop, Retry and Copy are in the transcript. Streaming replies are done on Rig: each text fragment carries the run id, the transcript fills in, and the finished answer replaces the fragments; the OpenCode sidecar answers in one piece, so its replies arrive whole. Sessions: create, open, rename, pin, delete behind an in-app confirmation, and search across titles and workspaces are done; a new conversation is named from its first message and a blank name is refused. Drafts are done too: a draft is kept on its conversation, comes back when that conversation is opened again, and never reorders the rail. The command palette is done: Ctrl+K searches the screens, the conversations and the actions, Ctrl+N starts a new session and Ctrl+Shift+F opens the session search. The room comes back as it was left: the window opens at the size and the place it was left at, the avatar stage comes back minimized if it was minimized, and the project that was open last is the one that opens now. A minimized window is not remembered as a place or a size, so the window never opens at no size. The effort follows the model: changing the model re-checks the level, and a level the new model does not take is reset with a notice. |
| B3 Tools & MCP plus Settings | IN PROGRESS | The MCP screen follows the mockup with the real supervisor states. The settings are the reference hub with eight screens. A separate Local models screen, a pinned group and a command palette are still to do. |
| Avatar (renders at all sizes, real states, WebGL fallback) | IN PROGRESS | The face lives in the right panel and is built only when the panel has a box. The lip sync is driven by the voice engine's viseme frames on the audio clock. The real states are partly wired. |
| Narrow-layout fixes | DONE | The rail becomes icons, the right panel becomes a tile and the composer stacks under 640 px. |
| B4 mockup parity | DONE | The mockup parity images are in `docs/screenshots/parity/`. |
| The local profile (name, local password, local sign-in) | DONE | The name is in the profile directory, the password in the OS vault, and the app asks for the password before it opens. |
| The workspace system | DONE | Named folders that can be added, renamed and removed. |
| The engine update card | IN PROGRESS | The card, the mode and the note are real; the updater itself is WP-H. |
| The voice providers | DONE | The local engines and the cloud providers are both offered, and the cloud ones ask for their key. |
| The effort control | DONE | The levels come from each provider's own documentation, with the source URL and the date, marked "catalog, unverified". A model with no documented levels gets no control. With OpenCode the chip says the effort is not applied; with Rig it says the adapter maps it. |
| The data honesty audit | DONE | `docs/DATA_HONESTY.md` names the endpoint behind Recent, Projects, Pinned, the profile footer, the Tasks badge and the status bar, and what each one shows when there is no data. |
| The first run and the empty states | DONE | The local profile gate asks for the name and an optional password before anything else, and every surface has an empty state that says so. |

WP-B sub-items that are also tracked on their own:

| Item | Status | Notes |
|---|---|---|
| Remove voice, vision and usage pills from the top bar; move that information into the status chip details | DONE | The pills are gone from the top bar. Voice, vision, usage and migration are rows inside the status chip details panel. |
| Prove the model chosen in the UI is the model used for chat, shown in status details and telemetry | DONE | The frontend now sends the chosen model and effort with every message. The status details show "Model chosen" and "Model used" side by side, and the run binding records the model in telemetry. Verified live: chosen "Nemotron 3.5 Super VL 120B (NIM)", used "nvidia/nemotron-3.5-super-vl-120b-a12b". |
| First-run setup (welcome, connect a provider, pick model and effort, live test) | OPEN | |
| Empty states with one clear action | IN PROGRESS | The new-chat empty state is done: the heading, the project chip, the four starter cards and the note, all on real data. A "no provider connected" empty state is still to do. |
| Toasts | IN PROGRESS | Toasts exist and are used for background results, but none was captured from a live action in this package. |
| Remember window size, position, minimized-stage state and last project | DONE | The window opens at the size and the place it was left at, the stage comes back minimized if it was minimized, and the project that was open last is the one that opens now. A minimized window is not remembered as a place or a size, so the window never opens at no size. |
| Ctrl+K command palette and Ctrl+N new chat | OPEN | The palette and the shortcut exist in the shell and are covered by the smoke test; they are not yet in the mockup's visual language and are not yet covered by a screenshot. |
| Bundle Inter locally or use system-ui; no remote fonts, scripts or images | DONE | The `system-ui` stack is used. Nothing is fetched from a remote host; the favicon is an inline data-URI SVG and the select arrows are inline data-URI SVG. |
| Section 15 honesty items (effort notice for OpenCode, effort reset on model change, pending approvals survive restart, revocation truth test) | DONE | The effort chip says that OpenCode does not apply effort. Changing the model re-checks the level and resets it with a notice, and a level asked for by name is refused with its own error kind. A request that was waiting when the app was closed is shown again, named as abandoned. Withdrawing a grant deletes the sidecar's own saved permission, and the answer says what happened there. |
| The sidecar has its own data and configuration, separate from any other application's sidecar | DONE | The sidecar is started with `XDG_DATA_HOME` and `XDG_CONFIG_HOME` pointing inside the XELOXY profile, so it owns its database and its configuration instead of sharing the 4.53 GB OpenCode data directory with another installed application. The provider keys are handed over in the environment and never written down. The v2 prompt route answers now: HTTP 200 in 10 ms. The cause, the evidence and the fix are in `docs/SIDECAR_ISOLATION.md`. |
| The WP-B checkpoint report | DONE | `docs/WP_B_CHECKPOINT.md` names each item with its evidence or says "not done": the session rename, pin, search and delete confirmation are done and captured; the reference extraction was read during development and later removed from the project; a separate exclusions file and a separate licence note are not written; the responsive pass, the first-run flow, a live error state and the lip-sync frames are done and captured. |

WP-B, the MCP add-server sheet and the server table (version 3 decisions):

| Item | Status | Notes |
|---|---|---|
| Add sheet: empty name with a placeholder, segmented Remote/Local, Remote gets a Server URL, Local gets one command line, the sign-in row only for Remote, one-line footer buttons, the body scrolls while the title and footer stay | DONE | The name starts empty, the placeholder is "e.g. files", the local mode has one command field, and the footer buttons are on one line each. |
| No Permissions & network row and no permission copy in the add sheet | DONE | The add sheet has no permission or network field at all. The reason is answered in `docs/UI_DECISIONS.md`. |
| Safe defaults on every new server, the origin derived from the URL, private addresses blocked until the person allows one | DONE | The backend decides the defaults and ignores what the form sends. A refused server is recorded and reports the reason. |
| Details view with a Permissions section, the real allowed host, the amber "Private network allowed" label, no network toggle for a local server | DONE | The details panel spans the table width under its row. |
| State plainly what is ENFORCED for a local server and what is only RECORDED and checked at call time | DONE | The table is in `docs/UI_DECISIONS.md`, and the details panel says a local server is not put in a sandbox. |
| OAuth section: the fields the client can really use | DONE | The section holds the access token, which is stored in the vault and sent with every request. The Client ID, Client secret and Scopes fields stay hidden: the OAuth client in WP-C registers itself with the server and asks for the scopes it needs, so there is nothing for the person to type. |
| Test connection detects a sign-in requirement | DONE | The probe performs the real handshake against a throwaway actor; a 401 is reported as Needs sign-in and the sign-in section opens by itself. |
| Optional Environment variables row for a local server, vault-stored and masked | OPEN | Deferred: the vault can hold it, but nothing in the MCP transport reads an environment map yet. |
| Table: fixed columns, no wrapping names or types, plain status text, one page title | DONE | The status column holds no raw HTTP status, URL or transport error. |
| Row actions by status: Connected, Needs sign-in, Failed, Starting | DONE | Disable and Details, Sign in and Details, Retry and Details, and a Starting label with no button. |
| `allow_private` only in the throwaway profile, never as a default and never in shipped config | DONE | The default refuses a private address, and a test proves it. The fixture profile is the only place the address is allowed. |
| Rust tests for every new endpoint and logic change | DONE | 810 passed, 0 failed, 2 ignored. |

WP-B, the engines screen and the update card (version 3, added later):

| Item | Status | Notes |
|---|---|---|
| Settings -> Engines: one card per engine, with a one-line note of what it connects to | DONE | The note names the destination: the OpenCode sidecar, the connected providers over HTTPS. The OpenCode card names the binary that is really in use: until WP-H ships a copy, that is the sidecar another installed application had put on the machine, and the card says so instead of claiming a XELOXY-managed copy. |
| The OpenCode update card: installed version, source, status, update mode (Off / Notify me / Install when idle), Check for updates, last checked, available version, Install update, previous versions with Roll back | OPEN | The layout and honest states are built in WP-B. The behaviour is WP-H. |
| The Rig card: built-in version, "Updated with XELOXY releases", compatibility status | OPEN | Rig is not a separate program. |
| The status chip details show the engine version in use | DONE | The details panel reads "Version 1.18.30" for the sidecar, next to the state, the model chosen, the model used, the transport and the reason. `docs/screenshots/settings-engines.png`. |
| Settings -> Permissions: an Outbound connections list (connected providers, added MCP servers, the updater host) | OPEN | Real data only, with an empty state. |
| ARCHITECTURE.md: a table of every outbound destination per component, who controls each one and where the person sees it | OPEN | |
| UI_DECISIONS.md: where the "Permissions & network" row in the add sheet came from, and that the Rig adapter has no bearing on it | OPEN | |

### WP-C: MCP completion and Kanban — DONE

MCP beyond the interface: the registry lives in the XELOXY profile, and
`E:\XeloxyGameFactory\opencode.jsonc` is never hand-edited. The OAuth sign-in
flow, if the MCP client cannot do it in WP-B. Kanban: dependencies, comments,
events, runs, persistence tied to real tasks.

**Study the reference backend and map it onto the Rust dual engine.** The
reference renderer and its API surface were read with REA; the material that
was read is not kept in this repository. Its backend — the session, task,
artifact and extension model behind the interface — is to be studied and
mapped onto the Rust system: the two engines (OpenCode and Rig) share one
registry, one approval gate and one audit log, and the features that
fit that model are reimplemented in Rust rather than copied. The map is
`docs/WP_C_MAPPING.md` (removed from the project after this record was written);
the checkpoint is `docs/WP_C_CHECKPOINT.md`.

| Item | Status | Notes |
|---|---|---|
| MCP OAuth client: find the authorization server from the protected resource metadata | DONE | `crates/xeloxy-mcp/src/oauth.rs` reads the protected resource metadata, then the authorization server metadata, and falls back to the OpenID configuration path. A server that publishes none is refused with a named reason. |
| Register this app as a client when the server allows it | DONE | RFC 7591 dynamic registration. The client id and secret stay in the session; the person is not asked for them. |
| Sign the request with PKCE (S256) | DONE | The code challenge is base64url(SHA256) and matches the RFC 7636 test vector. |
| Trade the code for a token, and refresh it | DONE | The token set holds the access token, the refresh token and the expiry. A refresh uses the refresh token and returns a new set. |
| The app's own sign-in route and callback | DONE | `POST /api/mcp/servers/{id}/oauth/start` opens the browser at the authorization URL; `GET /api/mcp/oauth/callback` takes the code back. The callback accepts a loopback host only. |
| The token goes to the vault, and the server is asked again | DONE | The access token is stored as `mcp/{id}/access_token` and the refresh token as `mcp/{id}/refresh_token`; the supervisor is reconciled with the new credential. |
| The interface starts the flow instead of asking for a token | DONE | The Sign in button posts to the start route and opens the browser. The manual token field stays as the fallback for a server that runs no authorization flow. |
| Kanban: a card carries the cards it waits for | DONE | `depends_on` on the card, checked on create and on update. A card cannot wait for itself, and an unknown card id is refused. |
| Kanban: a card cannot enter a finished column while a dependency is open | DONE | The move is refused with 409 and the refusal names the blocking card. A dependency that no longer exists is not treated as a blocker. |
| Kanban: comments on a card | DONE | Comments live in their own redb table, are listed newest first, and can be removed. |
| Kanban: a card can stand for a real task | DONE | `task_id` links the card to a task in the task store; the board shows the task state and the card panel shows the task. |
| The card panel shows the whole card | DONE | Body, column, dependencies, linked task, comments and history, with a comment box. The board's top action is New card. |
| Tests | DONE | 6 new tests in `xeloxy-tasks`, 6 in the board API, 6 in the MCP OAuth crate, 3 in the MCP UI API, 2 in the Rig adapter and 3 in the chat path. The workspace is 822 passed, 0 failed, 2 ignored, and the UI smoke suite is 85/85. |
| The reference backend study | CARRIED GAP | The renderer and its API surface were read and the model is mapped in `docs/WP_C_MAPPING.md` (removed from the project after this record was written). The backend study itself (session, task, artifact and extension model) is not finished and moves to WP-D. |

### WP-D: workspace and agent UX — IN PROGRESS

Projects, file explorer, editor, diff, terminal, Git, task timeline, approvals
inbox.

The first slice is done: the Projects screen opens a workspace and shows its
files. The `xeloxy-workspace` crate already had the backend — a tree walker, a
sandboxed file service, a differ, a Git service and a terminal manager — and
none of it was reachable from the interface. Two routes now reach it:

- `GET /api/workspace/tree?folder=<path>` walks a bound folder and returns the
  tree, four levels deep and five hundred entries at most.
- `GET /api/workspace/file?folder=<path>&path=<relative>` opens one file.

Two rules hold on both routes. The folder has to be one the person bound in
the settings, compared on its canonical path, because a path that was never
bound is not a workspace. And the file has to be inside that folder: the file
service resolves the path against the root and refuses anything that climbs
out of it, so `..\..\Windows\System32` never reaches a file. The viewer is
read-only — it uses the read-only permission set, so it cannot write, delete
or reach outside the folder even if a route were given a path it should not
have.

The Projects screen grew an **Open** button on each bound workspace. It opens
the explorer: the tree on the left, the file on the right. The top level of
the tree is open and the levels under it are closed, so a large folder does
not arrive as a wall of names. A binary file says so instead of showing
nothing, and a file over half a megabyte is shown from the start and says
that it was cut short.

Still open in WP-D: the editor (writing a file back), the diff view, the
terminal, the Git panel, the task timeline and the approvals inbox. The
backend for the diff, the Git service and the terminal manager is in the
crate and is not wired to the interface yet.

The second slice, done on 2026-11-18, is the smoke suite catching up with
the interface and one real defect in the chat path. The conversation row
menu lost its "Move to workspace" item — one conversation belongs to one
workspace, so the item could not be honoured — and gained the divider the
reference shows. Leaving a conversation now saves its draft and empties
the composer, so the next conversation never opens with the previous
one's words in it. The chat answer cap went from 120 seconds to 300,
because a real run on this machine was still working at 120 seconds and
the cap reported a failure for a request that was being served; the live
probe got its answer at 301 seconds. The smoke test learned to wait for
an externally created conversation to reach the rail, to read only the
workspace rows in its pin check, and to assert the new-session screen
that Ctrl+N actually opens. The full gate ran green: 871 tests passed,
the crawler found nothing wrong on 14 screens, and the secret scan of the
staged diff came back empty.

### WP-E: security, vision, voice, memory — OPEN

Python audit gaps: the environment allowlist for the voice helpers, the SAPI
timeout, `python_enabled` enforced, and plugin execution either wired or
disabled. The sidecar uses the vault key, not the global NVIDIA key.
Prompt-injection coverage. Screen capture and its consent. Speech-avatar sync.
Memory governance.

The camera is done. The webcam opens against the real hardware, the consent is
asked in the app's own dialog, and the frame travels with a chat message to a
model that can see it. The consent names the provider and says whether the
frames stay on this machine or go somewhere else. The grant is per session and
can be withdrawn while the camera keeps running. The frame that will be sent is
shown above the composer and can be taken off. The desktop shell only lets the
webview open the camera or the microphone for the app's own page, and only
while the person has agreed in the app. A frame is never written to disk, to a
log or to the repository. The "Keep camera frames on this device" setting
leaves out every model that runs elsewhere, and the reply says why when no
local model can see the frame.

Later, not started: a live camera feed into the avatar's eyes, so the face
reacts to what the camera sees in real time rather than to a frame that rides
along with a message. That is a different thing from what the camera does now,
and it is not part of this work.

### WP-F: integrations — OPEN

Slack comes through an MCP server, not as a separate feature. The person
decided this on 2026-11-12: there is no Slack panel, no Slack OAuth flow and
no Slack code path of its own. Slack is added the way any other server is
added, on the Tools & MCP screen, and it uses the same registry, the same
approval gate and the same audit log as everything else. The Slack connector
crate stays in the tree for the MCP server to use, but the app does not expose
it as a first-class integration.

OpenCode Zen login. Optional Kiri detection with no install. Python extension
boundary test.

### WP-G: hardware and performance — OPEN

Cached HAL, avatar FPS, memory and VRAM on the Arc A380, resource governor.

### WP-H: release — OPEN

Installer defaults to `E:\XELOXY-Rust\app` and profile. Apps & Features
registration with uninstall. Start Menu shortcut. Staged idempotent install.
WebView2 data dir on E:. Ship our own `opencode.exe` copy after a license check.
Reinstall, smoke tests, then the exact C: cleanup list for approval.

The engine manager lives here: safe engine updates and rollback. Opt-in only,
and with the update mode Off the app makes no update request at all. The source
is the project's official release channel over HTTPS with the host pinned in
the config, and the source, the licence check and the terms are recorded in
`THIRD_PARTY_NOTICES.md`. A published checksum, and a signature when one
exists, is verified before anything runs. Versions are staged side by side in
an engines folder inside the XELOXY profile or app directory and switched with
an atomic pointer file, keeping the current version and the previous two.
Before activation a new version runs a compatibility probe in a temporary
profile on a free port: start, authenticate, the readiness ladder reaching
model ready with an explicit model, the permission contract and one real chat
round trip. Only a version inside the tested compatibility range installs
automatically; a newer one is shown as "Available, not yet tested with
XELOXY" and needs a manual confirmation. A switch never happens while a task
is running. After the switch a health check runs, and a failed check rolls
back automatically and says why. Rollback restores the previous pointer and
the sidecar state backup taken before the switch, and the interface says
plainly what is restored and that XELOXY keeps the conversations in its own
store. Rig is updated only through XELOXY releases; its roll back control
appears only when the installer keeps the previous app version. The tests use
a local fake update server: a verified update is staged and activated, a
checksum mismatch is rejected and nothing runs, a failed health check rolls
back, a manual roll back restores the previous version and its state, no
update happens while a task is running, the Off mode makes zero requests, and
a version outside the tested range needs a manual confirmation.

### WP-I: docs — OPEN

`BUILD_STATUS.md`, `ARCHITECTURE.md` with the dual-engine diagram and the
Ctrl+Alt+Space note, `REFERENCE_ANALYSIS.md`, `INSTALLATION.md`,
`THIRD_PARTY_NOTICES.md`, checksums.

## The continuation queue

The work that came out of the post-build audit, in the order it is done.

| Item | Status | Notes |
|---|---|---|
| 0 Housekeeping | DONE | The section-15 work is committed with `docs/SIDECAR_ISOLATION.md`. The temporary sidecar password file on C: was deleted. A secret scan over the whole history (70 commits, 13 819 blobs) found one NVIDIA-shaped fixture in `crates/xeloxy-security/src/redact.rs`; it is replaced forward with an obviously synthetic value, and scrubbing the history is the person's call. |
| 1 Camera privacy and consent | DONE | Committed as `fba1424`. The consent names the provider and says whether the frames stay on this machine. The grant is per session and can be withdrawn. The frame that will be sent is shown above the composer. The desktop shell only lets the webview open the camera for the app's own page, and only while the person has agreed. A frame is never written to disk, to a log or to the repository. |
| 2 UI audit and crawler sprint | DONE | `tools/ui-crawl/crawl.js` walks every screen, reads every interactive control, clicks it, and reports the controls that do nothing, the controls with no accessible name, the disabled controls with no readable reason, the duplicate ids, the native dialogs and the page errors. It crawls the dialogs that open and puts the profile back the way it found it. The run of 2026-11-15 covered 15 screens and found nothing wrong. The sprint also fixed the defects it found: the Retry button was dead in a conversation opened from history, the "Run task" button was live with an empty composer, three native `prompt()` calls were replaced by the app's own value dialog, a screen filled from data was not redrawn when the data arrived, and the MCP "Cancel" button was live with nothing to cancel. |
| 3 Sidecar model resolution | DONE | The sidecar is now the OpenCode V2 engine, and only V2. The app writes a native V2 configuration (a `permissions` array, an `agents.xeloxy` entry with the system prompt, a `default_agent`, and one `providers` entry per configured provider with `package: aisdk:@ai-sdk/openai-compatible`, `settings.baseURL` and `settings.apiKey: "{env:XELOXY_PROVIDER_<ID>}"`). The models are keyed by the bare name and carry `modelID: "<provider>/<model>"`, which is what V2 expects. The engine is found by looking for `opencode2` and never for the V1 `opencode`; the version is read from `GET /api/info` and the app refuses to start on anything that is not V2. The server password is passed as `OPENCODE_PASSWORD` and the username is always `opencode`. Every request is scoped to the working directory with `?location[directory]=<path>`, the agent is switched with `POST /api/session/{id}/agent`, and the answer is read from the global `GET /api/event` stream, which is opened **before** the message is sent so that no event is missed. The live run answers on `nvidia/nemotron-3.5-lightning-30b-a3b` with `prompt_transport "v2"`. |
| 4 Profile hardening | DONE | The sidecar is given an environment of its own: `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` all point inside the profile, and the directories are made before the child starts. The cache and the state were the two that were still shared. The last gap was the home directory: some paths are not XDG-scoped and are resolved from the home directory instead, and the `~/.agents/skills` directory that the agent tools share is one of them. The sidecar was watching `C:\Users\Sajjad\.agents\skills` and loading those skills into XELOXY's agent. It is now given a home of its own inside the profile, and the live sidecar's log shows no path outside the profile. |
| 5 WP-C to WP-I | IN PROGRESS | WP-C is done. WP-D has its first slice: the Projects screen opens a workspace and shows its files, over two new routes (`/api/workspace/tree` and `/api/workspace/file`) that only reach folders the person bound and files inside them. The second slice (2026-11-18) fixed the smoke suite's stale checks, trimmed the conversation row menu to pin, rename and delete, made a draft save and clear when its conversation is left, and raised the chat answer cap to 300 seconds after a live run proved 120 was not enough. The editor, the diff view, the terminal, the Git panel, the task timeline and the approvals inbox are still to come. WP-E to WP-I are open. |

## Carried gaps

| Gap | Status | Notes |
|---|---|---|
| Rig contract tests (streaming, cancellation, restart) not all green | CARRIED GAP | |
| The Kanban schema of the reference application read for WP-C | CARRIED GAP | |
| The LAI decision engine is not built | CARRIED GAP | Auto now picks the engine by what the task needs, using the router's task classifier: a task that needs tools goes to OpenCode, a task with an effort level goes to Rig, and anything else goes to OpenCode when it is ready. The wider decision engine that scores engines against a task, records the decision and learns from it is still to come. The manual switch (Auto, OpenCode, Rig) is complete. |
| Rig has no tools registered | CARRIED GAP | The in-process engine runs with an empty tool list, so it cannot serve a task that needs files, the shell or MCP servers. Auto refuses to fall back to it for those tasks. The tools are wired in WP-D. |
| The reasoning effort is not applied on the OpenCode path | CARRIED GAP | The effort chip says so in the interface: "OpenCode does not apply the effort in this version. Rig maps it to the provider's own option." The level is chosen, recorded in the run binding and shown, but the OpenCode V2 engine is not given it, so the model does not see it. The chip is honest, but the control is still a promise the engine does not keep. The fix is to find the V2 contract that carries the effort — the provider's own option, the way the Rig adapter does it — and to prove it with a live call that shows the difference. Until then the notice stays. |

## Needs user

| Item | Status | Notes |
|---|---|---|
| Slack OAuth credentials | NEEDS USER | Only if a Slack MCP server is wanted. Slack is reached through MCP, not as a separate feature. |
| Webcam hardware test | DONE | The Logi C270 HD WebCam on this machine was opened by the app, read at 640x480 and closed again, and a vision model was given a frame and described the scene. |
| The real camera, again, with the person present | NEEDS USER | The automated checks use a synthetic camera, so no test takes the real webcam. The real camera is only opened by a person, in the app, with the consent in front of them. A person-present pass would confirm the new consent wording, the indicator and the revoke button against the Logi C270. |
| Arc A380 hardware test | NEEDS USER | The person has to be present. |
| The C: cleanup | APPROVED, DEFERRED | The exact list is in `docs/C_CLEANUP.md`. The removal runs after the WP-H reinstall passes its smoke tests. |
| The Credential Manager test entries | DONE | The seven test entries were removed on 2026-11-12. The three real entries were checked and kept. |

## Working rules that stay in force

- Rust-first (Tauri v2 plus Rust crates). Python only as an optional isolated
  extension.
- Evidence for every status claim in `BUILD_STATUS.md`. Mocks and test doubles
  never count as done.
- No code, assets, strings or pixel layout from any other application. No tokens in
  localStorage.
- WebView2 data directory on E:. Nothing new written to C:.
- XELOXY's OpenCode sidecar uses its own port, credentials, workdir, data
  directory and configuration, separate from any other application's sidecar.
- Never write to `D:\Xeloxy`. Keep `E:\Xeloxy` as it is.
- No install or data removal before the replacement passes smoke tests. The C:
  cleanup is last and needs approval of the exact list.
- Ask only for: deleting or moving anything the agent did not create, real
  credentials it does not have, hardware tests that need the person present, and
  security, cost or irreversible changes.

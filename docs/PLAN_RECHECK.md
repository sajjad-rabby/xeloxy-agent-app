# XELOXY plan recheck

Written 2026-11-20 against the master continuity directive of the same date.
One row per requirement. The evidence column names the file, route, test or
measurement that backs the status; the commit column names the commit that
carries the work.

Section 17 is the follow-up of 2026-11-21 and covers the V2-D layout repair.
The rows above are the record of the 2026-11-20 pass and are left as they
were written.

Statuses:

- **DONE** — implemented, with a commit and actual verification evidence.
- **PARTLY DONE** — the implementation or the verification is incomplete.
- **NOT DONE** — not implemented.
- **BLOCKED** — an explicit dependency or user action prevents completion.

The directive's section numbers are used in the owner column. The audit that
sits behind this table is `docs/CONTINUATION_AUDIT.md`.

## 0. Direction and recovery

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Preserve completed work, commits, user data, backups and the avatar | DONE | Backup at `E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo`, 30,680 files, `git fsck` clean; avatar backup byte-identical | `149c329` | 1 | None |
| Do not restart P1 or rewrite the frontend from scratch | DONE | The rebuild reused the reference markup and the existing Rust services; no route was replaced by a mock | `df8539b` | 1 | None |
| A smoke test is not proof of visual parity | DONE | `tools/visual/compare.js` compares 8 screens against the reference at 0.05 % tolerance | `df8539b` | 14.1 | Extend the screen list in section 14.1 |
| A route or sample item is not proof of a working feature | DONE | Every row below names a verification, not a file | `df8539b` | 13 | Keep this rule for the remaining rows |
| No backend replaced by frontend simulation | DONE | `modules/loader.js` reads the live API; the fixtures load only when `?fixtures=1` and the backend reports `dev` | `df8539b` | 6 | None |
| No missing backend skipped because the UI looks complete | PARTLY DONE | The audit lists 11 backend gaps that the UI still draws | `df8539b` | 6 | Close the gaps in the P2 order |
| No installer phase before functionality, licensing and release verification | DONE | No installer work has started | n/a | 7, 8 | Keep the order |
| Do not ask the user to repeat information already given | DONE | The Needs-user list in section 16 is carried forward unchanged | `fbad023` | 16 | None |

## 1. Reference intake

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Verify the attached HTML against the installed fingerprint | DONE | Both files are 76,019 bytes with SHA-256 `D738B022…8747` | `e03100e` | 2 | None |
| Replace the installed copy only if it differs | DONE | It does not differ, so the copy was left alone | `e03100e` | 2 | None |
| Re-read the named reference sections | DONE | `side()`, `skills()`, `skillModal()`, `skillSettings()`, `integrations()`, `SN`, `mcpModal()`, `popModel()`, `avatar()` read from `docs/ui-reference/XELOXY_UI_REFERENCE.html` | `df8539b` | 2 | None |
| Reproduce the layout, not the sample data | PARTLY DONE | The layout is reproduced; the sample skills, automations, board cards, providers and Kiri states are not shipped | `df8539b` | 2 | Replace the remaining sample-driven screens with live data |
| Document every intentional difference | DONE | `docs/UI_DECISIONS.md` Part A evidence column and Part D, D24 to D42 | `df8539b` | 2 | Append the new decisions from this pass |

## 2. P1 user interface

### 2.1 Sidebar

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Logo, search, notifications, six nav items, pinned, workspaces, profile | DONE | `modules/views/shell.js` matches the reference markup | `df8539b` | 3.1 | None |
| Three regions, only the middle scrolls | NOT DONE | `.sd` scrolls as one element in `assets/styles.css` | n/a | 3.1 | Split the sidebar into a fixed top, a scrolling middle and a fixed bottom |
| The profile never moves when the list scrolls | NOT DONE | Follows from the single scrolling region | n/a | 3.1 | Same change |
| Invisible scrollbar on a genuine scroll element | NOT DONE | No scrollbar styling on `.sd` | n/a | 3.1 | Style the middle region with a hidden scrollbar |
| Draggable separator, sensible limits, persisted width | NOT DONE | No separator element exists | n/a | 3.1 | Add the separator, the drag handler and the persisted width |
| Keyboard accessibility and narrow-screen collapse | PARTLY DONE | The reference's 800 px collapse to a 56 px rail is in `assets/styles.css`; the resizer is not | `df8539b` | 3.1 | Add keyboard resizing once the separator exists |

### 2.2 Session rows

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| One-line titles with ellipsis | DONE | `.chip` and the session title rules in `assets/styles.css` | `df8539b` | 3.2 | None |
| Hover pin and delete icons, no archive icon | NOT DONE | `chatRow()` in `modules/views/shell.js` draws no hover icons | n/a | 3.2 | Add the hover icons |
| No three-dot button on a chat row | NOT DONE | `chatRow()` still draws `data-a="cm"` | n/a | 3.2 | Remove the button and keep the right-click menu |
| Right-click menu with Pin, Rename, Delete | DONE | `app.js` opens the menu on `contextmenu`; `modules/components/menus.js` draws the three entries | `df8539b` | 3.2 | None |
| Delete asks for confirmation | DONE | `delModal()` and `dok()` in `modules/views/modals.js` | `df8539b` | 3.2 | None |
| Pinned sessions keep their workspace | DONE | `applySessions()` in `modules/loader.js` keeps the workspace id, name, colour and open state | `df8539b` | 3.2 | None |
| A deleted conversation leaves the pinned index and the workspace list | DONE | `dok()` in `modules/actions.js` removes it from both | `df8539b` | 3.2 | None |
| Removing a workspace does not delete its folder | DONE | `wrm` removes the entry only | `df8539b` | 3.2 | None |

### 2.3 Model selection

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The same menu in new and existing sessions | PARTLY DONE | `popModel()` is shared, but the Engine row is drawn only when `state.view === "new"` | `df8539b` | 3.3 | Draw Engine in both views |
| Searchable model list, pinned models, all models | DONE | `popModel()` in `modules/components/composer.js` | `df8539b` | 3.3 | None |
| Effort submenu where the model supports it | DONE | The submenu reads `model.e`, which comes from the live `/api/models` effort levels | `df8539b` | 3.3 | None |
| Engine selection with Auto, OpenCode V2 and Rig | PARTLY DONE | The submenu lists the three; it is hidden in existing chats | `df8539b` | 3.3 | Show it in both views |
| Connect more providers and All models stay reachable | PARTLY DONE | Both are in the popover, but the whole popover scrolls | `df8539b` | 3.3 | Split the list from the fixed action area |
| The popover opens inside the visible area and flips | NOT DONE | The popover uses a fixed `left:18px;bottom:100%` | n/a | 3.3 | Anchor to the chip and clamp to the viewport |
| Only the model list scrolls | NOT DONE | `.pop` carries `max-height:420px;overflow:auto` | n/a | 3.3 | Give the list its own scroll region |
| The chosen model, engine and effort persist per session | DONE | The chat request carries the selection, the backend writes it onto the conversation after the run, and opening a chat puts it back. A live probe picked a model, the effort `low` and the engine Rig, and the reopened chat showed the same three | `25f8cf4` | 3.3 | None |
| Only effort levels the live API proves | DONE | The levels come from `/api/models`; the frontend does not invent them | `df8539b` | 3.3 | None |

### 2.4 MCP details and management

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Details opens a dedicated screen, not a modal | DONE | `tools()` in `modules/views/tools.js` returns a full screen when `state.mcpSel` is set | `df8539b` | 3.4 | None |
| The screen shows name, badge, type, authentication, status, permissions | DONE | The same function | `df8539b` | 3.4 | None |
| Edit opens a working permission editor | NOT DONE | The Edit button is a `data-a="T"` toast | n/a | 3.4 | Build the editor against `/api/mcp/permissions` |
| Sign in and Retry act on the connector | NOT DONE | Both are toasts | n/a | 3.4 | Add the OAuth start route and the retry call |
| Back returns to the list with the live state | DONE | `mcpb` clears `state.mcpSel`; `refreshMcp()` reloads the list | `df8539b` | 3.4 | None |
| Status comes from the supervisor | DONE | `applyMcp()` in `modules/loader.js` maps the live server states | `df8539b` | 3.4 | None |
| The add sheet matches the reference | DONE | `mcpModal()` in `modules/views/tools.js` | `df8539b` | 3.4 | None |
| The Kiri checkbox appears only for local servers when Kiri is on | DONE | `mcpModal()` gates it on `!remote && state.t.kiri` | `df8539b` | 3.4 | None |
| The Kiri checkbox is not shown as active when Kiri is unavailable | DONE | The toggle is disabled from the state the backend detected, with the reason on screen | `48a7d87` | 3.4 | None |
| Remote and local configuration, reconnection, failure and removal are tested | PARTLY DONE | The crawler walks the sheet; no fixture server test exists | `df8539b` | 3.4 | Write the fixture server test |

### 2.5 Tools beyond MCP

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Reuse the existing REA analysis | DONE | The analysis was read during development; the material was then removed from this project and is not distributed. The installed REA at `E:\Game Factory Installation\tools\rea` was used | `fbad023` | 3.5 | None |
| A Rust-backed connector registry with the full lifecycle | PARTLY DONE | `/api/connectors` lists connectors; the lifecycle fields are missing | `df8539b` | 3.5 | Add identity, transport, authentication, readiness, retry, discovery, permissions, secrets, removal and audit |
| No decorative cards for tools that cannot connect | DONE | The Tools screen shows the live MCP server list | `df8539b` | 3.5 | None |
| Document the architecture | DONE | `ARCHITECTURE.md` is in the repository root. The comparative analysis document was removed from the project and is not distributed | n/a | 3.5 | Keep it current |

### 2.6 Avatar panel and camera

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The real avatar is preserved | DONE | `assets/avatar/nanocube.js`, `portrait.jpg` and the Three.js vendor files are byte-identical to the backup | `e03100e` | 3.6 | None |
| The word "Avatar" is gone from the panel header | NOT DONE | `avatarPanel()` still draws `<b class="sm">Avatar</b>` | n/a | 3.6 | Remove it |
| The bottom control area is reworked | NOT DONE | The footer still uses the reference's chips | n/a | 3.6 | Rebuild the footer |
| The model name does not wrap | DONE | The chip rules in `assets/styles.css` | `df8539b` | 3.6 | None |
| Speaking state only when audio is active | DONE | `state.speaking` is set from the `avatar_state` event | `df8539b` | 3.6 | None |
| A working Speak action | NOT DONE | The Speak button is a label | n/a | 3.6 | Call `/api/voice/speak` |
| The control area is responsive when minimized | PARTLY DONE | The reference's minimized rules are in the stylesheet; the footer is not reworked | `df8539b` | 3.6 | Rework the footer with the responsive rules |
| Camera permission, consent, indicator, start and stop | PARTLY DONE | `/api/vision/capture` and `/api/hardware/camera` exist; the consent modal is drawn | `df8539b` | 3.6 | Verify the live path with the person present |
| Frames are released when the camera is disabled and never leave the machine silently | PARTLY DONE | The backend has the consent policy; no live test has been run | `df8539b` | 3.6 | Live test with the person present |

### 2.7 Microphone and voice

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Real voice input with permission, start and stop, listening state | NOT DONE | The microphone button is a `data-a="T"` toast | n/a | 3.7 | Wire `/api/hardware/microphone` and `/api/voice/transcribe` |
| Transcription into the composer | NOT DONE | No path exists | n/a | 3.7 | Put the transcript into `#dr` |
| Error and device-unavailable handling | NOT DONE | No path exists | n/a | 3.7 | Add the error states |
| Voice output uses the configured TTS | PARTLY DONE | `/api/voice/speak` exists; the Speak button does not call it | `df8539b` | 3.7 | Wire the button |
| Real audio-clock and viseme synchronization | NOT DONE | No path exists | n/a | 3.7 | Verify against the voice engine's viseme frames |

## 3. Workspaces, sessions and permissions

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| A workspace is a real existing directory | DONE | `POST /api/workspaces` registers a path; the reveal route opens it | `df8539b` | 4.1 | None |
| The folder picker is native | PARTLY DONE | `wpick` calls `/api/workspace/pick-folder`; the route is not in the route table | n/a | 4.1 | Add the route |
| No phantom workspace | DONE | The workspace list comes from the backend | `df8539b` | 4.1 | None |
| New session creates nothing until the prompt is sent | DONE | `send()` in `modules/actions.js` creates the session on submit | `df8539b` | 4.2 | None |
| The new conversation joins the selected workspace | DONE | The workspace key travels with the request | `df8539b` | 4.2 | None |
| No empty conversations from opening New session or changing the model | DONE | The session is created only in `send()` | `df8539b` | 4.2 | None |
| An existing chat loads its history, workspace and selection | DONE | The history and the workspace load, and the model, the effort and the engine come back with them. An effort the model does not take is left out rather than carried over | `25f8cf4` | 4.3 | None |
| The same composer and voice controls in both views | DONE | `composer()` is shared | `df8539b` | 4.3 | None |
| The stable conversation id is used for every message | DONE | `state.cur` is the backend session id | `df8539b` | 4.3 | None |
| No message lost to a late response, no duplicates | DONE | `applySessions()` keeps the loaded transcript | `df8539b` | 4.3 | None |
| XELOXY owns the conversation identity and history | DONE | The store is XELOXY's; the engine id is a run reference | `df8539b` | 4.4 | None |
| An authorized folder is not asked about again | PARTLY DONE | `/api/approvals/grants` lists the grants and `/api/approvals/revoke` removes them; the grant is not consulted on every path operation | `df8539b` | 4.5 | Enforce the grant in the Rust path services |
| Read-only grants do not permit writes | PARTLY DONE | The capability model exists in `crates/xeloxy-security`; the path services do not consult it | `df8539b` | 4.5 | Enforce it in the Rust services |
| Grants are persistent and revocable | DONE | The grants route and the revoke route | `df8539b` | 4.5 | None |
| The backend enforces the policy | PARTLY DONE | The approval engine is in Rust; the path services do not use it | `df8539b` | 4.5 | Same change as above |

## 4. Execution engines

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| OpenCode V2 and Rig only, no V1 | DONE | The sidecar reports `opencode v2.0.26`; the live OpenAPI contract is 3.1.0 | `df8539b` | 5 | None |
| The live API contract is verified, not assumed | DONE | Temporary `E:\XELOXY-Rust\work\probe-openapi.mjs` read the live `/doc`; the status route reports `api_compat` (the scratch file was removed during release QA cleanup) | `df8539b` | 5.1 | None |
| Readiness reflects the real backend state | DONE | The status route reports `model_ready` with the active model | `df8539b` | 5.1 | None |
| Sidecar credentials stay out of the browser and the repository | DONE | The password comes from the vault; the secret scan is clean | `df8539b` | 5.1 | None |
| The 300 second answer delay is fixed at the cause | DONE | The run ends on `session.execution.succeeded`; a live reply takes 2 seconds | `df8539b` | 5.2 | None |
| Prompt submission responds immediately and the UI shows a running state | DONE | The send button turns into a stop button, the pieces of the answer arrive on the event stream while the request is in flight, and the stop reaches the run | `026ee24` | 5.2 | None |
| Progress and tool events appear as they happen | DONE | The pieces of the answer appear under the transcript as they arrive, and the finished answer replaces them | `026ee24` | 5.2 | None |
| Cancellation works | DONE | The stop route pulls the token of the run in flight, the wait is cut short, the engine is told to stop working on the session, and the part that was made is kept | `026ee24` | 5.2 | None |
| The measured timings are recorded | DONE | The total duration is measured, and the time to the first piece of the answer is measured and reported as `first_response_ms`. The first progress event is that same piece, so the time to the first progress event and the time to the first output are the same number | `026ee24` | 5.2 | None |
| Rig is a real second adapter | DONE | `crates/xeloxy-rig/` has the engine, permissions, provider and tools; a live run on 2026-11-20 answered a follow-up in the context of the turn before it, on the same conversation as the OpenCode turn | `d115373` | 5.3 | None |
| Both engines use the same shared services | PARTLY DONE | The shared store and the shared router are proven: both engines write to the same numbered transcript and the engine choice is the same route for both. The shared audit path is not proven | `d115373` | 5.3 | Route the Rig audit through the shared path |
| Rig tool calls pass the same permission and audit system | PARTLY DONE | `crates/xeloxy-rig/permission.rs` exists and the Rig tests show the approval gate is consulted, a refused approval stops the tool and the denial is audited; the shared audit path is not proven | `d115373` | 5.3 | Same change |
| Rig failure does not break startup or OpenCode | PARTLY DONE | The engine choice is separate; no failure test is recorded | `df8539b` | 5.3 | Add the failure test |
| A conversation carries across turns on either engine | DONE | The RIG engine takes the earlier turns with the new message; the OpenCode engine keeps one session per conversation. A live run of three turns on OpenCode used one session and answered "teal" on the second and third; a live run that switched OpenCode to RIG and back answered the secret word on all three sides | `d115373` | 5.3 | None |
| The engine can change in the middle of a conversation | DONE | `POST /api/engine/select` changes the engine for the running app; the turn the other engine served is put back into the session that comes back, marked as restored context | `d115373` | 5.3 | None |
| A lost engine session is made again with the transcript put back | DONE | The session was deleted from the engine; the next message made it again under the same name with the transcript put back, and the answer was still right | `d115373` | 5.3 | None |
| The transcript is the app's own, numbered and in order | DONE | `crates/xeloxy-tasks/src/conversation.rs` and `store.rs`; the live transcript read back from the store held eight messages, four questions and four answers, in order, with none repeated and none missing | `d115373` | 5.3 | None |
| Auto routing is explainable and shown in telemetry | NOT DONE | The engine choice is a setting; there is no routing decision record | n/a | 5.4 | Record the routing decision |
| Effort is passed only where the live API proves it | PARTLY DONE | The effort is recorded in the run binding; the OpenCode path cannot pass it to the provider call | `df8539b` | 5.5 | Prove the variant on the live sidecar |

## 5. Backend completion

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Every visible control is classified | PARTLY DONE | The audit classifies the controls it found; the full sweep is not finished | `df8539b` | 6 | Finish the sweep |
| Dashboard counts come from real data | DONE | The dashboard reads the live session, board and provider lists | `df8539b` | 6.1 | None |
| Real pending approvals on the dashboard | DONE | The dashboard lists pending requests with Allow once, Always and Reject through the real answer route, and Dismiss for an abandoned request; the card appears only when something is waiting | `097fcf8` | 6.1 | None |
| Recent activity, to-dos and reminders | PARTLY DONE | The to-dos persist; the activity feed and the reminders do not exist | `df8539b` | 6.1 | Add the activity route and the reminder path |
| Windows notifications, alarm, dismiss and snooze | NOT DONE | No route and no implementation | n/a | 6.1 | Implement |
| A persistent automation scheduler | DONE | Automations live in their own embedded store with daily, weekly, interval and one-time schedules, run history, retry and missed-run handling; the scheduler wakes every thirty seconds | `4e97edc` | 6.2 | None |
| Scheduled runs use the same permission gate | DONE | A run goes through `chat::handle`, so it takes the same engine, model and approval gate as a typed message and nothing is approved automatically | `4e97edc` | 6.2 | None |
| No background service or startup entry without approval | DONE | None was created | n/a | 6.2 | Keep it that way |
| Board lists, cards, drag and drop, labels, due dates, dependencies | DONE | The routes exist and the crawler and smoke test exercise them | `df8539b` | 6.3 | None |
| Board checklists persist | DONE | The card carries a checklist, the update route takes it and the board returns it | `a7537af` | 6.3 | None |
| Board comments persist and come back | DONE | The write works and the frontend now reads `/api/board/cards/{id}` when a card is opened | `a7537af` | 6.3 | None |
| Board events, runs and attachments | NOT DONE | No route | n/a | 6.3 | Build them |
| The board survives a restart | DONE | The board is in the task store | `df8539b` | 6.3 | None |
| MCP local and remote transports | PARTLY DONE | The supervisor and the routes exist; the remote transport is not proven live | `df8539b` | 6.4 | Prove the remote transport |
| MCP authentication and OAuth | PARTLY DONE | The callback route exists; the start route does not | `df8539b` | 6.4 | Add the start route |
| MCP connection testing, statuses, reconnection and error detail | PARTLY DONE | The test route exists; reconnection is not proven | `df8539b` | 6.4 | Prove reconnection |
| MCP per-tool permission checking and tool discovery | PARTLY DONE | The permissions route exists; discovery is not proven | `df8539b` | 6.4 | Prove discovery |
| MCP audit logging and persistent configuration | PARTLY DONE | The configuration persists; the audit is not proven | `df8539b` | 6.4 | Prove the audit |
| The file explorer and editor | PARTLY DONE | `/api/workspace/tree` and `/api/workspace/file` exist; there is no editor | `df8539b` | 6.5 | Build the editor |
| Diff, preview, Git, terminal, task timeline, approvals inbox | NOT DONE | No route or screen | n/a | 6.5 | Build them |
| Every applicable setting persists | PARTLY DONE | The settings that have a field in `SaveSettingsRequest` persist; the rest toast. "Show model reasoning" now persists as `show_reasoning` and changes the transcript when a trace is exposed | `50446dd` | 6.6 | Add the remaining fields |
| The profile lock, auto-lock, switch, export, delete and recovery key | PARTLY DONE | The lock and the password work; auto-lock, switch, export, delete and the recovery key do not | `df8539b` | 6.6 | Build them |
| Argon2id hashing and a backend-enforced lock | DONE | The vault and the sign-in route | `df8539b` | 6.6 | None |
| The migration feature is reachable from the interface | DONE | A Migration entry in settings lists the ten sources, previews a plan and imports after confirmation with the reviewed fingerprint; the JSON source names now parse back | `0c74f88` | 6 | None |

## 6. Skills

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The Skills screen matches the reference | DONE | `modules/views/skills.js` | `df8539b` | 7.1 | None |
| The detail view shows source, scope, tools, usage and SKILL.md | SUPERSEDED | The directive V2 section 2.1 removes the detail view; the skills screen now has list and grid views over the same real skills | `67ec1aa` | 7.1 | None |
| The Add skill sheet has name, description, instructions, scope and folder import | PARTLY DONE | The sheet is drawn; the folder import and the save are not wired | `df8539b` | 7.1 | Wire the import and the save |
| A skill is a folder with a SKILL.md | PARTLY DONE | `GET /api/skills` reads real folders; the write path does not exist | `df8539b` | 7.2 | Add the write path |
| Front matter is validated and a bad skill shows a readable error | NOT DONE | No validation | n/a | 7.2 | Add the validation |
| The sample skills are not shipped | DONE | The fixtures are development-only | `df8539b` | 7.2 | None |
| Enabled state, scope, source, metadata and usage persist | DONE | `skill_state` keeps enabled, scope and usage in the profile; the interface merges them over the SKILL.md defaults and writes through `POST /api/skills/state` | `ca7ac5f` | 7.2 | None |
| OpenCode V2 and Rig both honor the enabled state and the scope | NOT DONE | No test | n/a | 7.3 | Write the tests |
| `docs/SKILLS.md` explains how each engine consumes a skill | DONE | The file inventories all 336 skills and records the architecture; `skill_runtime` syncs the profile skills into the OpenCode sidecar's folder and appends their instructions to the Rig preamble | `cb156a8` | 7.3 | None |
| Skill content is untrusted, and a skill cannot grant itself access | PARTLY DONE | The approval engine exists; the skill path is not proven through it | `df8539b` | 7.4 | Prove it with a test |
| Import rejects traversal and size bombs | NOT DONE | No import path | n/a | 7.4 | Add it with the import |
| The tests cover validation, scope, enabling, script approval and traversal | NOT DONE | No skill tests | n/a | 7.4 | Write them |

## 7. Kiri

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The Integrations page matches the reference | DONE | `integrations()` in `modules/views/settings.js` | `df8539b` | 8 | None |
| Read-only detection with three honest states | DONE | `GET /api/integrations/kiri` looks for the executable, the Docker context and a health check, and returns missing, stopped or running with the evidence | `48a7d87` | 8.2 | None |
| The toggle is disabled with a reason when Kiri is absent | DONE | The toggle is disabled from the real state and the Status row shows the reason the backend gave | `48a7d87` | 8.2 | None |
| The Download button opens the official page only | PARTLY DONE | The button is a toast | `df8539b` | 8.2 | Open the page in the browser |
| XELOXY never installs Kiri | DONE | No install path exists | n/a | 8.1 | None |
| A direct Docker Engine API client | DONE | `Endpoint::ping` asks `/_ping` over the named pipe in the app and over TCP in the tests | `48a7d87` | 8.3 | None |
| Container execution with mounts, limits and cleanup | NOT DONE | No implementation | n/a | 8.4 | Build it |
| The approval gate runs before the container | NOT DONE | No container path | n/a | 8.4 | Build it with the gate |
| Only XELOXY-managed containers are listed or stopped | NOT DONE | No implementation | n/a | 8.4 | Use the `xeloxy.managed=true` label |
| A fake Docker server test | DONE | A local TCP server answers `/_ping`; a test checks running with it and stopped without it | `48a7d87` | 8.5 | None |
| `docs/KIRI_INTEGRATION.md` | NOT DONE | The file does not exist | n/a | 8.1 | Write it |

## 8. Security, privacy and data governance

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The vault, redaction, per-profile entries, the approval gate, grants, audit, network policy, camera consent, memory governance, sidecar authentication, MCP isolation and the profile lock | PARTLY DONE | The services exist in `crates/xeloxy-security`, `crates/xeloxy-memory` and `crates/xeloxy-mcp`; the sweep against the directive's list is not finished | `df8539b` | 9 | Finish the sweep |
| Every execution surface uses the same permission engine | PARTLY DONE | OpenCode, native tools and MCP are wired; skills, scheduled tasks and containers are not built | `df8539b` | 9 | Wire each surface as it is built |
| The NVIDIA-shaped fixture is preserved and recorded | DONE | `crates/xeloxy-security/src/redact.rs` is unchanged; the item is on the Needs-user list | `fbad023` | 9, 16 | The person's decision |
| No hidden camera or microphone recording | PARTLY DONE | The consent path exists; the microphone path is not built | `df8539b` | 9 | Build it with the consent |
| The Python boundary is respected | DONE | `crates/xeloxy-py` is an extension boundary; the core stays in Rust | `fbad023` | 9 | None |
| A whole-backend security audit is written | DONE | `docs/history/SECURITY_AUDIT-2026-11-20.md` covers eight classes; the one medium finding, the missing Origin and Host check, is fixed and a foreign Origin gets 403 | `a39727a` | 9 | None |

## 9. Reference analysis and REA

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The existing REA analysis is reused | DONE | The analysis was read during development; the material was then removed from this project and is not distributed | `fbad023` | 10 | None |
| REA is not reinstalled | DONE | The installed copy at `E:\Game Factory Installation\tools\rea` is used | `fbad023` | 10 | None |
| The distinction between a listed tool, a connected tool and a working tool is respected | PARTLY DONE | The MCP list shows the live states; the connector registry does not carry the full lifecycle | `df8539b` | 10 | Extend the registry |

## 10. Work packages

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| WP-C: Kanban dependencies, persistent comments, events, runs | PARTLY DONE | Dependencies, the comment write and the comment read path exist; the events and the runs do not | `a7537af` | 11 | Finish WP-C |
| WP-C: MCP OAuth against a fixture server, integration and restart tests | NOT DONE | No fixture server | n/a | 11 | Write it |
| WP-D: file explorer, editor, diff, Git, terminal, task timeline, approvals inbox, revocable grants | PARTLY DONE | The tree and file routes and the grants exist; the rest does not | `df8539b` | 11 | Build the rest |
| WP-E: prompt-injection coverage, camera and screen consent, memory governance, Python audit gaps, sidecar vault integration, speech and avatar synchronization | PARTLY DONE | The services exist; the coverage and the synchronization do not | `df8539b` | 11 | Write the tests |
| WP-F: Slack through an MCP connector, OpenCode Zen login, Kiri containers, the Python boundary test | NOT DONE | `docs/slack-connector.md` is a plan | n/a | 11 | Build them |
| WP-G: avatar FPS, memory, GPU and VRAM, Arc A380, cached HAL, resource governor, no console flashes, minimized behavior | PARTLY DONE | `/api/hal` and `/api/hardware` exist; the measurements are not recorded | `df8539b` | 11 | Measure and record |
| WP-H: the installer, the E: defaults, the registration, the shortcuts, the sidecar lifecycle, the idempotent install, the upgrade, the backup, the rollback, the uninstall, the reinstall and the user-data preservation | NOT DONE | `crates/xeloxy-installer` has stages but no installer | n/a | 11 | Build it |
| WP-I: `BUILD_STATUS.md`, `ARCHITECTURE.md`, `INSTALLATION.md`, `THIRD_PARTY_NOTICES.md`, the licence audit, the SBOM, the checksums and the test records | NOT DONE | Most of the files exist; the checksums and the test records are outstanding. The comparative analysis document was removed from the project and is not distributed | n/a | 11 | Write the remaining ones |

## 11. Documentation

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| `docs/UI_DECISIONS.md` | DONE | Parts A to D, with the evidence column and D24 to D42 | `df8539b` | 12 | Append as decisions are taken |
| `docs/UI_WIRING.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/QUEUE_STATUS.md` | DONE | 14 rows, last updated 2026-11-18 | `fbad023` | 12 | Update it with this pass |
| `docs/MASTER_TODO.md` | DONE | 40 items with progress notes | `df8539b` | 12 | Update the statuses as the work lands |
| `docs/PLAN_RECHECK.md` | DONE | This file | `df8539b` | 13 | Keep it current |
| `docs/SKILLS.md` | DONE | The inventory of all 336 installed skills is written from their real SKILL.md files | `d0d048d` | 12 | None |
| `docs/KIRI_INTEGRATION.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/LICENSE_NOTE.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/CONTINUATION_AUDIT.md` | DONE | Written 2026-11-20 | `df8539b` | 1 | Keep it current |
| `docs/ARCHITECTURE.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/BUILD_STATUS.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/INSTALLATION.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/THIRD_PARTY_NOTICES.md` | NOT DONE | The file does not exist | n/a | 12 | Write it |
| `docs/BACKUP_RECOVERY.md`, `docs/AVATAR_MODULE.md`, `docs/FRONTEND_BOUNDARY.md` are retained | DONE | All three are in the repository | `fbad023` | 12 | None |

## 12. Visual verification and gates

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| A screenshot comparison at matching dimensions | DONE | `tools/visual/compare.js`, 8 screens, 0.05 % tolerance | `df8539b` | 14.1 | Extend to the full list in 14.1 |
| The full screen list in 14.1 | PARTLY DONE | 8 of the 26 named states are compared | `df8539b` | 14.1 | Add the rest |
| Different viewport sizes and 100 % to 150 % scaling | NOT DONE | One viewport is used | n/a | 14.1 | Add the sizes |
| Screenshots from the release build, not only development mode | NOT DONE | The comparison runs against the development build | n/a | 14.1 | Run it against the release build |
| The smoke test and crawler are extended for Skills, Integrations, Kiri, MCP details, hover, right-click, the existing-session menu, the responsive layout, the sticky sidebar and the resizing | PARTLY DONE | The crawler walks 20 screens and the smoke test has 38 checks; the named interactions are not all covered | `df8539b` | 14.2 | Add the named checks |
| The crawler never triggers a destructive action in the real profile | DONE | The destructive controls are skipped and the provider set is checked before and after | `df8539b` | 14.2 | None |
| The Rust gate runs at each checkpoint | DONE | fmt, clippy, test and release build all pass on `df8539b` | `df8539b` | 14.3 | Repeat at each commit |
| A live sidecar test covers authentication, compatibility, readiness, execution and events | PARTLY DONE | The live run covers authentication, compatibility, readiness and execution; the event delivery is covered by the unit test | `df8539b` | 14.3 | Add the live event check |
| The report separates unit, integration, live-provider, hardware and visual tests | PARTLY DONE | The audit separates them; the release report does not exist yet | `df8539b` | 14.3 | Write it into `docs/BUILD_STATUS.md` |

## 13. Licensing and distribution

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The Rust, JavaScript, Three.js, avatar, Rig, OpenCode V2, MCP, Kiri, font, icon, runtime and installer licences are audited | NOT DONE | No audit exists | n/a | 15 | Run the audit |
| The avatar stays unchanged in the development build | DONE | The files are byte-identical to the backup | `e03100e` | 15 | None |
| The portrait redistribution question is documented as a blocker | DONE | The Needs-user list in the audit | `df8539b` | 15, 16 | The person's decision |
| A software bill of materials is generated | NOT DONE | No SBOM exists | n/a | 15 | Generate it |
| The third-party notices, the licence inventory and the distribution permissions are prepared | NOT DONE | None exist | n/a | 15 | Write them |
| The signing status is stated truthfully | DONE | No certificate is available, so the installer will ship unsigned and say so | n/a | 15 | Keep it that way |

## 14. Needs-user items

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The NVIDIA-shaped fixture decision | BLOCKED | `crates/xeloxy-security/src/redact.rs` is unchanged | `fbad023` | 16 | The person's decision |
| The Slack live credentials | BLOCKED | No credentials are held | n/a | 16 | The person supplies them |
| The webcam test with the person present | BLOCKED | The consent path is built; the live test is not run | `df8539b` | 16 | The person is present |
| The Arc A380 performance validation | BLOCKED | No measurement is recorded | n/a | 16 | The person is present |
| Installing Kiri for the live test | DONE | Kiri is installed on this machine and the live check returned `running` with the real executable, context and endpoint | `48a7d87` | 16 | None |
| Approval for a background reminder service | BLOCKED | None was created | n/a | 16 | Approval |
| Approval for a Windows startup entry | BLOCKED | None was created | n/a | 16 | Approval |
| The C: cleanup after the E: install and reinstall | BLOCKED | The installer does not exist yet | n/a | 16 | Approval after the installer passes |

## 15. Excluded features

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| No Usage, Environment, Library, Help, Cloud or Analytics sections | DONE | The Settings navigation in `modules/views/settings.js` has none of them | `df8539b` | 17 | None |
| No OpenCode V1 option | DONE | The engine list has Auto, OpenCode and Rig | `df8539b` | 17 | None |
| No dead navigation or decorative screens | DONE | The Automations screen now creates, switches, runs and deletes real automations through routes; the smoke test creates one through the form and sees it in the list | `4e97edc` | 17 | None |

## 16. The order of work

| Step | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| Step 1: inspect the repository and the application | DONE | The audit records the state | `df8539b` | 20 | None |
| Step 2: finish the atomic operation, run the gate, smoke and crawler, commit | DONE | The gate, the smoke, the crawler and the visual comparison all pass; the WIP is `df8539b` | `df8539b` | 20 | None |
| Step 3: verify the reference and review Skills, Integrations, the MCP sheet and Settings | DONE | The checksum matches; the four sections were read against the implementation | `df8539b` | 20 | None |
| Step 4: reconcile the four documents and write this table | PARTLY DONE | `docs/QUEUE_STATUS.md`, `docs/MASTER_TODO.md` and `docs/UI_DECISIONS.md` were read; `docs/UI_WIRING.md` does not exist | `df8539b` | 20 | Write the missing wiring document |
| Step 5: validate P1 visually, including the directive's fixes | NOT DONE | The P1 overrides are listed above and are not implemented | n/a | 20 | Implement them |
| Step 6: reprioritize the P2 and WP-C to WP-I queue | DONE | The P2 order is in the directive; the engine delay is fixed and measured. The order the remaining work is done in is written out in `docs/MASTER_TODO.md` under Step 6b: D-16, D-15, D-10, D-11, D-13, D-17. The table now carries the state of each item, and D-16, D-15 and D-10 are done | `a7537af` | 20 | Keep the order |
| Step 7: implement and test every remaining feature | NOT DONE | The rows above show what is left | n/a | 20 | Work down the P2 list |
| Step 8: licensing, SBOM, release build, installer, update, rollback and reinstall | NOT DONE | Nothing has started | n/a | 20 | Start after P2 |

## 17. The V2-D layout repair, 2026-11-21

The glass rewrite in `cb5d1ab` had dropped two base rules from the
stylesheet. The settings navigation had stacked above its content because the
two-column grid rule was lost, and the board did not fit four columns at
1440 because the list width was fixed. The composer and the transcript had
different measures, and the automations list had a width of its own. The
person's own screenshot also showed the skill titles, descriptions and chips
sitting flush against the card edge.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The settings navigation sits beside its content on every settings page and at every width | DONE | The two-column grid rule and the scrolling content column are back in `assets/styles.css`; the captures in `docs/visual/v2d-fixed/settings.png` show the restored layout | `f35fb7e` | 14.1 | None |
| The board fits four columns at 1440 and above | DONE | The list width is fluid between 220 and 340 pixels; the geometry probe measured 105 screen and width combinations and the only finding is the accepted sideways scroll at 1024 | `f35fb7e` | 14.1 | None |
| The composer and the transcript share one measure and one gutter | DONE | Both are driven by the `--measure` and `--gutter` tokens; the captures in `docs/visual/v2d-fixed/chat.png` show the edges lined up | `f35fb7e` | 14.1 | None |
| The automations list uses the standard measure and its rows are aligned | DONE | The inline width is gone and the status, action and switch columns are fixed; the capture in `docs/visual/v2d-fixed/auto.png` shows the alignment | `f35fb7e` | 14.1 | None |
| No text and no control sits flush against the edge of the surface it belongs to | DONE | The skills list rows carry their own horizontal padding; the edge probe walked all 21 screens, measured the text itself rather than the element box, and found zero hits. The report is `docs/visual/edge-audit.json` | `f35fb7e` | 14.1 | None |
| The composer is empty once the message has been sent | DONE | The clear happens before the first await, so a redraw during the wait cannot restore the words. The probe read the field empty right after Enter and still empty when the answer arrived. The report is `docs/visual/fix-verification.json` | `f35fb7e` | 14.2 | None |
| "Show model reasoning" is a real setting | DONE | The chain was read end to end and checked against the running app: the switch flips, the backend holds `show_reasoning`, the value comes back when the screen is reopened, and the setting was restored to the value it was found with | `f35fb7e` | 6.6 | None |
| The captures of the repaired screens are the approved baseline | DONE | `docs/visual/v2d-fixed/` holds the eight screens; the comparison against them is 0% on every screen | `f35fb7e` | 14.1 | None |
| The gate passes on the repaired tree | DONE | fmt clean, clippy clean with `-D warnings`, 976 tests passed and 2 ignored, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, and the secret scan clean with 12 rules | `f35fb7e` | 14.3 | Repeat at each commit |

## 18. The two faults the person reported, 2026-11-21

Two faults were reported against the running release build: the engines never
answered, and the window did not reflow when it was resized. Both were
investigated against the running application rather than from the source
alone.

The engine fault had two causes. The sidecar configuration was written to a
path the sidecar never reads and in a shape it does not accept, so the sidecar
started with no provider and fell back to its own free gateway, which answered
with a usage limit instead of the model. The restart path also raced, so one
connect click could start several children, and a failed readiness probe
reaped a child that belonged to another start.

The window fault was smaller than it looked. The window was resizable and the
layout did follow a real resize. The one real defect was the sidebar
separator, whose grab area was four pixels wide because the sidebar clips its
children, so the handle could only be caught by aiming at it.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The OpenCode V2 engine answers a real message | DONE | A live chat on the release build answered "PONG" through OpenCode V2 in 1580 ms, with the transport recorded as `v2` and the model as `nvidia/nemotron-3.5-lightning-30b-a3b` | `16e62d3` | 14.1 | None |
| The Rig engine answers a real message | DONE | The same conversation answered "RIGPONG" through Rig in 874 ms, with the transport recorded as `nvidia-nim` | `16e62d3` | 14.1 | None |
| A follow-up turn on the same conversation answers | DONE | The conversation was carried across turns, and the engine session stayed the same | `16e62d3` | 14.1 | None |
| The sidecar reads the configuration XELOXY writes | DONE | The configuration is written to the canonical `$XDG_CONFIG_HOME/opencode/opencode.json` in the shape the sidecar reads: a singular `provider` block, a bare package name, the model keyed by its bare name and carrying its id | `16e62d3` | 14.1 | None |
| The sidecar reads nothing from another application | DONE | The log of the current sidecar run holds no reference to another application and loads no plugin from outside the profile | `16e62d3` | 14.1 | None |
| One connect click starts one engine | DONE | The start and the stop are serialised behind one lock and a restart is coalesced into one ticket, so overlapping starts cannot reap each other's child | `16e62d3` | 14.1 | None |
| The readiness probe asks for the model the person can use | DONE | The probe is pointed at the connected model when a provider is connected after startup, so `model_ready` means the model XELOXY would serve answered | `16e62d3` | 14.1 | None |
| The window reflows when it is resized | DONE | A sweep of 10 scenarios and 13 sizes at four display scalings found no overflow and nothing off screen. The responsive captures at 1280 by 720, 1000 by 700 and 800 by 600 are clean | `99f0af4` | 14.1 | None |
| The sidebar separator can be caught without aiming | DONE | The grab area measures eight pixels at every width, up from four, and the visible line stays where it was. The drag moves the sidebar and the workspace follows in both directions with nothing overflowing | `99f0af4` | 14.1 | None |
| A chat that arrives while the engine is down names the state | DONE | The chat path reads the engine state and says that the engine is still starting or that it is not running, instead of passing on a transport error | `3b1c673` | 14.1 | None |
| The parity capture drives the current shell | DONE | The capture signs in through the gate the shell actually has, reaches the screens through the navigation the shell actually has, and restores a minimised window before it resizes it | `f0b08f4` | 14.1 | None |
| The gate passes on the repaired tree | DONE | fmt clean, clippy clean with `-D warnings`, 977 tests passed and 2 ignored, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, the visual comparison 0% on the main area of all eight screens, and the secret scan clean with 12 rules | `3b1c673` | 14.3 | Repeat at each commit |

## 19. The reminders, 2026-11-21

The dashboard's reminder fields were disabled with the reason that Windows
notifications were not available. They are now live. A reminder is a local
note, so it fires whether or not the engine is running.

The work had three parts. The backend now owns the reminder bookkeeping: a
task carries its own id, a reminder that has fired waits for the person, and a
snooze brings it back later. The list itself still belongs to the interface,
and saving it does not clear a fired flag or a snooze. The desktop shell
carries the notification plugin and listens for the reminders on the shared
bus, and it listens before the watcher starts, so a reminder that was already
due when the app opened is announced rather than missed. The interface enables
the time and kind fields, sounds an alarm, and offers a snooze and a
dismissal.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| A reminder with a time comes due and fires | DONE | A live probe of sixteen checks passed on the release build: the test reminder fires, the event arrives on the stream with its id and kind, and the alarm box is on the screen | `ec15534` | 14.1 | None |
| Windows shows the reminder | DONE | The toast was captured on the screen of the running release build: "XELOXY / Alarm: Test reminder" | `ec15534` | 14.1 | None |
| An alarm sounds as well as a toast | DONE | The interface plays three tones at 880 Hz when the reminder event arrives, and the alarm box names the kind | `ec15534` | 14.1 | None |
| A snooze brings the reminder back later | DONE | The snooze moves the due time five minutes on, clears the fired flag and records the snooze until, and the probe read the snooze back | `ec15534` | 14.1 | None |
| A dismissal closes the reminder | DONE | The dismissal marks the task done and fired and clears the snooze, and the probe read the dismissal back | `ec15534` | 14.1 | None |
| A stale save does not resurrect a fired reminder | DONE | The save merges the fired flag and the snooze from the stored entry, and two tests cover the save that keeps them | `ec15534` | 14.1 | None |
| A reminder fires without the engine running | DONE | The watcher is started outside the engine block in both binaries, and a reminder is a local note rather than a request to a model | `ec15534` | 14.1 | None |
| A reminder that came due while the app was closed is not lost | DONE | The interface restores a fired reminder that has not been handled when the app opens again | `ec15534` | 14.1 | None |
| No background service and no startup entry is created | DONE | The directive asks for the person's approval before either is made, so the in-app watcher was used and the limitation is written down in the gap map and the master list | `ec15534` | 14.1 | Ask the person before adding either |
| The gate passes on the reminders | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 208 tests in the interface crate, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `ec15534` | 14.3 | Repeat at each commit |

## 20. The cache, 2026-11-21

The Advanced screen offered a repair and a reset that only said the work was
not available yet. Both are live now. The cache holds derived data only, so
the repair and the reset never touch the profile, the conversations or the
files.

The work had four parts. A new cache module reads the cache folder, measures
it, lists what is inside it and knows which parts are derived, and it refuses
to work when the cache sits inside the profile or the other way round. A
repair rebuilds the memory index and removes the derived entries. A reset
removes them and asks the desktop shell to clear the window's own folder at
the next start, because that folder is in use while the app runs. The job
runs in the background in two steps, reports its progress on the event stream,
refuses a second job while one is running and can be stopped between its
steps. The Advanced screen reads the cache and shows the size and the state
of the memory index, and the repair surface names the cache folder, says that
the profile is never touched and marks the window's own folder as in use.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The Advanced screen reads the cache | DONE | The row reads a real size and the state of the memory index, and the live probe found the row is not still reading | `0e0c8c0` | 14.1 | None |
| The repair surface opens and says what it will not touch | DONE | The surface names the cache folder, says the profile, the conversations and the files are never touched, and lists what is inside the cache | `0e0c8c0` | 14.1 | None |
| A repair runs and frees the space | DONE | The live probe watched the job go from running to finished, the backend reported the repair as done and the cache fell from 815.5 MB to 325.6 MB | `0e0c8c0` | 14.1 | None |
| A reset clears the derived cache | DONE | The live probe watched the reset finish and the backend reported it as done | `0e0c8c0` | 14.1 | None |
| The window's own folder is not deleted while it is in use | DONE | The cache lists the window's folder as in use, and the reset leaves a marker instead of deleting it | `0e0c8c0` | 14.1 | None |
| The window's own folder is cleared at the next start | DONE | The release build was stopped and started again: the log says the cache was cleared because a reset asked for it, the marker is gone and the cache holds only the window's fresh folder | `0e0c8c0` | 14.1 | None |
| The profile is never part of a repair or a reset | DONE | The backend refuses to work when the cache and the profile overlap, and the live probe found the profile's own files still there after the repair and the reset | `0e0c8c0` | 14.1 | None |
| A second job is refused and a job can be stopped | DONE | The backend answers 409 while a job is running, and the cancel route stops the job between its steps | `0e0c8c0` | 14.1 | None |
| The gate passes on the cache | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 222 tests in the interface crate, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `0e0c8c0` | 14.3 | Repeat at each commit |

## 21. The model shortcuts, 2026-11-21

The Keyboard shortcuts screen offered a button that only said the work was
not available yet. It is live now. A shortcut is a key from Ctrl+1 to Ctrl+9
that switches to one model, so the models the person uses are one key away.

The work had four parts. The settings hold a map from a model to a key, and
the backend checks every key before it is written: the key has to be one of
the nine, a key that is already taken is refused, an empty model is refused,
and the key is stored in the same lower-case form every time. A shortcut for a
model that is no longer connected is kept, because the model may come back,
and the screen counts only the models it knows about. The screen shows how
many of the keys are set, offers a real button to add one, shows the key
beside each model, and reads the map from the backend rather than keeping its
own copy. The picker asks for the model first and then for the key, and a key
can be taken back. Ctrl+1 to Ctrl+9 switches to the model that holds that key
and says which model was chosen; an unassigned key does nothing, and the keys
the app already uses, such as Ctrl+N and Ctrl+K, are left alone.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| A shortcut can be assigned to a model | DONE | The picker opens, the models are listed and the nine keys are offered, and the backend kept the map it was given | `9245de8` | 14.1 | None |
| The shortcut is saved and read back | DONE | The route test saves a shortcut and reads it back, and the live probe found the backend still holding the map after the screen was closed and reopened | `9245de8` | 14.1 | None |
| A bad key is refused | DONE | The backend answers 400 for a key outside the nine, for a key that is already taken and for an empty model | `9245de8` | 14.1 | None |
| The screen shows what is set | DONE | The count reads "1 of 37 keys set" and the row shows the key beside the model | `9245de8` | 14.1 | None |
| The key switches the model | DONE | The live probe pressed Ctrl+1 and the model chip changed from the Lightning model to the Bolt model, and an unassigned key did nothing | `9245de8` | 14.1 | None |
| A shortcut can be taken back | DONE | The removal works and the backend no longer holds the key | `9245de8` | 14.1 | None |
| The keys the app already uses are left alone | DONE | Ctrl+1 to Ctrl+9 are the only keys the handler reads, so Ctrl+N and Ctrl+K keep their own behaviour | `9245de8` | 14.1 | None |
| The gate passes on the shortcuts | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 230 tests in the interface crate, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `9245de8` | 14.3 | Repeat at each commit |

## 22. The profile actions, 2026-11-21

The Account screen offered a set of controls that only said the work was not
available yet. They are live now. A profile is the folder the app keeps its
own data in, so the actions around it decide what happens to that data.

The work had five parts. A profile is a folder beside the active one that
holds a profile file, so the list is read from the disk and no register has to
be kept in step. A new profile is made beside the active one, and a name that
is already taken gets a number. Switching writes a small pointer file and asks
the desktop shell to start again on the chosen profile, so the old copy lets go
of its files before the new one takes them. The export writes a zip file of
the profile's own files and leaves out the logs, the backups, the Python
folder and the engine's cache and home folders, because they are either large
or copied again at every start. The password is kept in the vault under one
entry, and the backend starts locked when the vault holds one; while the
profile is locked every route under `/api` answers 423, except the three the
gate needs, and the lock can be set by hand or after a time, with never, five
minutes and thirty minutes offered. The Account screen shows the name and the
date the profile was made and offers the real controls: rename, set or change
the password, the lock, the switch, the export and the removal. The removal
asks for the name to be typed and leaves the work for the next start, so a
profile is never removed while the app is using it.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The profiles beside the active one are listed | DONE | The live probe listed the profiles and marked the one in use, and the route test reads the same list | `6592b8f` | 14.1 | None |
| A new profile is made beside the active one | DONE | The route test made a profile beside the active one and read it back in the list | `6592b8f` | 14.1 | None |
| Switching starts the app on the chosen profile | DONE | The switch writes the pointer file and calls the desktop restart hook, and the new copy waits for the old one to let go of its files | `6592b8f` | 14.1 | None |
| The profile is exported to a file | DONE | The live export wrote 123,860,698 bytes and 6,200 files, and the zip was opened again with the standard reader: it holds `config/profile.json` and holds neither `logs/` nor `config/engine/home/` | `6592b8f` | 14.1 | None |
| A removal is left for the next start | DONE | The route test left the marker and the desktop shell and the command line both read it before the app opens | `6592b8f` | 14.1 | None |
| The profile is locked and the password opens it | DONE | The live probe found the profile locked, the API answering 423, the wrong password refused with 401 and the right one opening the routes again | `6592b8f` | 14.1 | None |
| The lock can be set by hand or after a time | DONE | The route test found a profile with no password cannot be locked, and the setting offers never, five minutes and thirty minutes | `6592b8f` | 14.1 | None |
| The screen shows the name and the date the profile was made | DONE | The route test renamed a profile and the date it was made on was kept | `6592b8f` | 14.1 | None |
| The gate passes on the profile actions | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 253 tests in the interface crate and 1033 across the workspace, the release build succeeded, the smoke test 42 of 42, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `6592b8f` | 14.3 | Repeat at each commit |


## 23. The update controls, 2026-11-21

The Updates screen offered a set of controls that only said the work was not
available yet. They are live now, and the screen tells the truth about what
the app can and cannot do.

The work had four parts. The screen reads the real versions from the backend
rather than strings it made up: the app's own version, the engine's version
and where the engine's binary comes from. The update mode is saved through
the backend and read back from it, so the screen shows what was kept rather
than what was chosen a moment ago. The controls that would use the updater
are disabled with the reason, because the updater is built with the
installer: there is no release channel to check, nothing to download, and no
earlier version to go back to. The two switches that promised an automatic
check and an automatic download were taken off the screen, because a promise
the app cannot keep is worse than no promise.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The screen shows the real versions | DONE | The route test found the app version in the payload and it is the version the build carries, and the live probe read "0.1.0" from the running app and found it on the screen | `02d0db5` | 14.1 | None |
| The update mode is saved and read back | DONE | The route test changed the mode and read it back from the screen's own payload, and the live probe changed the mode through the route and found the list showing the saved choice | `02d0db5` | 14.1 | None |
| Off means no request is allowed | DONE | The route test found `may_check` false while the mode is off and true once it is on, and the older test proves the mode is stored and that Off allows no request | `02d0db5` | 14.1 | None |
| No control on the screen is a tooltip | DONE | The crawler found the Updates screen with five controls, none of them a tooltip, and every disabled one with a reason | `02d0db5` | 14.1 | None |
| The gate passes on the update controls | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 254 tests in the interface crate, the release build succeeded, the smoke test 43 of 43, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `02d0db5` | 14.3 | Repeat at each commit |

## 24. The three faults the person reported, 2026-11-21

Three things were reported as broken: the Speak button made no sound, the
voice input was slow, and a chat said only that the engine did not answer.
All three are fixed, and each one is now watched by a test so it cannot come
back quietly.

The Speak button was silent because the decoder in the page read the samples
out of the audio bytes and threw them away. The buffer was made, filled with
zeros and played, so the button did nothing without saying so. The decoder
now writes the samples into the buffer. The smoke test watches the buffer the
page builds and fails when it is silent.

The voice input was slow because the local speech to text ran the command
line tool, and the tool loaded its model on every request. The load was most
of the time a transcription took: twelve seconds and more for the small
model. The model now lives in a worker process that stays alive, so it is
loaded once and each request is only the transcription. The command line tool
is still the fallback when the worker cannot run on the machine. The base
model is the one that is used, because it is about three times quicker than
the small model and it writes the same words for ordinary dictation.

A failed chat said "The request failed. The engine did not answer." and
nothing else, so the person could not tell what to do. The backend already
gave the reason; the page threw it away. The transcript now carries the
reason, so a missing conversation, a model that cannot see an image and an
engine that timed out each say what they are.

The visual gate was also made deterministic. The pointer keeps the place it
was left in, and a row under it took its hover colour, so a capture
depended on where the mouse happened to be and the comparison failed for a
reason that had nothing to do with the code. The capture now parks the
pointer where it hovers nothing.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The Speak button makes a sound | DONE | The live probe measured the page's buffer at a peak of 0.600 and the audio device at a peak of 0.600 while the app spoke, against a device peak of 0 before the fix | `5a15ecc` | 14.1 | None |
| A silent buffer is caught before it ships | DONE | The smoke test watches the buffer the page builds and passed with the same peak of 0.600 | `5a15ecc` | 14.3 | Repeat at each commit |
| The voice input answers in about a second | DONE | The live probe transcribed the same clip in 4.7 seconds the first time and about 1.0 second after that, with the exact words, against 12.8 seconds every time before, and the worker process was found running with the base model | `5a15ecc` | 14.1 | None |
| The command line tool is still the fallback | DONE | The worker is dropped and the command line tool takes the work when the worker cannot run on the machine, and the worker is not started again after it has gone | `5a15ecc` | 14.1 | None |
| A failed chat says why | DONE | The live probe made the chat fail with a known reason and the transcript read "The request failed: the engine did not answer in 30 seconds" | `5a15ecc` | 14.1 | None |
| The visual capture does not depend on the mouse | DONE | The capture parks the pointer where it hovers nothing, and the comparison was 0% on all eight screens both on its own and straight after the crawler had left the pointer over a row | `5a15ecc` | 14.3 | Repeat at each commit |
| The gate passes on the three faults | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1036 tests, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `5a15ecc` | 14.3 | Repeat at each commit |

## 25. The window identity, 2026-11-22

The reminder toast worked, but it was not XELOXY's toast. The heading said
"XELOXY" and the line above it said "Windows PowerShell", and the application
had no presence in the notification area at all.

The cause was in the notification plugin, not in the app.
`tauri-plugin-notification` sets the toast's application id only when the
executable's folder does not end with `target\debug` or `target\release`. A
release build lives in exactly that folder, so the id was never set, and the
notification library underneath fell back to the id it uses for its own
notifier, which belongs to Windows PowerShell. The plugin's builder has no
method to set the id by hand. The plugin was removed and the shell speaks to
the notification library directly, with the application id on every toast.

The shell now owns its Windows identity. `identity.rs` declares the id
`com.xeloxy.desktop` and the name XELOXY, sets the process's id at startup,
and registers the same id for the current user with the display name and the
executable's icon path. `tray.rs` puts the cube in the notification area,
with Open and Quit on the menu and a left click that restores the window.
Closing the window still quits: no background residency and no startup entry
were added, because the directive asks for the person's approval first.

One cosmetic limit is recorded rather than papered over. The toast's small
logo is not drawn by this Windows build for an application that is not
installed, and the notification library offers no call to set it on Windows.
The attribution name, which is what the person reads, is correct. The
installed build's Start Menu shortcut is the remaining piece and is checked
when the installer is tested.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The toast is attributed to XELOXY | DONE | The toast was captured on the running release build and the line above the heading read "XELOXY" instead of "Windows PowerShell" | `e5fdfae` | 14.1 | None |
| The process carries its own application id | DONE | The shell sets the id with `SetCurrentProcessExplicitAppUserModelID` before the window is made, and the registry key under `Software\Classes\AppUserModelId\com.xeloxy.desktop` holds DisplayName XELOXY with the executable's icon path | `e5fdfae` | 14.1 | None |
| The app is findable in the notification area | DONE | The XELOXY cube was found in the notification area of the running release build; a left click restores the window and the menu offers Open and Quit | `e5fdfae` | 14.1 | None |
| Closing the window still quits | DONE | No close handler was added and no background service or startup entry was made; the app ends when the window closes | `e5fdfae` | 14.1 | None |
| The toast's small logo | NOT TESTED, installed build | The logo is not drawn for an application that is not installed and the library offers no call to set it on Windows; the name is correct | `e5fdfae` | 14.3 | Check again after the installer makes the Start Menu shortcut |
| The gate passes on the identity work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1036 tests, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `e5fdfae` | 14.3 | Repeat at each commit |

## 26. The typography and control sizing, 2026-11-22

The directive asks for a typography refinement, a button and control sizing
pass, a denser professional desktop layout, and a screenshot-based acceptance
record. The work was measured on the running app rather than read off the
stylesheet, because the stylesheet says what was asked for and the screen says
what the person gets.

Two tools were written for it and both are in the repository.
`tools/ui-type/measure.js` walks all 21 screens and records the computed type
of every piece of text and the real box of every button, field and control.
`tools/ui-type/responsive.js` puts the app through seven window sizes and
three display scalings and fails if the page scrolls sideways, if a control is
smaller than 24 pixels in either direction, if a word is cut off, or if the
walk did not reach the screen it meant to measure.

The scale was already a scale. What was missing was that some elements were
not on it. The page title in the header bar was a `<b>` inside a 600-weight
bar, so the browser's `bolder` resolved it to 900, and 900 is not a step on
the scale; `b` and `strong` are now pinned to `--fw-bold`. The "Try the voice"
button was 55 pixels tall with its label wrapped onto two lines, because the
field beside it had `width:100%` inside a flex row and squeezed the button; a
field in a row now takes the room that is left over and a button never wraps
its label. Eight icon buttons had no size rule at all and fell back to the
browser's own 23 pixels, and they now carry `.ib`, a 28 pixel square around a
16 pixel glyph. The switches were 22 pixels, under the WCAG 2.2 minimum target
size, and are now 24. The date and time fields were 35.5 pixels because
Chromium gives them a taller inner box, and their padding now takes those two
pixels back so a row of fields lines up.

The sizes are tokens now, not values picked per element: `--ctl-h-sm` 28,
`--ctl-h-md` 32, `--ctl-h-lg` 40, `--field-h` 32, `--bar-h` 46, `--icon-sm`
14, `--icon-md` 16, `--icon-lg` 20, `--card-pad-y` 12 and `--card-pad-x` 14.
The compact preference lowers the control heights by 4 pixels and the header
bar by 4 pixels, so the same tokens carry the denser mode.

The layout is tighter without losing hierarchy. The header bar is 6 pixels
shorter, the settings content padding is 8 pixels smaller on each side, the
settings navigation is 16 pixels narrower, the board padding is 4 pixels
smaller, the avatar bar buttons are 2 pixels smaller and the toast is 4 pixels
shorter. The cards keep their titles and their descriptions; only the air
around them went.

The first responsive pass found a real defect. The sidebar folded to icons at
800 pixels, and in the folded rail the search and the notifications were
pushed out of the column, the workspace names were gone and each workspace row
collapsed to a 16 pixel-wide target. The fold now happens below 700 pixels
instead, the rail is 72 pixels, the brand row becomes a short column so the
logo, the search and the notifications are each centred and reachable, a
workspace is a 32 pixel square carrying its colour dot, and the workspace menu
is on the right click, the same as a session row. The alarm card was also
capped at `min(300px, 100vw - 32px)`, because at a 640 pixel window it covered
most of the work area.

The previous approved baseline was not overwritten. The comparison against
`docs/visual/v2d-fixed/` now differs by 3.4% to 29.2% on the main area, which
is the point of the pass: the pixels moved on purpose. The new state was
captured into a new baseline, `docs/visual/v2e-type/`, and the comparison
against it is 0% on all eight screens. The before and after captures are in
the repository, so the difference can be read rather than taken on trust.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| One type scale is in use | DONE | The audit of all 21 screens before and after is in `docs/visual/type-audit-before.json` and `docs/visual/type-audit-after.json`; the only sizes now on the screens are 11, 12, 13, 14, 15 and 20 pixels at weights 400, 500, 600 and 700, and nothing is at 900 | `4c40d77` | 5.3 | None |
| One sizing scale is in use | DONE | The control heights are 28, 32 and 40 pixels and the fields are 32, all from tokens; the audit records the real box of every control on every screen | `4c40d77` | 5.3 | None |
| A button never wraps its label | DONE | The "Try the voice" button was 55 pixels tall with the label on two lines and is now 32 pixels on one line; the field beside it takes the room that is left over | `4c40d77` | 5.3 | None |
| Every control meets the target size | DONE | The switches were 22 pixels and are now 24; the eight icon buttons that had no size rule were 23 pixels and are now 28; the responsive check fails on anything under 24 | `4c40d77` | 5.5 | None |
| The layout is denser without losing hierarchy | DONE | The header bar, the settings navigation, the settings content padding, the board padding, the avatar bar buttons and the toast were all reduced, and the before and after captures show the cards keeping their titles and descriptions | `4c40d77` | 5.3 | None |
| The narrow window keeps its controls | DONE | The sidebar folded at 800 pixels and the folded rail lost the search, the notifications and the workspace names, and the workspace rows collapsed to 16 pixel targets; the fold moved to 700 pixels, the rail is 72 pixels, the brand row is a column, a workspace is a 32 pixel square and the workspace menu is on the right click | `4c40d77` | 5.4 | None |
| The responsive check is a gate, not a claim | DONE | Seven window sizes and three display scalings on four screens, 40 combinations, checking for sideways scroll, controls under 24 pixels, clipped words and walks that did not reach their screen; 0 problems | `4c40d77` | 5.4 | Repeat at each commit |
| The before and after are recorded | DONE | The captures of all 21 screens are in `docs/screenshots/typography-before/` and `docs/screenshots/typography-after/`, and the narrow captures are in `docs/screenshots/responsive/`; the design system and the QA report were updated | `4c40d77` | 5.3 | None |
| The accepted baseline was not replaced to hide a difference | DONE | The comparison against `docs/visual/v2d-fixed/` differs by 3.4% to 29.2% on the main area and is reported as such; the new state was captured into `docs/visual/v2e-type/`, against which the comparison is 0% on all eight screens | `4c40d77` | 14.1 | Repeat at each commit |
| The gate passes on the typography work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1036 tests and 2 ignored, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, every screen within the visual tolerance, and the secret scan clean with 12 rules | `4c40d77` | 14.3 | Repeat at each commit |

## 27. The security audit, the first four batches, 2026-11-22

The directive asks for a security review of the whole application, a fix for
every confirmed finding, a regression test for every significant fix, and a
written audit at the end. Three read-only reviews were run against the
repository and their reports are kept outside it, in
`E:\XeloxyGameFactory\reports\`: the Rust core review (AUD-01 to AUD-12), the
WebView, desktop, sidecar and Rig review (A1 to A11, B1 to B9, C1 to C3), and
the skills, MCP, connectors, dependencies and code quality review (28
findings, 9 of them High). The findings are worked in batches, and this
section records the first four.

Batch 1 hardened the local API. The `Origin` header was compared with the
`Host` header by prefix, so a lookalike origin was accepted, and the
comparison is exact now and understands a bracketed IPv6 host. The page
carries a content security policy together with `X-Content-Type-Options`,
`Referrer-Policy` and `X-Frame-Options`, the inline import map is gone, a path
the app does not have answers with a 404, and the development interface is
only served by a debug build. The MCP sign-in page escaped the server's own
words and carries its own policy. Removing the profile password asks for the
current password and answers 401 when it is wrong.

Batch 2 closed the two places where text reached the page unescaped, the
toast and the error line on the sign-in and setup screens, and made the skill
creator write its values as quoted YAML scalars, so a name with a newline in
it can no longer add a key of its own, including the `review:` key.

Batch 3 made the skills actually enforced. The permission manifest and the
`review:` marker were parsed and then ignored; a skill now has to be switched
on, reviewed or approved by the person, in scope for the workspace, and free
of a refused permission. A skill body enters the system prompt as reference
material inside an untrusted block. The approval poller watches every
configured workspace and not only the profile root, and the chat request
carries the workspace.

Batch 4 hardened MCP and connectors. A local MCP server was started as an
arbitrary command with no confirmation and no record; the command is confirmed
first, the server has to declare the shell permission, the registry refuses a
local server that does not, and the command is audited. The network policy
was checked against the address as it was typed; the name is resolved first
and the check runs on add, on start, on probe and on every request. The
endpoints an OAuth server names in its metadata have to share the origin of
the issuer. A sign-in that is never finished is forgotten after ten minutes.
The Slack callback checks the proof it handed out. Removing a server takes
its token and its OAuth client details out of the vault with it. A tool whose
description or input schema tries to steer the model is refused. The add, the
update, the remove, the start, the stop and the sign-in are all written to the
audit log.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The local API refuses a foreign origin | DONE | The comparison is exact and understands a bracketed IPv6 host; the tests cover a foreign origin, a lookalike loopback host and another port | `6ce012b` | 14.3 | None |
| The page carries a policy and the security headers | DONE | The content security policy, `X-Content-Type-Options`, `Referrer-Policy` and `X-Frame-Options` are on every response; the inline import map is gone and a path the app does not have answers with a 404 | `6ce012b` | 14.3 | None |
| The sign-in page cannot run a server's script | DONE | The title and the message are escaped and the page carries its own policy | `6ce012b` | 14.3 | None |
| The profile lock cannot be taken off without the password | DONE | Removing the password asks for the current password and answers 401 when it is wrong | `6ce012b` | 14.3 | None |
| No text reaches the page unescaped | DONE | The toast and the error line on the sign-in and setup screens go through the escape helper | `6ce012b` | 14.3 | None |
| A skill name cannot add a frontmatter key | DONE | The values are written as quoted YAML scalars | `6ce012b` | 14.3 | None |
| The skill manifest and the review marker are enforced | DONE | A skill has to be switched on, reviewed or approved, in scope, and free of a refused permission; the twelve skill runtime tests and the approval test cover it | `6ce012b` | 14.3 | None |
| Skill text enters the prompt as reference material | DONE | The body is wrapped in an untrusted block | `6ce012b` | 14.3 | None |
| A request raised in a workspace is seen | DONE | The approval poller watches every configured workspace and the chat request carries the workspace | `6ce012b` | 14.3 | None |
| A local MCP server is confirmed, declared and audited | DONE | The command is confirmed first, the server has to declare the shell permission, the registry refuses a local server that does not, and the command is in the audit log | `6ce012b` | 14.3 | None |
| The network policy is checked against the resolved address | DONE | The name is resolved first and the check runs on add, on start, on probe and on every request | `6ce012b` | 14.3 | None |
| An OAuth server cannot point the sign-in elsewhere | DONE | The endpoints in the metadata have to share the origin of the issuer | `6ce012b` | 14.3 | None |
| A sign-in that is never finished is forgotten | DONE | The proof key is dropped after ten minutes | `6ce012b` | 14.3 | None |
| The Slack callback checks its proof | DONE | A callback without the right proof is refused | `6ce012b` | 14.3 | None |
| Removing a server takes its secrets with it | DONE | The token and the OAuth client details are deleted from the vault | `6ce012b` | 14.3 | None |
| A tool that tries to steer the model is refused | DONE | The description and the input schema are both scanned | `6ce012b` | 14.3 | None |
| The server lifecycle is audited | DONE | The add, the update, the remove, the start, the stop and the sign-in are all written down with the server id and the transport | `6ce012b` | 14.3 | None |
| The gate passes on the security work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1067 tests and 2 ignored, and the secret scan clean with 12 rules | `6ce012b` | 14.3 | Repeat at each commit |
| The remaining findings are worked | OPEN | The password generator and the temporary files are done in section 28; the controls that do nothing, and the dependency advisories and the notices, are still to do | none | 14.3 | Section 28, then batches 6 and 7 |
| The audit document is written | OPEN | `docs/FINAL_SECURITY_AUDIT.md` does not exist yet | none | 14.3 | After batch 7 |

## 28. The security audit, the fifth batch, 2026-11-22

The fifth batch covers the findings that were about how a value is made and
where it is written.

The password the local server is started with was made by a generator seeded
with the clock and the process id, so it could be run backwards from what it
produced. It is drawn from the operating system's random source now, 48
characters from a 62 character alphabet, with the bytes that would favour one
character over another thrown away, and the generator answers with an error
rather than fall back to a weak password.

The recording of the person, the folder the speech to text tool writes into,
the worker script that runs the transcription and the synthesised speech were
named after the clock and a counter, so another program on the same machine
could work out where they were going to be written. The names are drawn from
the random source now.

The credential manager hands over a blob that has to be freed. The blob was
freed when the value was read, but not when the value turned out not to be
text, so a secret that was not text stayed in the process memory. It is freed
on that path too now, and a test reads the same secret three times to show
that the stored credential survives the free.

The configuration XELOXY writes for the sidecar asked before the agent edits a
file, runs a command, fetches a page or reaches outside the authorised
folders, but it had no rule for the MCP tools, while the settings screen told
the person that MCP tools ask first. The sidecar names an MCP tool
`<server>_<tool>`, and the name of the server is not known when the file is
written, so the rule matches any action with an underscore in it. The one
built-in action that is not an MCP tool is allowed again after it, so the rule
asks for MCP tools and nothing else changes.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The password of the local server cannot be run backwards | DONE | The password is drawn from the operating system's random source, the biased bytes are thrown away, and the generator answers with an error rather than fall back | `f016915` | 14.3 | None |
| The temporary files cannot be guessed | DONE | The recording, the speech to text folder, the worker script and the synthesised speech are named from the random source | `f016915` | 14.3 | None |
| The vault frees the blob on every path | DONE | The blob is freed when the value is not text as well, and a test reads the same secret three times | `f016915` | 14.3 | None |
| The sidecar asks before an MCP tool runs | DONE | The configuration has a rule for the MCP tool actions, and the one built-in action that is not an MCP tool keeps the answer it had | `f016915` | 14.3 | None |
| The gate passes on the security work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1071 tests and 2 ignored, and the secret scan clean with 12 rules | `f016915` | 14.3 | Repeat at each commit |
| The remaining findings are worked | OPEN | The controls that do nothing, and the dependency advisories and the notices, are still to do | none | 14.3 | Batch 6 is section 29 |
| The audit document is written | OPEN | `docs/FINAL_SECURITY_AUDIT.md` does not exist yet | none | 14.3 | After batch 7 |

## 29. The security audit, the sixth batch, 2026-11-22

The sixth batch covers the findings that were about what the interface promises,
and one regression the first batch caused.

The settings screen offered isolation for agent shell commands, for MCP servers
and for skills, and the values were saved to the profile. No code read them,
and no code path ran a command, a server or a skill script inside a container,
so the screen told the person that work was contained when it was not. The
switches, the cards that described them and the per-server box in the MCP sheet
are gone. The page says what is true: XELOXY checks whether Kiri is installed
and can open it, and nothing runs inside a container in this build.

The skills screen had an import button that reported that the feature was not
available yet, and a remove button that filtered a list in the browser without
ever asking the backend, because there is no route that removes a skill. Both
are gone. The migration tool remains the one way a skill set comes in.

The sidecar's standard output and its error output were written to the log as
they came. The redactor that protects the audit log was not applied to them, so
a key the sidecar printed in an error message would have been written down in
plain text. The output goes through the redactor now, and the redactor knows
the sidecar's own password and the provider keys that were handed to the child.

The first batch made the development interface a debug-only thing, because a
release build should not read the source tree. The same switch also turned off
the sample data that the visual comparison captures, so the comparison was
measuring the person's own data against a baseline of sample data, and seven
of the eight screens were outside the tolerance for that reason alone. The
sample data has a switch of its own now. A release build shows it only when
that switch is deliberately turned on, and an installed build never turns it
on, so the app always shows the person's own data.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The interface does not promise containment it cannot deliver | DONE | The Kiri switches, the cards that described them and the per-server box are gone, and the page says that nothing runs inside a container in this build | `1f8cb89` | 14.3 | None |
| The interface does not offer a control that does nothing | DONE | The skill import button and the skill remove button are gone, and the crawler walks all 21 screens and finds no control that does nothing | `1f8cb89` | 14.3 | None |
| The sidecar's output cannot carry a key into the log | DONE | The child's output goes through the redactor, which knows the sidecar password and the provider keys, and a test reads a line with both in it | `1f8cb89` | 14.3 | None |
| The visual comparison measures the interface and not the person's data | DONE | The sample data has a switch of its own, and the comparison is 0% on all eight screens against the approved baseline | `1f8cb89` | 14.3 | None |
| The gate passes on the security work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1074 tests and 2 ignored, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, the visual comparison 0% on all eight screens, and the secret scan clean with 12 rules | `1f8cb89` | 14.3 | Repeat at each commit |
| The remaining findings are worked | OPEN | The dependency advisories, the notices and the unused dependencies are still to do | none | 14.3 | Batch 7 |
| The audit document is written | OPEN | `docs/FINAL_SECURITY_AUDIT.md` does not exist yet | none | 14.3 | After batch 7 |

---

## 30. The security audit, the seventh batch, 2026-11-22

The seventh batch covers the dependency graph: the advisories, the bill of
materials and the notices, the duplicate versions and the dependencies that no
code uses.

Nothing in the repository ran an advisory check, so there was no evidence for
this build either way. `cargo audit` is installed now and run against the lock
file. It found one real advisory, RUSTSEC-2026-0592: a stack overflow in the
URL crate when it reads the origin of a nested `blob:` address. The MCP sign-in
reads the origin of an address the server gave it, so one address could have
ended the application. The crate is on the fixed release, 2.5.9, and a test
reads the origin of an address with ten thousand nested `blob:` prefixes.

The scan now reports no advisory against the build. It reports eight warnings:
seven crates that are no longer maintained and one unsound crate. Six of the
seven and the unsound one are not in the Windows build at all. The seventh is
`chrono`, which is used in fifty-five places across twenty-four files and has
no fixed release, so it is accepted with the reason written down rather than
left as an open finding.

The bill of materials and both notice files had fallen behind the lock file,
and twelve crates that ship in the desktop build were missing from them.
`tools/security/make-sbom.py` reads the resolved graph with
`cargo metadata --locked` and writes all three. It stops when the numbers do
not agree, and its check mode says whether the files still match the lock
file.

Two majors of the HTTP client sat in the graph, which meant two TLS stacks in
one binary. The HTTP client is on 0.13 and the directory helper on 7, so one
copy of each remains. The reason each remaining duplicate cannot be aligned
is written down in `docs/BACKEND_GAP_MAP.md` section 12.1.

Nine declared dependencies were named by no code. Seven are gone. The two that
were kept were checked and are used: the engine crate logs through `tracing`,
and the security crate uses `tempfile` in nineteen places, including the self
dependency that switches on its test support.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The build is checked against the advisories | DONE | `cargo audit` reports no advisory against the build, and the one it found, RUSTSEC-2026-0592, is fixed | `0bb14a3` | 14.3 | None |
| A nested `blob:` address cannot end the application | DONE | The URL crate is on 2.5.9, and `a_nested_blob_address_does_not_overflow_the_stack` reads the origin of an address with ten thousand nested `blob:` prefixes | `0bb14a3` | 14.3 | None |
| The warnings that remain are accounted for | DONE | Six of the seven unmaintained crates and the unsound one are not in the Windows build, and `chrono` is accepted with the reason written down | `0bb14a3` | 14.3 | None |
| The bill of materials and the notices describe the build | DONE | `python tools/security/make-sbom.py --check` reports 900 packages and says the files match the lock file, and the generator stops when the numbers do not agree | `0bb14a3` | 14.3 | Repeat at each release |
| One copy of the crates that can be aligned | DONE | `cargo tree --duplicates` holds one copy of reqwest and one of dirs, and section 12.1 records why each remaining duplicate is held by the window toolkit or the engine framework | `0bb14a3` | 14.3 | None |
| The dependencies that no code uses are gone | DONE | Seven of the nine are removed, and the two that were kept are used in one and nineteen places | `0bb14a3` | 14.3 | None |
| The gate passes on the security work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1076 tests and 2 ignored, the release build succeeded, the smoke test 44 of 44, the crawler 21 screens with nothing wrong, the visual comparison 0% on all eight screens, and the secret scan clean with 12 rules | `0bb14a3` | 14.3 | Repeat at each commit |
| The audit document is written | OPEN | `docs/FINAL_SECURITY_AUDIT.md` does not exist yet | none | 14.3 | Next |

---

## 31. The security audit, the eighth batch and the audit document, 2026-11-22

The eighth batch closes the findings that were still open, and the audit
document records the outcome of all sixty-three findings from the three
reviews.

The only path that runs an MCP tool had no approval gate in it. The check
lived in the Rig dispatch hook, in the caller, and the tool path skipped it,
so the first tool call would have run without asking. The gate now sits
inside the tool-running path, before the turn is claimed, and a call with no
gate connected is refused rather than run. The capability a tool is judged by
comes from the permissions the server declares, the strongest one wins, and a
capability that reaches outside the workspace always asks.

A marker file inside the profile caused the whole profile to be deleted on the
next launch. The marker now sits beside the profile, it has to name the
profile that is about to be removed, and a marker that names another profile
removes nothing.

A truncated skill set was passed to the model without notice, and the preamble
now says how many skills were left out and why. The bundled skills carried no
review marker and were never updated; they say that they were reviewed now,
and a copy the person has not touched is refreshed when the embedded copy
changes.

`docs/FINAL_SECURITY_AUDIT.md` holds every finding with their severity and
their outcome. The eighth batch left forty-five of them fixed and tested,
three mitigated with evidence, fourteen accepted with the reason written down,
and one blocked. No Critical finding is open and no High finding is open. The
cleanup that came before the release found one more finding, which section 32
records.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| A tool cannot run without the person answering | DONE | The gate sits inside the tool-running path, and a call with no gate connected is refused | `2d0716e` | 14.3 | None |
| A server's declared permissions decide what is asked | DONE | The strongest permission wins, and a capability that reaches outside the workspace always asks | `2d0716e` | 14.3 | None |
| A marker cannot delete a profile it does not name | DONE | The marker sits beside the profile and has to name it | `2d0716e` | 14.3 | None |
| The model is told when the skill list was cut short | DONE | The preamble says how many skills were left out and why | `2d0716e` | 14.3 | None |
| The bundled skills are reviewed and can be updated | DONE | They carry the review marker, and an untouched copy is refreshed while a changed copy is left alone | `2d0716e` | 14.3 | None |
| The skill permission rule lives in one place | DONE | The rule is in the MCP crate and both engines use it | `2d0716e` | 14.3 | None |
| Every finding is classified | DONE | `docs/FINAL_SECURITY_AUDIT.md` holds every finding with its severity and its outcome | `2d0716e` | 14.3 | None |
| No Critical or High finding is open | DONE | The document records none, and the one finding that was open, a Medium, was closed by the release work in section 33 | `2d0716e` | 14.3 | None |
| The gate passes on the security work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with 1089 tests and 2 ignored, the release build succeeded, the smoke test 44 of 44, the crawler walked 21 screens and found nothing wrong, the visual comparison 0% on all eight screens, `cargo audit` reports no advisory against the build, the bill of materials matches the lock file, and the secret scan is clean with 12 rules | `2d0716e` | 14.3 | Repeat at each commit |

## 32. The credential store the test suite left behind, 2026-11-22

The machine was being cleaned up for the release and the Windows credential
manager turned out to hold three hundred and thirty-two entries whose names
all began with `XELOXY-test-`. Every one of them was left by a test run. The
tests write to the real credential manager, because that is the only way to
test the real thing, and they never removed what they wrote.

A test vault now removes every credential it created when the last copy of it
is dropped. The vault keeps the list of names it wrote, so the cleanup does
not depend on the test remembering to call anything, and it happens when the
test finishes rather than at some later point. Every test that touches the
real store uses it: the six helpers in the interface crate, the engine
supervisor tests, the connector token tests and the migration import test.
The security crate offers it through its test support module.

The three hundred and thirty-two entries the old harness had left on this
machine were removed, and the one entry the engine tests had left under a
fixed name was removed as well. The five entries that belong to the person,
the connector tokens and the sidecar password, were left alone.

The finding is recorded as D1 in the audit document, so the register now holds
sixty-seven findings, fifty of them fixed and tested.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The test suite leaves nothing in the credential store | DONE | A test vault removes what it wrote when the last copy of it is dropped, and every test that touches the real store uses it | `d6d906f` | 14.3 | None |
| The entries already on the machine are gone | DONE | Three hundred and thirty-two stale test entries were removed, and the five entries that belong to the person were left alone | `d6d906f` | 14.3 | None |
| The register is complete | DONE | The finding is D1 in the audit document, and the totals say sixty-seven findings and fifty fixed and tested | `d6d906f` | 14.3 | None |
| The gate passes on the work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with every test passing, and the count of test entries in the credential manager was the same before and after the suite ran | `d6d906f` | 14.3 | Repeat at each commit |

## 33. The release engine and the installer, 2026-11-23

The last open finding in the audit was a Medium, and it was the one the
release notes had to carry. The engine binary was taken from `PATH` and
executed before it was validated, so a folder the person can write to could
hold the program that was run. It could not be closed inside the repository,
because the binary that would be preferred was not ours.

Stage D closed it by making the release carry its own OpenCode V2 build. The
engine sits at `engine/opencode2.exe` beside the program. The installer
writes the path of the binary it shipped into the profile configuration, and
the resolver in `crates/xeloxy-engine/src/config.rs` looks at an explicit
path first, ahead of `PATH`. The order is the explicit path,
`XELOXY_OPENCODE_BIN`, the engine beside the program, `opencode2.exe` on
`PATH`, `opencode2.cmd` on `PATH`, a sidecar a desktop application installed
under its own program folder, and the engine such an application installed
as an npm package. The last two are found by shape rather than by the name of
any one application, and `XELOXY_OPENCODE_BIN` is the override for anything
they do not cover. The installer refuses a package whose engine is not
an OpenCode V2 build, so a release cannot be put together with the wrong
engine in it.

The installer is a window a person can double-click. It asks for the folder
to install into and the folder to keep the profile in, shows what it found
and what it is about to do, and reports each of the nine stages as it goes.
It can be run from the folder it installs into, which is what a person does
when they download it again and run it in place.

Three faults were found while the release was being put together.

A provider key written by another tool could not be read. The key in the
Windows credential manager had been written by `cmdkey`, which stores the
value as UTF-16LE. The vault read the blob as UTF-8, which accepts the NUL
bytes, so the key reached the child process with NUL bytes in it and the
engine refused to start. The vault now reads a UTF-16LE blob as the text it
holds, and the engine refuses a value that holds a NUL byte instead of
failing the whole start.

Closing the window left the program and the engine running. The tray icon
keeps the event loop alive, so closing the window did not end the program,
and the engine child was left behind. The desktop shell now stops the engine
before it exits, and the tray's quit entry does the same.

The installer could not replace itself. Windows will not let a running
program be overwritten, so an upgrade run from the folder it installs into
failed. The old file is now renamed beside the new one, which Windows does
allow, and a second copy of the installer removes it once the first has gone.
The same arrangement lets the uninstaller remove itself.

The dependency check had one more thing wrong. It looked for the engine on
`PATH` only, so on a machine with no OpenCode V2 build on `PATH` it reported
the engine as missing and answered with the exit code that says the machine
is not ready, even though the package carried the engine that would be
installed. The check now looks for the engine beside the installer first.

The release gate was an install into an isolated folder on the E: drive with
a temporary profile, and the whole path was walked: the install, the first
launch and the setup of the profile, the engine reaching `model_ready` with
the shipped binary, the smoke test, a real answer from the Rig engine, the
upgrade, the uninstall, and the profile surviving the uninstall.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| The release carries its own engine | DONE | The engine sits at `engine/opencode2.exe` beside the program, the installer names it in the profile configuration, and the resolver looks at an explicit path first | `b807b4b` | 14.3 | None |
| The installer is a window a person can double-click | DONE | The window asks for the install folder and the profile folder, reports the nine stages, and can be run from the folder it installs into | `b807b4b` | 14.3 | None |
| A credential written by another tool can be read | DONE | The vault reads a UTF-16LE blob as the text it holds, and the engine refuses a value with a NUL byte rather than failing the whole start | `b807b4b` | 14.3 | None |
| Closing the window ends the program and the engine | DONE | The close request stops the engine before the program exits, and the tray's quit entry does the same | `b807b4b` | 14.3 | None |
| The installer can replace itself | DONE | The old file is renamed beside the new one and a second copy of the installer removes it once the first has gone | `b807b4b` | 14.3 | None |
| The uninstall removes the program and keeps the profile | DONE | The program files go, the profile stays unless it is asked for, and the installer removes itself | `b807b4b` | 14.3 | None |
| The dependency check reports the engine the release carries | DONE | The check looks for the engine beside the installer first, so a machine with nothing on `PATH` is still reported as ready when the package carries the engine | `b807b4b` | 14.3 | None |
| The register is complete | DONE | The last finding is closed, and the totals say sixty-seven findings, fifty fixed and tested and none blocked | `b807b4b` | 14.3 | None |
| The gate passes on the work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with eleven hundred and fifteen tests passing and none failing, the release build clean, the bill of materials regenerated and checked against the lock file, and the secret scan clean | `b807b4b` | 14.3 | Repeat at each commit |

## 34. The final release gate, 2026-11-23

The release was installed and run for real, and the gate found one more
fault. The supervisor watches the engine and restarts it when it dies
unexpectedly, and it waits out a backoff delay before it does. A stop that
landed during that delay was undone: the loop woke up, started a fresh
engine, and the app exited with that child still running and the provider
keys in its environment. The first close test passed because the engine was
healthy at the time. The fault only showed up when the engine had died and
the loop was waiting out its backoff, which is what the screen crawler
caused when it walked the settings pages.

A stopped supervisor now stays stopped. The flag goes up before the stop
takes the lifecycle lock, a start refuses to run once it is set, and the
watch loop gives up rather than waiting out its backoff and starting again.

The NVIDIA provider key was rotated. The credential manager entry was
compared with the new key file by hash and the two match. The production
engine reached `model_ready` with the rotated key, and a real question was
answered through the Rig engine in six hundred and nineteen milliseconds.
The value is not recorded here or anywhere in the repository.

A new dependency advisory appeared while the gate was running:
RUSTSEC-2026-0594 in `cookie` 0.18.2, which is pulled in by Tauri and Wry.
The fixed release 0.18.3 is inside the same version range, so the lock file
was moved to it. The bill of materials and both notice files were
regenerated from the new lock file and checked.

| Requirement | Status | Evidence | Commit | Owner | Next action |
|---|---|---|---|---|---|
| A stopped supervisor stays stopped | DONE | The flag goes up before the stop takes the lifecycle lock, a start refuses to run once it is set, and the watch loop gives up instead of starting a new engine | `96325ac` | 14.3 | None |
| The rotated NVIDIA key works | DONE | The credential manager entry matches the new key file by hash, the engine reaches `model_ready`, and a real answer comes back through the Rig engine | `96325ac` | 14.3 | None |
| The screen crawler walks the app | DONE | Twenty screens crawled with a configured profile and nothing wrong found | `96325ac` | 14.3 | None |
| The visual comparison matches the baseline | DONE | Eight screens compared and every one within tolerance, with no difference at all | `96325ac` | 14.3 | None |
| The dependency audit is clean | DONE | `cargo audit` reports no vulnerability against the build, with eight warnings that were already accepted | `96325ac` | 14.3 | Repeat at each commit |
| The new advisory is closed | DONE | The lock file moved from `cookie` 0.18.2 to 0.18.3, and the bill of materials and both notices were regenerated and checked | `96325ac` | 14.3 | None |
| An ordinary install opens no debug port | DONE | The installed program launched with no development arguments and nothing listened on port 9222 | `96325ac` | 14.3 | None |
| The register is complete | DONE | The totals say sixty-eight findings, fifty-one fixed and tested and none blocked | `96325ac` | 14.3 | None |
| The final reports exist | DONE | The four reports the directive asks for were written and the release status was brought up to date | `96325ac` | 14.3 | None |
| The gate passes on the work | DONE | fmt clean, clippy clean with `-D warnings`, the workspace suite passed with eleven hundred and seventeen tests passing and none failing, the release build clean, the bill of materials checked, the secret scan clean, and all four release checksums verified | `96325ac` | 14.3 | Repeat at each commit |

# XELOXY backend gap map

This is the route-by-route audit required by V2-E1. It lists every route the
UI server exposes, the interface that uses it and the six things the directive
asks about: the request, the response, the persistence, the error handling,
the permission enforcement and the engine compatibility. The gaps are then
collected in a register with the item in the master to-do that closes each
one.

The audit was taken from `crates/xeloxy-ui/src/lib.rs` (the route table), the
`api()` and `call()` sites under `crates/xeloxy-ui/src/assets/modules`, and a
walk of the running app. A route with no caller in `modules` is marked as such;
a callback route can be called by an external application and is marked as an
inbound callback rather than a gap.

Statuses: WIRED means the interface calls the route and shows the result.
INTERNAL means the route is used by the app or an external callback, not by a
control. UNUSED means no caller was found. STUB means a control exists but
does not reach a route.

## 1. Status, engines and telemetry

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/status | loader, app | none | status payload | no | 200 | none | both | WIRED |
| GET /api/hal | loader | none | hardware profile | cached | 200 | none | n/a | WIRED |
| GET /api/events | app events | SSE | event stream | no | stream | none | both | WIRED |
| GET /api/engines | loader | none | engine list | no | 200 | none | both | WIRED |
| POST /api/engines/update-mode | none | mode | saved mode | config | 400 | none | both | UNUSED |
| GET /api/breakers | loader | none | breaker list | no | 200 | none | both | WIRED |
| POST /api/breakers/reset | none | id | reset | no | 200 | none | both | UNUSED |
| GET /api/usage | loader | none | usage summary | ledger | 200 | none | both | WIRED |
| POST /api/usage/budgets | none | budget | saved | ledger | 200 | none | both | UNUSED |
| POST /api/usage/budgets/delete | none | id | removed | ledger | 200 | none | both | UNUSED |
| POST /api/usage/reset | none | none | reset | ledger | 200 | none | both | UNUSED |

## 2. Providers, models and routing

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/providers | loader | none | providers, models | no | 200 | none | both | WIRED |
| POST /api/providers/connect | actions | id, key | provider | vault | 400 | vault | both | WIRED |
| POST /api/providers/disconnect | actions | id | ok | vault | 400 | vault | both | WIRED |
| POST /api/providers/discover | none | id | discovered | registry | 200 | none | both | UNUSED |
| GET /api/models | loader | none | models, routing, effort | config | 200 | none | both | WIRED |
| POST /api/models/select | actions | model, effort | saved choice | config | 400 | none | both | WIRED |
| POST /api/engine/select | actions | engine | saved choice | config | 400 | none | both | WIRED |
| GET /api/local/models | loader | id | local models | no | 404 | none | both | WIRED |

## 3. Sessions, workspaces and chat

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/sessions | loader | none | sessions, workspaces | store | 200 | none | both | WIRED |
| POST /api/sessions | probes | title, workspace | session | store | 400 | none | both | WIRED |
| GET /api/sessions/{id} | actions | id | session, messages | store | 404 | none | both | WIRED |
| PATCH /api/sessions/{id} | actions | id, title, pinned, draft, workspace | session | store | 400 | none | both | WIRED |
| DELETE /api/sessions/{id} | actions | id | ok | store | 200 | none | both | WIRED |
| POST /api/sessions/{id}/messages | none | id, role, content | ok | store | 404 | none | both | UNUSED |
| POST /api/workspaces | actions | path | ok | settings | 400 | folder | both | WIRED |
| GET /api/workspace/tree | none | path | tree | no | 404 | folder | both | UNUSED |
| GET /api/workspace/file | none | path | file | no | 404 | folder | both | UNUSED |
| POST /api/workspace/pick-folder | actions | none | path | no | 400 | native | both | WIRED |
| POST /api/workspace/reveal | actions | folder | ok | no | 400 | folder | both | WIRED |
| POST /api/chat | actions | message, selection | reply | store | 400/502 | approval | both | WIRED |
| POST /api/chat/cancel | actions | conversation | cancelled | no | 200 | none | both | WIRED |

## 4. Board

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/board | loader | none | columns, cards | store | 200 | none | both | WIRED |
| POST /api/board/cards | actions | title, column | card | store | 400 | none | both | WIRED |
| POST /api/board/cards/update | actions | id, fields | card | store | 400 | none | both | WIRED |
| POST /api/board/cards/remove | actions | id | ok | store | 200 | none | both | WIRED |
| GET /api/board/cards/{id} | actions | id | detail | store | 404 | none | both | WIRED |
| GET /api/board/cards/{id}/history | actions | id | history | store | 404 | none | both | WIRED |
| POST /api/board/comments | actions | card, body | comment | store | 400 | none | both | WIRED |
| POST /api/board/comments/remove | none | id | ok | store | 200 | none | both | UNUSED |
| POST /api/board/dependencies | actions | card, depends_on | card | store | 400 | none | both | WIRED |
| POST /api/board/columns | actions | title | column | store | 400 | none | both | WIRED |
| POST /api/board/columns/rename | actions | id, title | column | store | 400 | none | both | WIRED |
| POST /api/board/columns/remove | actions | id | ok | store | 200 | none | both | WIRED |

## 5. Automations and Kiri

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/automations | loader | none | automations, runs | store | 200 | none | both | WIRED |
| POST /api/automations | actions | name, prompt, schedule | automation | store | 400 | none | both | WIRED |
| POST /api/automations/update | actions | id, fields | automation | store | 400 | none | both | WIRED |
| POST /api/automations/remove | actions | id | ok | store | 200 | none | both | WIRED |
| POST /api/automations/run | actions | id | run | store | 502 | approval | both | WIRED |
| GET /api/integrations/kiri | loader | none | state, evidence | no | 200 | none | n/a | WIRED |

## 6. Skills and migration

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/skills | loader | none | skills | discovery | 200 | none | both | WIRED |
| GET /api/migration/sources | none | none | sources | no | 200 | none | n/a | UNUSED |
| POST /api/migration/plan | none | source | plan | no | 400 | folder | n/a | UNUSED |
| POST /api/migration/apply | none | plan | result | store | 400 | folder | n/a | UNUSED |

## 7. Voice, vision and hardware

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/voices | loader | none | voices, brain | config | 200 | none | both | WIRED |
| POST /api/voice/brain | actions | model | saved | config | 400 | none | both | WIRED |
| POST /api/voice/speak | actions | text | audio, visemes | no | 400 | none | both | WIRED |
| POST /api/voice/transcribe | actions | pcm, rate | text | no | 400 | mic | both | WIRED |
| GET /api/vision/models | none | none | models | no | 200 | none | both | UNUSED |
| GET /api/vision/destination | none | none | destination | no | 200 | none | both | UNUSED |
| POST /api/vision/analyze | none | images | analysis | no | 400 | camera | both | UNUSED |
| POST /api/vision/devices | none | none | devices | no | 200 | camera | both | UNUSED |
| POST /api/vision/frame | none | frame | result | no | 400 | camera | both | UNUSED |
| GET /api/vision/capture | none | none | status | no | 200 | camera | both | UNUSED |
| POST /api/vision/capture | none | action | status | no | 400 | camera | both | UNUSED |
| GET /api/hardware | none | none | gate status | no | 200 | none | n/a | UNUSED |
| POST /api/hardware/camera | none | allowed | gate | no | 400 | camera | n/a | UNUSED |
| POST /api/hardware/microphone | actions | allowed | gate | no | 400 | mic | n/a | WIRED |

## 8. MCP and connectors

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/connectors | loader | none | connectors | no | 200 | none | n/a | WIRED |
| GET /api/mcp/servers | loader | none | servers | registry | 200 | none | both | WIRED |
| POST /api/mcp/servers | actions | config, confirm_command | server | registry | 400 | vault | both | WIRED |
| POST /api/mcp/servers/update | actions | config | server | registry | 400 | vault | both | WIRED |
| POST /api/mcp/servers/remove | actions | id | ok | registry | 200 | vault | both | WIRED |
| POST /api/mcp/servers/test | actions | id, confirm_command | status | no | 400 | none | both | WIRED |
| POST /api/mcp/servers/allow-address | none | id, address | ok | registry | 400 | none | both | UNUSED |
| POST /api/mcp/servers/credentials | none | id, key | ok | vault | 400 | vault | both | UNUSED |
| POST /api/mcp/servers/credentials/remove | none | id | ok | vault | 200 | vault | both | UNUSED |
| POST /api/mcp/servers/{id}/oauth/start | none | id | flow | memory | 400 | none | both | INTERNAL |
| POST /api/mcp/servers/{id}/oauth/signin | actions | id, code | ok | vault | 400 | vault | both | WIRED |
| GET /api/mcp/oauth/callback | external | code | redirect | vault | 400 | none | both | INTERNAL |
| GET /api/mcp/permissions | loader | none | permissions | no | 200 | none | both | WIRED |
| Slack scopes/configure/authorize/callback/disconnect/channels/message | loader, actions | varies | varies | registry | varies | vault | n/a | WIRED |

## 9. Settings, profile, approvals, memory

| Route | UI | Request | Response | Persist | Errors | Perms | Engine | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GET /api/settings | loader | none | settings | settings | 200 | none | both | WIRED |
| POST /api/settings | actions | fields | settings | settings | 400 | none | both | WIRED |
| POST /api/settings/workspaces | none | folder | ok | settings | 400 | folder | both | UNUSED |
| POST /api/settings/workspaces/rename | actions | id, name | ok | settings | 400 | none | both | WIRED |
| POST /api/settings/workspaces/remove | actions | id | ok | settings | 400 | none | both | WIRED |
| GET /api/profile | gate, loader | none | profile | profile | 200 | none | n/a | WIRED |
| POST /api/profile | gate | name, password | profile | profile | 400 | none | n/a | WIRED |
| POST /api/profile/signin | gate | password | ok | profile | 401 | none | n/a | WIRED |
| POST /api/profile/password | none | password | ok | profile | 400 | none | n/a | UNUSED |
| GET /api/approvals | loader | none | pending | store | 200 | none | both | WIRED |
| POST /api/approvals/{id} | none | allowed | answer | store | 404 | approval | both | UNUSED |
| POST /api/approvals/{id}/dismiss | none | id | ok | store | 200 | approval | both | UNUSED |
| GET /api/approvals/grants | loader | none | grants | store | 200 | none | both | WIRED |
| POST /api/approvals/revoke | actions | capability | ok | store | 400 | none | both | WIRED |
| GET /api/memory | none | query | results | memory | 200 | none | both | UNUSED |
| GET /api/memory/status | loader | none | status | memory | 200 | none | both | WIRED |
| POST /api/memory/forget | none | id | ok | memory | 200 | none | both | UNUSED |
| POST /api/memory/prune | none | none | ok | memory | 200 | none | both | UNUSED |
| POST /api/memory/backup | none | none | ok | memory | 200 | none | both | UNUSED |
| POST /api/memory/restore | none | none | ok | memory | 200 | none | both | UNUSED |
| POST /api/memory/export | none | none | data | memory | 200 | none | both | UNUSED |
| POST /api/memory/reindex | none | none | ok | memory | 200 | none | both | UNUSED |
| GET /api/reminders | loader | none | reminders | settings | 200 | none | both | WIRED |
| POST /api/reminders | none | text, due, kind | reminder | settings | 400 | none | both | WIRED |
| POST /api/reminders/{id}/dismiss | actions | id | ok | settings | 404 | none | both | WIRED |
| POST /api/reminders/{id}/snooze | actions | id | ok | settings | 404 | none | both | WIRED |
| POST /api/reminders/test | actions | none | ok | settings | 200 | none | both | WIRED |
| GET /api/cache | loader | none | cache | no | 200 | none | both | WIRED |
| POST /api/cache/repair | actions | none | job | no | 202, 409 | none | both | WIRED |
| POST /api/cache/reset | actions | none | job | no | 202, 409 | none | both | WIRED |
| POST /api/cache/cancel | actions | none | job | no | 404 | none | both | WIRED |

## 10. The gap register

| ID | Gap | What the interface does now | Backend | Severity | Master item | Status |
| --- | --- | --- | --- | --- | --- | --- |
| GAP-01 | "Show model reasoning" preference | Draws `toggle("reason")`; `tg` toasts "This setting is not saved yet" | No setting field | High | V2-A5 | CLOSED |
| GAP-02 | The other unsaved toggles | `compact`, `hidebar`, `menubar`, `dev`, `lock`, `kiri`, `kiriShell`, `kiriMcp`, `skkiri`, `skauto`, `skshow`, `sktrust`, `chk`, `dl` all toast | No setting fields | Medium | V2-A4 | CLOSED |
| GAP-03 | Approval cards | The dashboard shows a count; no control answers a pending request | Routes exist, no caller | High | V2-A4 | CLOSED |
| GAP-04 | Camera controls | The camera modal and capture routes have no caller; the composer attach button is a tooltip | Routes exist, no caller | High | V2-A6 | CLOSED |
| GAP-05 | Windows notifications and reminders | The due and kind fields are live, the test reminder fires, the alarm box and the Windows toast appear, and a reminder can be snoozed or dismissed | Reminder routes and a watcher exist | Medium | D-12 | CLOSED |
| GAP-06 | Skill folder import | "Import from a folder…" toasts "not available yet" | Migration routes exist, no caller | Medium | V2-B/C | CLOSED |
| GAP-07 | Skill edit | "Edit" is a tooltip | No route | Low | V2-B6 | CLOSED |
| GAP-08 | Search sessions | The sidebar search is a tooltip | No route | Low | V2-A4 | CLOSED |
| GAP-09 | Log out | The account menu item is a tooltip | No route | Low | V2-A4 | CLOSED |
| GAP-10 | Profile actions | The Account screen renames the profile, sets and changes the password, locks it now or after a time, switches to another profile, exports it to a zip file and leaves a removal for the next start | Profile routes, a store-only zip writer and a restart hook exist | Medium | V2-A4 | CLOSED |
| GAP-11 | Update controls | The Updates screen shows the real app and engine versions, the update mode is saved through the backend, and the check, download and roll back controls are disabled with the reason that the updater is built with the installer | Engine update-mode route exists and has a caller | Medium | V2-A4 | CLOSED |
| GAP-12 | Cache repair and reset | The Advanced screen reads the cache, the repair surface opens, a repair rebuilds the memory index and a reset clears the derived cache | Cache routes and a background job exist | Low | V2-A4 | CLOSED |
| GAP-13 | Model shortcuts | The Keyboard shortcuts screen assigns a key to a model, shows the keys that are set and switches the model when the key is pressed | The settings store holds the map and the backend validates it | Low | V2-A4 | CLOSED |
| GAP-14 | Authorized folders add | "+ Add folder" is a tooltip | Workspace routes exist, no caller | Medium | V2-F3 | CLOSED |
| GAP-15 | Memory, usage, breakers, HAL | The Advanced screen reads all four and can read them again on demand | Routes exist, no caller | Low | V2-A4 | CLOSED |
| GAP-16 | Board history and comment remove | The card sheet shows the card's history | Routes exist, no caller | Low | V2-A4 | CLOSED |
| GAP-17 | Slack connector routes | The Integrations screen sets the application up, opens the sign-in and lists the channels | Routes exist, no caller | Low | V2-A4 | CLOSED |
| GAP-18 | Migration screen | No interface opens the migration routes | Routes exist, no caller | High | V2-C | CLOSED |
| GAP-19 | Silent speech | The Speak button plays the speech the backend made | The decoder read the samples without writing them, so every buffer was silent | High | V2-A6 | CLOSED |
| GAP-20 | Slow local speech to text | The voice input answers in about a second once the model is loaded | The command line tool loaded its model on every request | High | V2-A6 | CLOSED |
| GAP-21 | The reason a chat failed | The transcript says why the request failed, not only that it did | The backend reason was swallowed and replaced with a fixed sentence | High | V2-A4 | CLOSED |

## 11. What is already honest

The following are not gaps: the Kiri state comes from a real route; the board
checklist and comments persist and are read back; automations run through the
real engine; the model, engine and effort are kept per chat; the composer
clears after a send; the voice brain is saved; the local model list is read
from the runtime; the MCP details and permissions editor are wired. Controls
that are disabled with a reason (the update download, the Kiri toggle when
absent) are honest and are not counted as gaps.

A reminder is a local note, not a request to a model, so it fires whether or
not the engine is running. The Windows notification is shown by the desktop
shell while the app is running; a reminder that comes due after the app has
been closed is fired when the app opens again. No background service and no
startup entry is created, because that needs the person's approval first.

The toast carries XELOXY's own identity, not another program's. The desktop
shell sets the application id `com.xeloxy.desktop` on the process at startup,
registers it for the current user with the XELOXY name and the executable's
icon, and passes it on every notification. The notification area carries the
XELOXY cube, with a menu to open the window or quit. The toast's small logo is
not drawn for an application that is not installed; the name is what the
person reads and it is correct.

The cache holds derived data only. It sits beside the profile, never inside
it, and the backend refuses to touch it when the two overlap. The window's
own folder is in use while the app runs, so a reset writes a marker and the
desktop shell clears that folder the next time XELOXY starts. The profile,
the conversations and the files are never part of a repair or a reset.

A model shortcut is a key from Ctrl+1 to Ctrl+9 that switches to one model.
The map is kept in the settings, so it is saved and read back with the rest of
the preferences. The backend checks the key, refuses a key that is already
taken and refuses an empty model, so a bad map never reaches the profile. A
shortcut for a model that is no longer connected is kept, because the model
may come back; the screen counts only the models it knows about.

The speech the backend makes is played by the page, so the decoder in the
page has to fill the audio buffer with the samples it read. Reading them
without writing them leaves a buffer of zeros, and the button then does
nothing without saying so. The smoke test watches the buffer the page builds,
so a silent one is caught before it ships.

The local speech to text keeps its model in a worker process, so the model is
loaded once and not on every request. The worker answers one piece of work at
a time over a line protocol, and the command line tool is the fallback when
the worker cannot run on the machine.

A failed request says why it failed. The backend gives the reason, and the
transcript carries it, so the person can act on it instead of guessing.

The interface's sizes are tokens rather than values picked per element, and
they are measured on the running app rather than read off the stylesheet. The
type scale has no step above 700, the control heights are 28, 32 and 40
pixels, and the fields are 32, so a control is the same size wherever it
appears. The responsive check is a gate, not a claim: it puts the app through
seven window sizes and three display scalings and fails if the page scrolls
sideways, if a control is smaller than the 24 pixel minimum target size, if a
word is cut off, or if the walk did not reach the screen it meant to measure.
The previous visual baseline was kept when the pixels moved on purpose, and
the new state was captured into a new baseline, so the difference is recorded
rather than concealed.


## 12. The security findings register

Three read-only reviews were run against the repository on 2026-11-22. Their
reports are kept outside the repository, in `E:\XeloxyGameFactory\reports\`,
so the findings can be read in full without being mistaken for work that is
already done. The register below records the outcome of each finding that has
been worked on. The audit document, `docs/FINAL_SECURITY_AUDIT.md`, holds all
sixty-seven findings with their severity and their outcome.

| Finding | Severity | What it was | What was done | Outcome |
| --- | --- | --- | --- | --- |
| A1 (WebView) | High | The MCP sign-in page put the server's own words into the page without escaping them, so a script in an error message could run in the person's browser | The title and the message are escaped and the page carries its own content security policy | Fixed and tested |
| A2 (WebView) | Medium | The `Origin` header was compared with the `Host` header by prefix, so a lookalike origin was accepted | The comparison is exact and understands a bracketed IPv6 host | Fixed and tested |
| A3 (WebView) | Medium | The write routes that carry no body were reachable from another site | The exact origin check closes the path, because a browser sends an origin header on every cross-site post, and the page carries a content security policy and the other security headers. The routes still take no body, so a process running as the same user can call them, which is inside the accepted boundary | Mitigated with evidence |
| A5 (WebView) | Medium | Removing the profile password asked for nothing | It asks for the current password and answers 401 when it is wrong | Fixed and tested |
| AUD-02 | Medium | The skill creator wrote the name and the description into the frontmatter as raw text, so a name with a newline in it could add a key of its own | The values are written as quoted YAML scalars | Fixed and tested |
| AUD-06 | Medium | The toast and the error line on the sign-in and setup screens put text into the page unescaped | Both go through the escape helper the rest of the page uses | Fixed and tested |
| A1 (skills) | High | The permission manifest of a skill and its `review:` marker were parsed and then ignored | A skill has to be switched on, reviewed or approved, in scope, and free of a refused permission | Fixed and tested |
| A2 (skills) | High | The same, for the permissions a skill declares | The same rule decides it | Fixed and tested |
| A3 (skills) | High | A skill body went into the system prompt as if it were the system's own words | It goes in as reference material inside an untrusted block | Fixed and tested |
| AUD-01 | Medium | The approval poller watched only the profile root, so a request raised in a workspace was never seen | It watches every configured workspace, and the chat request carries the workspace | Fixed and tested |
| B1 | High | A local MCP server was started as an arbitrary command on this computer with no confirmation and no record | The command is confirmed first, the server has to declare the shell permission, the registry refuses a local server that does not, and the command is audited | Fixed and tested |
| B2 | High | The network policy was checked against the address as it was typed, so a name that resolved to a private address passed | The name is resolved first, and the check runs on add, on start, on probe and on every request | Fixed and tested |
| B3 | Medium | The HTTP transport did not re-check the policy when it sent a request | It re-checks on every request | Fixed and tested |
| B4 | Medium | An OAuth server could point the sign-in at another site through its own metadata | The endpoints have to share the origin of the issuer | Fixed and tested |
| B5 | Medium | The proof key of a sign-in stayed in memory for good | A sign-in is forgotten after ten minutes | Fixed and tested |
| B6 | High | The Slack callback never checked the proof it handed out | It does now, and a callback without the right proof is refused | Fixed and tested |
| B7 | Medium | The token and the OAuth client details stayed in the vault after a server was removed | They are taken with it | Fixed and tested |
| B8 | Medium | A tool description could tell the model to ignore what it was told | A tool whose description or input schema tries that is refused | Fixed and tested |
| B9 | Low | Nothing was written down when a server was added, removed, started, stopped or signed in | All of it is in the audit log, with the server id and the transport | Fixed and tested |
| B10 | Informational | An action the approval bridge does not recognise falls back to the connector capability, which still asks | The path already fails closed; a test now says so | Accepted with documented reasoning |
| B11 | Low | The sidecar is not given XELOXY's MCP servers, so the tool set differs between the two engine paths | Not a vulnerability but a parity gap; it is recorded in the audit document and left for the release review | Accepted with documented reasoning |
| AUD-10 | Medium | The temporary files in the voice and window code have predictable names | The names are drawn from the random source instead of the clock and a counter | Fixed and tested |
| AUD-11 | Medium | The profile password is generated with a non-cryptographic generator | The password is drawn from the operating system's random source, and the generator answers with an error rather than fall back | Fixed and tested |
| AUD-12 | Medium | The sidecar configuration has no rule for the MCP tool actions, so a sidecar that can reach an MCP server has no prompt for it | The configuration asks before an MCP tool runs, and the one built-in action that is not an MCP tool keeps the answer it had | Fixed and tested |
| AUD-03 | Medium | The only path that runs an MCP tool had no approval gate in it, so the first tool call would have run without asking | The gate sits inside the tool-running path, before the turn is claimed, and a call with no gate connected is refused rather than run | Fixed and tested |
| AUD-04 | Low | A server that declared the filesystem permission mapped to a write capability that the default policy already allowed | The capability comes from the permissions the server declares, the strongest one wins, and a capability that reaches outside the workspace always asks | Fixed and tested |
| AUD-09 | Low | A marker file inside the profile caused the whole profile to be deleted on the next launch | The marker sits beside the profile, it has to name the profile that is about to be removed, and a marker that names another profile removes nothing | Fixed and tested |
| A6 (skills) | Low | A truncated skill set was passed to the model without notice | The preamble says how many skills were left out and why, so the model does not claim that no skill covers the task when one does | Fixed and tested |
| A8 (skills) | Low | The bundled skills carried no review marker and were never updated | Both say that they were reviewed, and a copy the person has not touched is refreshed when the embedded copy changes, while a copy the person has changed is left alone | Fixed and tested |
| C1 | Medium | No dependency advisory scan is available; `cargo audit` is not installed | The scan is installed and run against the lock file. It found one real advisory, a stack overflow in the URL crate on a nested `blob:` address, and the crate was moved to the fixed release. The scan now reports no advisory against the build | Fixed and tested |
| C2 | Medium | The bill of materials and both notice files were written by hand and had fallen behind the lock file, and twelve crates that ship in the desktop build were missing from them | A generator reads the resolved graph and writes the bill of materials and both notice files, and it stops when the numbers do not agree. A check mode says whether the files still match the lock file | Fixed and tested |
| C3 | Low | Two majors of several crates sat in the graph, and the two reqwest majors meant two TLS stacks in one binary | The versions that can be aligned are aligned: reqwest is on 0.13 and dirs on 7, so one TLS stack and one copy of each remain. The rest are held by the window toolkit and the engine framework, and the reason is written down | Fixed and tested |
| C4 | High | The Kiri isolation switches are saved to the profile and read by nothing | The switches, the cards that described them and the per-server isolation box are gone, and the page says plainly that nothing runs inside a container in this build | Fixed and tested |
| C5 | Low | The skills screen offered an import from a folder that no code carried out | The button is gone | Fixed and tested |
| C6 | Low | Nine declared dependencies were named by no code | Seven are gone. The two that were kept were checked and are used: the engine crate logs through `tracing`, and the security crate uses `tempfile` in nineteen places, including the self dependency that switches on its test support | Fixed and tested |
| C7 | Informational | The advisory scan reports eight warnings: seven crates that are no longer maintained, and one unsound crate | Six of the seven and the unsound one are not in the Windows build. The seventh is the date library, which is used in fifty-five places and has no fixed release, so it is accepted with the reason written down | Accepted with documented reasoning |
| C8 | Low | The sidecar's output was written to the log as it came, so a key the sidecar printed would be written down in plain text | The output goes through the redactor, which knows the sidecar password and the provider keys | Fixed and tested |
| R1 | Medium | The first security batch made the development interface a debug-only thing, and that also turned off the sample data the visual comparison captures, so the comparison was measuring the person's own data against a baseline of sample data | The sample data has a switch of its own, separate from the development interface, and a release build shows it only when that switch is deliberately turned on | Fixed and tested |
| R2 | High | The URL crate ran out of stack when it read the origin of a nested `blob:` address, and the MCP sign-in reads the origin of an address the server gave it, so one address could end the application | The crate is on the fixed release, and a test reads the origin of an address with ten thousand nested `blob:` prefixes | Fixed and tested |
| D1 | Low | The test suite wrote to the machine-wide Windows credential manager and left every entry behind, so the person's credential store filled up with test entries that meant nothing | A test vault removes every credential it created when the last copy of it is dropped, so the cleanup happens when the test finishes. Every test that touches the real store uses it, and the three hundred and thirty-two entries the old harness had left on this machine were removed | Fixed and tested |
| B1 (sidecar) | Medium | The engine binary was taken from `PATH` and executed before it was validated, so a folder the person can write to could hold the program that was run | The release ships its own OpenCode V2 build beside the program, the installer writes the path of the binary it shipped into the profile configuration, and the resolver looks at an explicit path first, ahead of `PATH` | Fixed and tested |
| D2 | Medium | A provider key written by another tool could not be read, because the credential manager stores it as UTF-16LE and the vault read it as UTF-8, so the engine refused to start | The vault reads a UTF-16LE blob as the text it holds, and the engine refuses a value that holds a NUL byte instead of failing the whole start | Fixed and tested |
| D3 | Medium | Closing the window left the program running, because the tray icon keeps the event loop alive, and the engine child was left behind | The desktop shell stops the engine before it exits, and the tray's quit entry does the same | Fixed and tested |
| D4 | Medium | The installer could not be run from the folder it installs into, because Windows will not let a running program be overwritten | The old file is renamed beside the new one, which Windows does allow, and a second copy of the installer removes it once the first has gone | Fixed and tested |
| D5 | Medium | The engine watch loop could start a fresh engine after the app had already stopped the old one, so closing the window could leave a child behind with the provider keys in its environment | A stopped supervisor stays stopped. The flag goes up before the stop takes the lifecycle lock, a start refuses to run once it is set, and the watch loop gives up instead of waiting out its backoff and starting again | Fixed and tested |

### 12.1 The dependency graph after the seventh batch

The advisory scan is `cargo audit` against the lock file. It reports no
advisory against the build. The eight warnings it does report are seven crates
that are no longer maintained and one unsound crate. Six of the seven and the
unsound one are not in the Windows build at all: `cargo tree` for the Windows
target does not hold `chrono-tz`, `humantime`, `number_prefix`, `paste`,
`proc-macro-error`, `unsafe-libyaml`, `glib` or `zbus`. The seventh is
`chrono`, which is used in fifty-five places across twenty-four files and has
no fixed release, so it is accepted with the reason written down rather than
left as an open finding.

The duplicate versions were looked at one by one. Two were aligned:

| Crate | Before | After | Why |
| --- | --- | --- | --- |
| reqwest | 0.12.28 and 0.13.5 | 0.13.5 | The 0.12 line was ours and the 0.13 line came from the engine framework. Moving ours to 0.13 leaves one HTTP stack and one TLS stack in the binary. The 0.13 release moved the query and form builders behind features of their own, so those two features were named |
| dirs | 6.0.0 and 7.0.0 | 7.0.0 | The 6 line was ours and the 7 line came from the window toolkit. The five calls the workspace makes are the same in both |

The rest cannot be aligned without moving the window toolkit or the engine
framework, which is a larger change than the finding asks for:

| Crate | Versions | Held by |
| --- | --- | --- |
| base64 | 0.22.1 and 0.23.1 | The 0.22 line is ours and the engine framework's; the 0.23 line comes from the HTTP stack |
| getrandom | 0.3.4 and 0.4.3 | The 0.3 line is ours and the window toolkit's; the 0.4 line comes from the temporary file crate and the identifier crate |
| hashbrown, indexmap | 0.12.3 and 0.17.1, 1.9.3 and 2.14.2 | The older pair comes from the schema crate the window toolkit uses |
| schemars | 0.8.22 and 1.2.3 | The 0.8 line comes from the window toolkit and the 1.2 line from the engine framework |
| syn | 2.0.119 and 3.0.9 | The 2 line is used by the window toolkit and the engine framework; the 3 line by the newer derive crates |
| miniz_oxide | 0.8.9 and 0.9.1 | Both come from the image crate the window toolkit uses |
| windows, windows-core, windows-implement, windows-interface, windows-result | 0.57 and 0.62 | The 0.57 line comes from the window toolkit's own bindings and the 0.62 line from the toolkit itself |

The bill of materials and the two notice files are now written by
`tools/security/make-sbom.py`, which reads the resolved graph with
`cargo metadata --locked` and stops when the numbers do not agree. The check
mode, `python tools/security/make-sbom.py --check`, says whether the files
still match the lock file and is meant for the release gate.

### 12.2 The release work that closed the last finding

The release ships its own OpenCode V2 build. The engine sits at
`engine/opencode2.exe` beside the program, the installer writes the path of
the binary it shipped into the profile configuration, and the resolver in
`crates/xeloxy-engine/src/config.rs` looks at an explicit path first, ahead
of `PATH`. The order is the explicit path, `XELOXY_OPENCODE_BIN`, the engine
beside the program, `opencode2.exe` on `PATH`, `opencode2.cmd` on `PATH`, a
sidecar a desktop application installed under its own program folder, and the
engine such an application installed as an npm package. The last two are
found by shape rather than by the name of any one application, and
`XELOXY_OPENCODE_BIN` is the override for anything they do not cover.

The release gate for this is an install into an isolated folder on the E:
drive with a temporary profile. The installed profile has to name the shipped
binary, the running engine has to report that same path, and the engine has
to report its own version. The staged install reported
`E:\XELOXY-Rust\staging\install\engine\opencode2.exe`, version `2.0.26`, with
all four readiness rungs true.

Four things were found while the release was being put together, and they
are in the register above as D2, D3, D4 and D5. The credential blob that another
tool had written, the engine that was left running when the window was
closed, the installer that could not replace itself, and the watch loop that
could start a new engine after the shutdown had already begun.

## 13. Method and limits

This is a static audit of the route table and the call sites, checked against
the running app. It does not prove that a wired route behaves correctly under
every failure; that is what the tests and the live probes are for. A route
marked UNUSED may be intended for a future screen or an external client; the
register says so rather than deleting it. The register is the input to V2-A4
and V2-E6, which either wire each item or write down the real limitation.

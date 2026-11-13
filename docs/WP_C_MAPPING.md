# WP-C: the OpenWork backend model, mapped onto the Rust dual engine

Date: 2026-11-13
Branch: `wip/phase0-2026-11-07`

The directive for WP-C asks for two things: the OpenWork backend behind the
interface is to be studied and mapped onto the Rust system, and the MCP and
Kanban work is to be finished. This file is the map. It says what OpenWork's
model is, what XELOXY already has, what is missing, and what WP-C builds.

Nothing here is copied from OpenWork. The model is read from the installed
renderer's own API surface and reimplemented in Rust.

## What was read

| Source | What it gave |
|---|---|
| `research/openwork-ui/structure.md` | The renderer: the shell, the screens, the composer, the transcript, the progress panel. |
| `research/hermes-openwork/openwork-summary.md` | The route table and the storage keys of the installed renderer (REA evidence `ev_8cb71c37…`, 1,520 nodes, 74 endpoint nodes, 25 storage nodes). |
| The installed renderer at `C:\Users\Sajjad\AppData\Local\Programs\@openworkdesktop\resources\app-dist` | The API paths the renderer calls, read directly from the bundle. |

The API paths the renderer uses:

```
/api/session                     /api/session/{id}/agent
/api/session/{id}/fork           /api/session/{id}/form
/api/session/{id}/form/{formId}  /api/session/{id}/interrupt
/api/session/{id}/message        /api/session/{id}/message/{messageId}
/api/session/{id}/model          /api/session/{id}/permission
/api/session/{id}/permission/{id}/api/session/{id}/prompt
/api/session/{id}/revert         /api/session/{id}/revert/stage
/api/session/{id}/todo           /api/session/active
/api/event  /api/command  /api/agent  /api/mcp  /api/skill
/api/provider  /api/credential/  /api/permission/request
/api/permission/saved  /api/question/request  /api/integration
/api/pty  /api/fs/*  /api/model  /api/tags  /api/reference  /api/show
```

## The model, and where XELOXY puts it

| OpenWork | What it is | XELOXY | Where it lives |
|---|---|---|---|
| Session | The unit of work: a conversation with a model, an agent, a permission set and a progress list | The conversation | `xeloxy-tasks` on redb, `conversation.rs` |
| Message | One turn in a session | The message | `xeloxy-tasks`, `conversation.rs` |
| Todo | The progress list inside a session, shown as "Progress · N/M" | The task plan and the board card | `xeloxy-tasks`, `state.rs` (`PlanStep`) and `board.rs` (`BoardCard`) |
| Event | The activity stream | The event bus and the run binding | `xeloxy-core` (`EventBus`), `xeloxy-tasks` (`RunBinding`, `TaskEvent`) |
| Permission | A request the person answers, and the grants that are remembered | The approval gate | `xeloxy-security` (`ApprovalHub`), `xeloxy-ui` (`approval_bridge.rs`) |
| MCP server | A tool server with its own permissions and network policy | The same, with the registry in the profile | `xeloxy-mcp` (`registry.rs`, `supervisor.rs`) |
| Skill | A capability the person can enable | The skills library | `xeloxy-mcp` (`skills.rs`) |
| Integration | A connector to another service | The connector crate, reached through MCP | `xeloxy-connectors` |
| Artifact | A produced file the interface can open | The changed files of a task | `xeloxy-tasks` (`ChangedFile`) |
| Extension | A plugin in the library | Not built | WP-I |

Two differences are deliberate.

OpenWork's session is the only unit of work. XELOXY has two engines, and a
conversation can be served by either, so the conversation and the task are
separate records that share an id. The board card is a third view over the same
work: a card can point at a task, and the card then shows that task's state and
the runs that served it.

OpenWork keeps its preferences in `localStorage`. XELOXY keeps everything in
the profile, because the profile is the thing that can be moved, backed up and
deleted.

## What WP-C built

### The board

The board exists and persists, but it was a picture of a board: columns and
cards, with no way to say what a card depends on, no comments, and no link to
the work the engines actually do. WP-C gives the card the four things a card
needs to be worth reading.

| Addition | The rule |
|---|---|
| Dependencies | A card lists the cards it waits for. A card whose dependency is not finished cannot move into a finished column, and the refusal says which card is in the way. |
| Comments | A comment is a line of text with an author and a time. Comments are part of the card's history. |
| The task link | A card can carry the id of a real task. The card then shows the task's state, its model and the runs that served it. |
| The runs | Not built in WP-C. The card shows the task's state, model and attempt count, and the card's own history; the list of runs behind a task is WP-D. |

The board's API grows to match: the card payload carries the dependencies, the
comments and the task, and three endpoints are added for the comments and the
dependencies. The board screen grows a card panel, because a card with
dependencies and comments cannot be read in a tile.

As built: the store is `crates/xeloxy-tasks/src/board.rs` (a `board_comments`
table, a `finished` flag on the column, `depends_on` and `task_id` on the card),
the API is `crates/xeloxy-ui/src/board_api.rs` with `GET /api/board/cards/{id}`,
`POST /api/board/comments`, `POST /api/board/comments/remove` and
`POST /api/board/dependencies`, and the screen is in
`crates/xeloxy-ui/src/assets/app.js`. Six store tests and six API tests cover
the rules, and the UI smoke suite opens a card, posts a comment and removes it
against the release build.

### The MCP sign-in

The MCP crate has no OAuth client. A server that answers 401 is reported as
"Needs sign-in", and the details panel offers a static access token, which is
the right answer for a server that takes a token and the wrong one for a server
that runs an authorization flow.

WP-C adds the client the MCP authorization specification describes:

1. The server answers 401 with a `WWW-Authenticate` header that names the
   protected resource metadata.
2. The client reads that metadata, which names the authorization server.
3. The client reads the authorization server's metadata, which names the
   registration, authorization and token endpoints.
4. The client registers itself (RFC 7591) and gets a client id.
5. The client opens the browser at the authorization endpoint with PKCE
   (S256) and a redirect URI on `127.0.0.1`.
6. The person authorizes; the server redirects back with a code.
7. The client exchanges the code for an access token and a refresh token, and
   the token goes into the credential vault.
8. The client refreshes the token when it expires.

The token is never written to the registry and never printed. The registry
records that the server needs a sign-in and which scopes were asked for, so the
details panel can say what the person agreed to.

As built: the client is `crates/xeloxy-mcp/src/oauth.rs` (`OAuthClient` with
`discover`, `register`, `start`, `exchange` and `refresh`), the app's own
routes are `POST /api/mcp/servers/{id}/oauth/start` and
`GET /api/mcp/oauth/callback` in `crates/xeloxy-ui/src/mcp_api.rs`, and the
token goes to the vault as `mcp/{id}/access_token` with the refresh token
beside it. Six crate tests cover the client, including the whole flow against
a local fake authorization server, and three UI tests cover the routes. The
Sign in button in the server details starts the flow and opens the browser; the
manual token field stays for a server that takes a token and runs no
authorization flow.

## What is not built in WP-C

- The extension plugin model. It is WP-I.
- The calendar and the automations screens. They are OpenWork features that
  need a scheduler and a calendar source, and neither exists in XELOXY yet.
- The artifact editor with syntax highlighting. It is WP-D.
- The OpenCode v1 to v2 upgrade surfaces. They belong to the sidecar, not to
  XELOXY, and `docs/UI_SPEC.md` excludes them.

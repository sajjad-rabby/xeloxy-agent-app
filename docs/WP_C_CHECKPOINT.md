# XELOXY WP-C checkpoint report

Date: 2026-11-13
Branch: `wip/phase0-2026-11-07`
Build: the **release** build, `target/release/xeloxy-desktop.exe`, real Tauri
WebView2, profile `E:\XELOXY-Rust\profile-wpc`.
Gate: `cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace` **810 passed, 0 failed, 2 ignored**, UI smoke
**81/81 checks passed**.

WP-C had two halves: the Kanban board was a picture of a board, and the MCP
client could not sign in to a server that runs an authorization flow. Both are
built now. Every row below says what was proven and where the proof is. A row
that was not done says so in plain words.

## The board

| Item | Status | Evidence |
|---|---|---|
| A card carries the cards it waits for | **done** | `depends_on` on the card, checked when a card is made, when it is edited and when the dependencies are set on their own. A card cannot wait for itself, and a dependency that names no card is refused with 400. `crates/xeloxy-tasks/src/board.rs`, `crates/xeloxy-ui/src/board_api.rs`. |
| A card cannot enter a finished column while a dependency is open | **done** | The "done" column is marked finished. Moving a card into a finished column with an open dependency is refused with 409, and the refusal names the card that is in the way. The card stays where it was. Test: `a_card_cannot_be_finished_while_it_waits_for_something`. |
| The card can be finished once the dependency is finished | **done** | Test: `a_card_can_be_finished_once_the_dependency_is_finished`. A dependency that no longer exists is not treated as a blocker, so a deleted card cannot freeze the board. |
| Comments on a card | **done** | Comments live in their own redb table (`board_comments`), carry an author and a time, are listed newest first and can be removed. An empty comment is refused. Tests: `a_comment_is_stored_and_read_back_with_the_card`, `an_empty_comment_is_refused`. |
| A card can stand for a real task | **done** | `task_id` links the card to a task in the task store. The task id is checked before it is saved, and the board shows the task's state, model, agent and attempt count. |
| The board payload says what is blocking | **done** | `/api/board` carries `finished` on each column, and `depends_on`, `blocking`, `comment_count` and `task` on each card. Test: `the_board_reports_the_finished_column_and_the_blockers`. |
| One card with everything the board knows | **done** | `GET /api/board/cards/{id}` returns the card, its dependencies with their state, its comments and its history. |
| The card panel in the interface | **done** | Clicking a card opens a panel with the body, the column, the dependencies, the linked task, the comments and the history, and a box to write a comment. The board's top action is "New card", which opens a dialog for the title, the body and the column. |
| The board in the running app | **done** | The smoke suite makes a card through the interface, opens it, checks the panel, posts a comment and takes the card off the board again. Checks: "a card can be made on the board", "a card opens with its column, its dependencies, its task and its history", "a comment can be posted on a card". |

## The MCP sign-in

| Item | Status | Evidence |
|---|---|---|
| Find the authorization server | **done** | `crates/xeloxy-mcp/src/oauth.rs` reads the protected resource metadata, then the authorization server metadata, and falls back to the OpenID configuration path. A server that publishes none is refused with a named reason. Test: `a_server_without_metadata_cannot_be_signed_in_to`. |
| Register this app as a client | **done** | RFC 7591 dynamic registration. The client id and secret stay in the session; the person is not asked for them. |
| Sign the request with PKCE | **done** | The code challenge is base64url(SHA256) and matches the RFC 7636 test vector. Test: `the_challenge_is_the_base64url_sha256_of_the_verifier`. |
| Ask for a code | **done** | The authorization URL carries the code challenge, the state and the resource. Test: `the_flow_registers_the_client_and_asks_for_a_code`, against a local fake authorization server. |
| Trade the code for a token | **done** | The token set holds the access token, the refresh token and the expiry. |
| Refresh the token | **done** | The refresh token buys a new access token. Test: `a_refresh_token_buys_a_new_access_token`. |
| The app's own routes | **done** | `POST /api/mcp/servers/{id}/oauth/start` returns the address to open; `GET /api/mcp/oauth/callback` takes the code back. The callback accepts a loopback host only, and a state the app did not issue is refused. |
| The token goes to the vault | **done** | The access token is stored as `mcp/{id}/access_token` and the refresh token as `mcp/{id}/refresh_token`. The token is never written to the registry and never printed. The supervisor is reconciled afterwards, so the server is asked again with the new credential. |
| The interface starts the flow | **done** | The Sign in button in the server details posts to the start route and opens the browser at the address it returns. The manual token field stays for a server that takes a token and runs no authorization flow. |
| A live sign-in against a real provider | **not done** | No provider credentials exist on this machine. The flow is proven against a local fake authorization server in the crate and through the app's own API, not against a live service. |

## The voice fix that came with it

| Item | Status | Evidence |
|---|---|---|
| The Windows voice writes real audio | **done** | The SAPI helper ran through `pyttsx3`, which wrote an empty 46-byte WAV on this machine, three times out of three, so the avatar's mouth never moved. It now runs through `System.Speech` in Windows PowerShell and writes the audio (175 KB for the same sentence). The voice needs no Python at all now. `crates/xeloxy-voice/src/tts.rs`. |

## The OpenWork model

| Item | Status | Evidence |
|---|---|---|
| The renderer and its API surface were read | **done** | `research/openwork-ui/structure.md`, the route table and storage keys in `research/hermes-openwork/openwork-summary.md`, and the API paths read from the installed bundle. |
| The model is mapped onto the Rust system | **done** | `docs/WP_C_MAPPING.md`: what OpenWork's session, message, todo, event, permission, MCP server, skill, integration, artifact and extension are, and where each one lives in XELOXY. Nothing was copied; the model was reimplemented in Rust. |
| The backend study itself | **not done** | The renderer was read; the backend behind it (the session, task, artifact and extension model) was not studied in full. It moves to WP-D. |

## Not done, and why

- A live OAuth sign-in against a real MCP provider. There are no provider
  credentials on this machine. The flow is proven against a local fake
  authorization server.
- The list of runs behind a card. The card shows the task's state and the
  card's own history; the run list is WP-D.
- The artifact editor with syntax highlighting, the agent activity timeline and
  the attachments on board items. They are WP-D.
- The extension plugin model, the calendar and the automations screens. They
  are WP-I and need a scheduler and a calendar source that XELOXY does not have
  yet.
- The skills library in the interface.
- `C:\Users\Sajjad\.agents\skills` still loads into the sidecar. OpenCode reads
  that path directly and it is not XDG-scoped, so it cannot be redirected with
  the two variables the isolation uses.

## The gates

| Gate | Result |
|---|---|
| `cargo fmt --all` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | 810 passed, 0 failed, 2 ignored |
| `cargo build --release -p xeloxy-desktop` | built |
| `node tools/ui-smoke/smoke.js --port 9222` | 81/81 checks passed |

Per crate: router 93, ui 107, voice 77, mcp 63, hal 54, workspace 54, security
57, connectors 41, tasks 46, engine 39, migrate 34, rig 31, vision 31, installer
28, memory 25, core 15, desktop 10, py 4, plus 1 doc test. The two ignored tests
are the ones that need hardware.

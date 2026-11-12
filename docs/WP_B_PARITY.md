# XELOXY WP-B PARITY REPORT

Package: WP-B, steps B1 to B4 (mockup-parity shell rebuild, rail, top bar, composer, avatar dock, approvals inline).
Date: 2026-11-12
Branch: `wip/phase0-2026-11-07`
Reference: the approved mockup in `docs/ui-mockup/` (seven screens, 1200x720 PNGs).
Live app: `E:\Xeloxy Agent APP\target\debug\xeloxy-desktop.exe`, real Tauri WebView2, profile `E:\XELOXY-Rust\profile-wpa`.

## What was proven

| Check | Result | Evidence |
|---|---|---|
| `cargo test --workspace` | 720 passed, 0 failed, 2 ignored | run on this commit; the one Windows Credential Manager test (`vault::tests::store_load_delete_round_trip`) flaked once under a fully parallel run and passes on re-run and in isolation, and is already recorded in `BUILD_STATUS.md` section 22 |
| `cargo build -p xeloxy-desktop` | clean | the binary the screenshots came from |
| Console cleanliness | 0 console errors, 0 exceptions, 0 log errors, before and after interaction | `C:\Users\Sajjad\AppData\Local\Temp\opencode\smoke_wpb.js` against the live WebView2 over CDP |
| Every nav screen switches and renders real content | chat, projects (1518 chars), board (280), mcp (812), settings (5605) | same smoke test, `=== NAV ===` |
| A message gets a real reply | "SMOKE OK" in 9 to 12 s | same smoke test, `=== CHAT ===` |
| The model that answered is shown, not the one that was chosen | chosen `Nemotron 3.5 Super VL 120B (NIM)`, used `nvidia/nemotron-3.5-super-vl-120b-a12b` | same smoke test, `=== MODEL PROVENANCE ===`; the two differ and the app says so |
| The empty state appears on boot and ends with the first message | `isEmpty` true on boot, false after the reply | same smoke test |
| Starter cards fill the composer and send nothing | log stayed at 0 children | same smoke test |
| The avatar dock minimises and restores | dock class toggles, the icon swaps | same smoke test, `=== AVATAR DOCK ===` |
| The approvals endpoint answers | `{"count":0,"pending":0}` at rest | same smoke test |

## The seven screens, side by side

Each image is the approved mockup on the left and the live app on the right.

| Screen | Image | Mockup structure | The live app |
|---|---|---|---|
| Home | `docs/screenshots/parity/parity-home.png` | rail, top bar, avatar card, conversation, composer, status bar | same structure; the avatar card carries the real nano-cube face, the conversation carries a real exchange |
| New chat | `docs/screenshots/parity/parity-new-chat.png` | New chat button, nav, Pinned, Projects, empty state, four starters | same structure; the rail shows the real conversations and the real project |
| Tools & MCP | `docs/screenshots/parity/parity-tools-and-mcp.png` | table, Add-server side sheet | same structure, including the right side sheet; the table says "No MCP servers are configured yet" because that profile has none |
| Providers & models | `docs/screenshots/parity/parity-providers-and-models.png` | settings groups, provider cards, default model, effort, engine | the same settings page; the real providers, the real engine choice and the real engine note |
| Connect a provider | `docs/screenshots/parity/parity-connect-a-provider.png` | centred modal, filter, a Connect action per provider | the provider directory with all 94 catalogue providers, masked keys, Connect and Disconnect |
| Local models | `docs/screenshots/parity/parity-local-models.png` | the local models list | the provider directory filtered to the local provider; the app has no separate local-models screen yet |
| Permissions | `docs/screenshots/parity/parity-permissions.png` | authorised folders, standing grants, default for new requests | the Permissions section of the settings page, with the real grants |

Other shots taken from the same live app:

- `docs/screenshots/wp-b-home-1280x720.png`, `wp-b-new-chat-1280x720.png`, `wp-b-tools-and-mcp-1280x720.png` (1280x720)
- `docs/screenshots/wp-b-1000x700.png`, `wp-b-800x600.png` (the narrow layouts)
- `docs/screenshots/wp-b-approval-card.png` and `wp-b-approval-card-1280x720.png`: a **real** pending approval raised by the live gate (`fs_write` on `xeloxy-approval-proof.txt`), with the real pending count in the Tasks badge. The request was denied afterwards, so the gate was left as it was found.
- `docs/screenshots/wp-b-avatar-docked.png` and `wp-b-avatar-restored.png`: the minimised stage and the restored stage.

## Deviations that remain, and why

Each row is also in `docs/UI_DECISIONS.md`.

| Deviation | Why |
|---|---|
| The top bar crumb reads `Project / <folder>` where the mockup reads `New chat` | The mockup's text is sample content. The crumb names the project the work is bound to, taken from the session store, so it never invents a name. On a conversation with no project it reads `No project`. |
| The mockup's rail lists `Pinned`, `XELOXY app`, `Research paper`, `Upwork proposals` | Sample content. The app lists the real conversations and the real projects, and the Pinned group stays hidden because the store has no pin flag yet. |
| The composer shows `NIM · <model>` and `OpenCode`, but no `Effort` chip | Every one of the 88 catalogue models reports `effort_levels: []`, and the backend refuses an effort level a model does not declare. An effort chip with dead levels is exactly what the spec forbids. The gap is in the catalogue metadata, not in the control. |
| The engine chip reads the engine that is running, not `Auto` | The saved choice on this profile is `opencode`. The chip shows the truth, and the choice itself is in the engine picker. |
| The mockup's empty-state avatar is a plain circle | The app shows the real nano-cube face, cropped to a circle. |
| The mockup's note says `Sample content for layout review` | The app says what is true: `Starter prompts fill the composer. Nothing is sent until you press send.` |
| The mockup's MCP sheet is titled `Add MCP server` with a segmented Remote/Local control and collapsed OAuth and Permissions sections | The app's sheet is titled `Add a server`, uses a `Kind` select, and shows the fields expanded. Same fields, same safe defaults (no network, no shell until allowed). |
| There is no separate `Local models` screen | The app filters the provider directory to the local provider instead. A real local-models screen with the HAL's VRAM fit is still to do. |
| Settings is one scrolling page, not a sub-nav | The mockup's sub-nav would split the same sections into separate screens. The sections exist; the sub-nav does not. |

## Fixed during this package

Each was found by the live smoke test or by looking at a capture, and each is a real defect that was in the shell.

1. The empty state stayed on screen under a live conversation, and the avatar's "needs WebGL" notice was drawn over a face that was working. Cause: any author rule that sets `display` beats the browser's `[hidden]` rule. Fix: one global `[hidden] { display: none !important; }`.
2. Hiding the stage left the conversation panel in a zero-width grid column, so the whole composer was crushed. The same rule did it again at 900 px and below, where the stage is fixed and out of the flow. Fix: one column in both cases.
3. The avatar was built while its stage was hidden, and the browser dropped the WebGL context. Fix: the face is built when the stage is on screen.
4. The reply bubble covered the face even though the transcript already carried the reply. Fix: the bubble belongs to the docked avatar.
5. The conversation could slide under the composer, which clipped the approval card's buttons. Fix: the grid row is bounded (`minmax(0, 1fr)`).
6. The provider cards repeated their own tags (`local voice local voice`). Fix: a tag the flags already show is not shown twice, and provider names and URLs are escaped.
7. `EngineChoice` was spelled `opencode` in the API and `open_code` in the config file. Fix: `#[serde(rename = "opencode", alias = "open_code")]`, so the API, the config file and the telemetry agree, and older profiles still load.
8. Under 900 px the avatar dock overlapped the composer's top edge, and under 800 px the rail became a column of empty buttons. Fix: the dock sits clear above the composer, and the nav items carry real inline SVG icons that replace the labels when the rail is narrow.

## Still open

- Settings has no sub-nav, and there is no separate Local models screen.
- The rail has no Pinned group, because the session store has no pin flag.
- The composer has no effort chip, because the provider catalogue declares no effort levels.
- The attach button reads a local file as text into the composer (256 KB cap). There is no upload endpoint and no native file dialog, so a real attachment would need a backend route and a Tauri dialog plugin.
- The command palette (Ctrl+K), Ctrl+N, session rename, search and the confirmation on delete are not in this package.
- The error-state screenshot: no error state was raised in the live app during this package. Every failure the shell can show was checked in code, but it was not captured from a live failure.

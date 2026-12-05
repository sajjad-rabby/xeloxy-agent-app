# XELOXY WP-B PARITY REPORT

Package: WP-B, the OpenWork-shaped shell, the MCP screen, the local profile and
the effort control.
Date: 2026-11-12

> **The captures this record names were replaced on 2026-11-27.** They
> showed the pre-glass interface. The current set is in
> `docs/screenshots/`, and the mapping is in
> `docs/screenshots/README.md`. The findings below are unchanged; a state
> that is no longer captured on its own is asserted by
> `tools/ui-smoke/smoke.js` in the running application.
Branch: `wip/phase0-2026-11-07`
Live app: the **release** build, `target/release/xeloxy-desktop.exe`, real Tauri
WebView2, throwaway profile `E:\XELOXY-Rust\profile-wpc`.

## What was proven

| Check | Result | Evidence |
|---|---|---|
| `cargo fmt --all --check` | clean | this commit |
| `cargo clippy --workspace --all-targets` | clean | this commit |
| `cargo test --workspace` | 742 passed, 0 failed, 2 ignored | this commit |
| The UI smoke script | **58/58 checks passed** against the release build | `tools/ui-smoke/smoke.js` |
| Console cleanliness | 0 console errors, 0 exceptions, before and after the test drives the interface | the same script |
| Every screen renders real content | Dashboard, Sessions, Projects, Board, Automations, Library, Tools & MCP and the settings | the same script |
| The settings hub and its eight screens | the hub shows two groups and eight cards, and every screen renders | the same script |
| A message gets a real reply | the reply arrives and the model that answered is shown next to the model that was chosen | the same script |
| The MCP sheet | the title, the two types, only the fields of the chosen type, no permissions row, the origin filled in from the URL | the same script |
| The add menu | files, skills and connectors | the same script |
| The effort control | the chip appears only for a model with documented levels, carries its source unverified, and the menu opens with the provider's own vocabulary | the same script |
| The lip sync | the mouth moves while the voice speaks, driven by the engine's viseme frames | the same script |
| The first run | the local profile gate asks for the name and an optional password | `tools/ui-smoke/smoke.js` checks the gate |
| The empty states | "No conversations yet", the Pinned group hidden, the Tasks badge hidden, "Local profile" | `docs/screenshots/dashboard.png` |

## The images

`docs/screenshots/parity/` holds two sets, both captured from the release build:

- `parity-<screen>.png` for the seven approved mockup screens, the mockup on the
  left and the app on the right.
- `parity-openwork-session.png` and `parity-openwork-dashboard.png`, the
  OpenWork application on the left and the app on the right. The OpenWork
  screenshots and the structure notes are in `research/openwork-ui/`.

The single-screen captures are in `docs/screenshots/`.

## The remaining visible differences, and why

| Difference | Why |
|---|---|
| The shell is the OpenWork structure, not the approved mockup's | The person asked for the OpenWork interface and its features, with XELOXY's own ideas in it. The structure, the layout and the interaction model are followed; no OpenWork code, asset, string or icon is copied. |
| The avatar is in the right panel instead of a card in the middle | The OpenWork frame has a right panel for the workspace. The avatar needs a home that does not take the conversation's width, and a collapsed tile keeps it on screen. |
| The settings are a hub of cards with a grouped navigation, not a flat list | The OpenWork settings are a card hub. The cards open the screens: Preferences, Permissions, Library, Advanced, Engines, Ollama, Appearance, Voice & avatar. |
| The bottom status bar is gone | The OpenWork frame has none. The provider state and the profile path moved into the details panel behind the status chip. |
| The composer has the engine, the model and the effort instead of an agent picker | XELOXY has two engines, so the engine is the choice that belongs there. The Rig adapter is the agent; the OpenCode sidecar is the other path. |
| The Tools & MCP sheet has no permissions row and no network fields | The permissions and the network are the app's safe defaults, decided by the backend. The Rig adapter has no bearing on it, and the registry, the gate and the audit log are shared by every path. The reason is in `docs/UI_DECISIONS.md`. |
| The Effort chip is absent for most models | A model with no documented levels gets no control. Four of the 88 catalogue models carry levels today, all of them the NVIDIA Nemotron models this machine has. |
| The approval card says "Deny" where the mockup says the same, but the OpenWork file had no equivalent | The card comes from the real gate. It was captured from a live request and then the request was denied. |

## What is not done

- Streaming replies. The reply arrives in one piece.
- Session rename, pin, search and the delete confirmation.
- Drafts per conversation.
- The command palette (Ctrl+K) and Ctrl+N.
- The window size, position and the stage state are not remembered.
- The engine updater itself: the card, the mode and the note are real, the check
  and install buttons are disabled with the reason. That is WP-H.
- The MCP OAuth sign-in flow. The static access token works; the browser flow
  with client registration and refresh is WP-C.
- The pending approvals do not survive a restart yet, and the revocation truth
  test is not written.

These are listed in `docs/MASTER_TODO.md` with their owners.

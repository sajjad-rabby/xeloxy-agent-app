# XELOXY WP-B checkpoint report

Date: 2026-11-13

> **The captures this record names were replaced on 2026-11-27.** They
> showed the pre-glass interface. The current set is in
> `docs/screenshots/`, and the mapping is in
> `docs/screenshots/README.md`. The findings below are unchanged; a state
> that is no longer captured on its own is asserted by
> `tools/ui-smoke/smoke.js` in the running application.
Branch: `wip/phase0-2026-11-07`
Build: the **release** build, `target/release/xeloxy-desktop.exe`, real Tauri
WebView2, profile `E:\XELOXY-Rust\profile-wpc`.
Gate: `cargo fmt --all` clean, `cargo clippy --workspace --all-targets` clean,
`cargo test --workspace` **789 passed, 0 failed, 2 ignored**, UI smoke
**78/78 checks passed**.

Every row below says what was proven and where the proof is. A row that was not
done says so in plain words.

## The six items asked for

| Item | Status | Evidence |
|---|---|---|
| Session rename, pin, search and the delete confirmation | **done** | The row menu behind `⋯` offers Rename, Pin to top and Delete. Rename opens the app's own dialog and the rail shows the new name. Pinning moves the conversation into its own group above Recent and out of Recent; unpinning returns it. Delete asks in the app's own dialog ("Delete conversation", "cannot be recovered") and leaves the conversation alone when cancelled. Search opens with Ctrl+Shift+F and searches titles and workspaces. Smoke checks: "a conversation row offers rename, pin and delete", "a conversation can be renamed and the rail shows the new name", "pinning moves a conversation into its own group and out of Recent", "unpinning returns the conversation to Recent", "deleting asks in the app's own dialog before anything is removed", "cancelling the delete leaves the conversation in place", "Ctrl+Shift+F opens the session search the rail button promises". The smoke suite drives each of these dialogs in the running application. |
| The OpenWork UI extraction files | **done, under a different name** | The extraction is in `research/openwork-ui/`: `structure.md` (the structure notes), `01-current-structure.json` (the machine-readable structure) and 18 screenshots of the real application, including `01-current.png`, `02-dashboard.png`, `03-automations.png`, `04-library.png`, `05-account-menu.png` and the settings screens `21-settings.png` to `29-settings-account.png`. The path `docs/openwork-ui/` does not exist; the files were put in `research/` because they are research material, not product documentation. The side-by-side comparisons are in `docs/screenshots/parity/`. |
| `OPENWORK_EXCLUSIONS.md` | **not done** | The file does not exist. What it would hold is the list of what was deliberately not taken from OpenWork: no code, no assets, no strings, no icons, no pixel layout. The decisions that were taken are in `docs/UI_DECISIONS.md` and the differences are in `docs/WP_B_PARITY.md`, but the exclusions file itself was never written. |
| `LICENSE_NOTE.md` | **not done** | The file does not exist. The licence position is recorded in `THIRD_PARTY_NOTICES.md` in the repository root, which covers the third-party components. A separate note about the OpenWork reference material was never written. |
| The responsive pass | **done** | The window is resized for real and the client area is measured, so each capture is the layout at that size and not an emulated one: `docs/screenshots/chat-1280x720.png`, `chat-1000x700.png`, `chat-800x600.png`. The rail becomes icons, the right panel becomes a tile and the composer stacks under 640 px. The window minimum is 640×480, so the narrowest size is reachable. |
| The first-run flow | **done** | The local profile gate asks for the name and an optional password before anything else, and the profile stays on the machine: It is checked in the running application by `tools/ui-smoke/smoke.js`, from a throwaway profile, so the check does not touch the working profile. |
| A live error state | **done** | Two live error states, both captured from the running app: the MCP table's failed row reads "unreachable · Remote (URL) · Could not reach the server" with Retry and Details, and the details panel is open in the running application; the engine details panel is `docs/screenshots/settings-engines.png`. The engine panel now reads "Model ready · Transport v2 · Reason v2 contract selected by default · Provider connected" — it used to read "v2 prompt endpoint failed on the pinned OpenCode build", and the cause and the fix are in `docs/SIDECAR_ISOLATION.md`. |
| Lip-sync frame evidence | **done** | The mouth value was read from the live stage while the voice spoke: 0 at rest, 0.169 while speaking. The smoke check "the voice moves the mouth while it speaks" reads the same value from the engine's viseme frames. |

## The rest of the package

| Item | Status | Evidence |
|---|---|---|
| The OpenWork shell | done | The 256 px sidebar, the 40 px top bar, the content and the right panel that holds the avatar. The rail carries the titlebar row, the brand row, New session, the navigation, the workspace groups, "Show N more" and the profile footer. `docs/screenshots/dashboard.png`, `chat-session.png`. |
| The settings hub and its eight screens | done | The hub shows two groups and eight cards, and every screen renders. `docs/screenshots/settings-hub.png`, `settings-engines.png`, `settings-voice-avatar.png`, `settings-providers.png`, `settings-local-models.png`, `settings-permissions.png`. |
| The MCP screen and the add sheet | done | The title, the two types, only the fields of the chosen type, no permissions row, the origin filled in from the URL. `docs/screenshots/tools-and-mcp.png`, `settings-providers.png`. |
| The mockup parity images | done | Nine side-by-side images in `docs/screenshots/parity/`: seven against the approved mockups and two against the OpenWork application. |
| The avatar | done | The face lives in the right panel and is built only when the panel has a box. The collapsed avatar is a 72 px round tile that stays inside its panel: the panel clips its contents and the canvas is resized to the tile, so the face can never paint over the interface next to it. `docs/screenshots/avatar-collapsed.png`. |
| The effort control | done | The chip appears only for a model with documented levels, carries its source marked unverified, and the menu opens with the provider's own vocabulary. Changing the model re-checks the level and resets a level the new model does not take, with a notice. |
| The command palette | done | Ctrl+K searches the screens, the conversations and the actions, it filters as you type, Enter runs the selected entry, Ctrl+N opens the new-session dialog and Ctrl+Shift+F opens the session search. |
| The room comes back as it was left | done | The window opens at the size and the place it was left at, the avatar stage comes back minimized if it was minimized, and the project that was open last is the one that opens now. A minimized window is not remembered as a place or a size, so the window never opens at no size. |
| The approval gate | done | A request that was waiting when the app was closed is shown again, named as abandoned. Withdrawing a grant deletes the sidecar's own saved permission and the answer says what happened there. Proven live against the sidecar: ask → "always" → saved → withdrawn → `{"count":1,"state":"cleared"}` → the sidecar asks again. |
| The sidecar isolation | done | The sidecar has its own data and configuration inside the profile, and the v2 prompt route answers. `docs/SIDECAR_ISOLATION.md`. |

## Not done, and why

- `OPENWORK_EXCLUSIONS.md` and `LICENSE_NOTE.md` are not written. The material
  they would hold is in `docs/UI_DECISIONS.md`, `docs/WP_B_PARITY.md` and
  `THIRD_PARTY_NOTICES.md`, but the two files themselves are missing.
- The OpenWork extraction is in `research/openwork-ui/`, not in
  `docs/openwork-ui/`.
- Streaming replies on the OpenCode path. The sidecar answers in one piece.
  Streaming is done on Rig.
- The MCP OAuth sign-in flow with client registration and refresh. The static
  access token works. This is WP-C.
- The engine updater itself: the card, the mode and the note are real, the
  check and install buttons are disabled with the reason. This is WP-H.
- The skills library in the interface, the artifact editor, the agent activity
  timeline and the attachments on board items.
- `C:\Users\Sajjad\.agents\skills` still loads into the sidecar. OpenCode reads
  that path directly and it is not XDG-scoped, so it cannot be redirected with
  the two variables the isolation uses.

## The capture tooling

`tools/ui-capture/capture.js` drives the running shell over the Chrome DevTools
Protocol and writes the images above; `tools/ui-capture/compose.py` puts the
mockup and the app side by side. Both are tooling, like the smoke script: the
application itself is Rust.

| Mode | What it captures |
|---|---|
| `--only parity` | The twelve parity screens at the mockup's own size, 1200×720. |
| `--only responsive` | The three window sizes, resized for real. |
| `--only extras` | The live engine details, the two mouth frames and the failed MCP row. |
| `--only sessions` | The row menu, the rename dialog, the delete confirmation and the session search. The dialogs are opened and closed again, so no conversation is changed. |

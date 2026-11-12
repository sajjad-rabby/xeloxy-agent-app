# XELOXY UI SPEC

Goal: a standard, uncluttered, user-friendly desktop AI app where every visible control works or is hidden, with the avatar as the differentiator. No fake data anywhere. The mockup (if attached) is a layout and style target, not a pixel spec; its content is sample content, not data.

1. LAYOUT
- Left nav rail, 224 px, collapsible to icons: brand, Chat, Projects, Board, Tools & MCP, Settings, then a Recent sessions list. A nav item appears ONLY when its screen works (Agents, Skills, Plugins, Workflows, Knowledge, History stay hidden until backed by real functions). Nothing is deleted from the code.
- Top bar: project breadcrumb; ONE status chip bound to the readiness ladder (stopped, process_started, http_reachable, api_authenticated, model_ready, degraded, failed) that opens plain-language details (engine, provider, model, effort, voice, vision, usage); a Tasks button with a count badge that opens a right drawer (closed by default).
- Main area: avatar stage pane (about 320 to 340 px) + conversation + composer. The stage minimizes to a fixed-size dock with safe margins, anchored above the composer, with an always-visible restore button, never clipped, never collapsing the layout.
- Composer: text input, attach, mic, provider-and-model chip (opens the picker), effort chip (section 10), engine chip (Auto / OpenCode / Rig), send (becomes Stop while generating). All chips must fit at 1000 px width; wrap or collapse gracefully below that.
- Bottom status bar: provider state and profile path, from real data.
- Ctrl+K command palette (navigate, search sessions, actions). Ctrl+N new chat. Bind shortcuts only where there is no conflict; note the legacy Ctrl+Alt+Space hotkey.

2. CHAT
- Streamed replies, cancel, restart recovery. Approvals appear inline as a card from the REAL approval gate: Allow once / Always for this project / Deny. Errors are one plain-language message with an action. Never show internal identifiers (for example FastToolCall), and never show a failure as a ticked step.

3. TOOLS & MCP SCREEN
- Table: Name, Type, Status, action. Statuses come from the supervisor: Connected, Needs sign-in, Starting, Failed plus a short reason. Add-server side sheet: name, Remote/Local toggle, only the fields for the chosen type, OAuth and Permissions & network collapsed with safe defaults (no shell, no file writes), allowed origin auto-filled from the URL, Test connection, Add and Cancel visible without scrolling. Skills and Plugins tabs stay hidden until real.

4. SETTINGS
- Groups: Providers & models, Engines, Permissions, Voice & avatar, Appearance, Advanced. Provider cards show real state. Default model: provider first, then a model list loaded for that provider only, with capability chips and Verified live vs Catalog (unverified). Changing provider clears the model. A manual choice is authoritative; an unavailable model shows a visible error and is never silently substituted. Engine mode Auto / OpenCode / Rig (experimental); the chosen engine and the reason appear on every task. No silent fallback. Default reasoning effort row (section 10). Ollama models too large for 6 GB VRAM are flagged.

5. VISUAL
- Dark theme default. Neutral surfaces plus one teal accent (#5ad1c8). Status colors (green, amber, red) are ALWAYS paired with a text label. Inter or system UI font; body at least 14 px, secondary text at least 12 px with at least 4.5:1 contrast. One scroll region per view. 8 px spacing grid, radii 8 and 12. Real buttons with labels or aria-labels, keyboard navigable, visible focus.
- Responsive: 1100 px and up full layout; 800 to 1100 the stage becomes a dock; under 800 the nav is icons only.

6. AVATAR
- Keep the existing nano-cube avatar. Init never returns null. If WebGL fails, show the portrait image. The stage shows real states (Idle, Listening, Thinking, Speaking) driven by real events.

7. DO NOT
- Copy Hermes or OpenWork **code, assets, strings or icons**. Hermes UI is not copied at all; it contributes features and behaviour only. The OpenWork **structure** is the shell reference under section 16, and the engine-version surfaces listed in section 17 are excluded.

8. ACCEPTANCE FOR EVERY UI PACKAGE
- Screenshots from the real Tauri WebView2 at 1280x720, 1000x700 and 800x600; minimize and restore; empty states; an error state; the approval card; the MCP sheet; the model picker; the effort menu open; a model with no effort control. No console errors. Without screenshots the package is not done.

9. REFERENCE
- The mockup shows seven screens, see sections 13 and 14. Match its structure, spacing and visual language.

10. REASONING EFFORT
- A composer chip "Effort: <level> ▾" opens a menu of the levels the SELECTED MODEL reports (for example Low / Medium / High / Max). Levels come from provider/model metadata (live where the provider exposes it, otherwise the cached catalog marked unverified). If the model reports no levels, hide the control entirely; never show a dead one.
- The default effort lives in Settings -> Providers & models (per provider/model). The composer chip overrides it per conversation; persist the override per conversation/task and restore it on restart.
- Changing the model re-validates the effort: if the new model does not support the current level, reset to that model's default and show a short notice.
- Engine adapters (OpenCode and Rig) receive effort as a parameter and map it to their native option. If an engine cannot honor it, show a visible notice in the UI and telemetry; never ignore it silently.
- The status chip details and task telemetry show the effort actually used.
- Tests: levels shown only when reported, hidden otherwise, default vs override, reset on model change, per-conversation persistence across restart, unsupported-engine notice.

11. USER-FRIENDLINESS MANDATE (your design latitude)
You know the full mechanism: engines, router, vault, approvals, MCP, board, voice, memory. Within the mockup's layout and visual language, you may and should add what a normal user needs to use this app without help. Every addition must: (a) be backed by real working functionality; (b) use the same visual language; (c) have a test or screenshot; (d) be logged in docs/UI_DECISIONS.md with why and evidence; (e) NOT delay the current package's acceptance. If unsure between two options, choose the one with fewer controls and more honest state.

P0, do inside the relevant UI package:
- First-run setup: Welcome -> connect a provider (stored in the vault) -> pick model and effort -> live test prompt -> ready. Skippable, and reopenable from Settings.
- Empty states with one clear action (for example "No provider connected" with a Connect provider button).
- Plain-language errors with a Fix or Retry action; loading states; a banner when a provider is unreachable.
- Message actions: Stop, Retry, Copy. Draft text persists per conversation.
- Sessions: new, rename, pin, delete (with confirmation), search.
- Remember window size and position, the minimized-stage state, and the last project.
- Confirmation for destructive actions; tooltips on icon-only buttons; non-blocking toasts for finished or failed background actions.
- Approvals: pending count in the Tasks badge; "Always for this project" grants are listed and revocable in Settings -> Permissions.

P1, do if cheap, otherwise queue for after the release package:
- Command palette entries for every screen and action; drag-and-drop attachments; conversation export (Markdown); "Copy diagnostics" with secrets redacted; Settings search; real usage display (calls and tokens); light theme option; RAM and VRAM in the status details from the HAL; version and update info; a Help screen with the shortcut list.

P2, backlog only (after the release package): density options, extra themes, guided tour.

Never add: nav for unfinished features, dummy data, network calls or telemetry without my consent, displayed secrets (always masked), changes to the security rules or requirements above.

12. DESIGN TOKENS (use the mockup's exact values; if the mockup files are absent, use these)
- Colors: app background #0e1116; nav rail and side sheets #12161d; card surface #151a22; raised, hover and selected #1b222c; divider #232a35; control outline #2a3340; text #e6e9ef; muted text #9aa4b2; accent teal #5ad1c8 with text on accent #062320; ok #4cc38a; warning #f2b24c; danger #f0706b.
- Dimensions: nav 224 px; top bar 52 px; status bar 28 px; stage pane 320 px; radii 8 (controls) and 12 (cards); chips are pills with 13 px text and 6x10 padding; body 14 px, secondary 12 px; weights 400, 500, 600; 8 px grid.
- Fonts: bundle Inter locally (woff2 plus its license file) or fall back to system-ui. NEVER load fonts, scripts, images or anything else from a CDN or remote host; the app is offline-first and makes no network calls without consent. The mockup's Google Fonts link must NOT be copied.
- The mockup HTML uses a design-tool format (x-dc, support.js). Use PNG/PDF/HTML only as visual reference; do not import it.

13. ADDITIONAL SCREENS AND PARTS (from the approved mockup; all subject to the data rule)
- The nav rail also has a New chat button, a Pinned list, a Projects list with a color dot per project (the dot is decoration; the name is the label) and a profile footer.
- New chat empty state: small avatar, heading "What do you need done?", project chip, centered composer, four starter cards (Plan a project, Write or fix code, Draft a document, Summarize a file) that only fill the composer. Starter cards are allowed; the section 7 ban covers marketing or fake-capability grids only.
- Settings groups add "Local models": Ollama installed models with size, estimated fit for this machine's VRAM from the HAL, embedding-only models marked not for chat, the selected model marked In use.
- Connect a provider: centered modal with a filter, a Connect action per provider; keys go to the vault, are shown masked, and never appear in chat or config files.
- Permissions: authorized folders with a Project root badge and Remove; "Always allowed for this project" grants with Revoke; default for new tool requests (Ask every time / Ask for writes and shell / Read-only); shell and network off until allowed.

14. MOCKUP PARITY ACCEPTANCE (WP-B4)
- Mockup files live in docs/ui-mockup/. For each of the seven screens (Home, New chat, Tools & MCP, Providers & models, Connect a provider, Local models, Permissions) capture the real WebView2 at 1280x720 (and 1000x700 for Home, New chat, Tools & MCP), put it next to the mockup, fix visible differences, and log remaining deviations in docs/UI_DECISIONS.md with the reason. WP-B is not done without B4.
- Mockup text, names, paths, models and numbers are sample content; never ship them.

15. HONESTY ITEMS CARRIED FROM WP-A (fix inside WP-B or WP-D, with tests)
- Effort with OpenCode: the sidecar contract does not carry effort. When OpenCode is the engine and an effort is selected, show a visible notice on the effort chip and in task telemetry ("OpenCode does not apply effort in this version"), or hide the control for that engine. Never imply it was applied.
- Changing the model resets an unsupported effort to that model's default with a short notice. The send-time refusal stays as a backstop and gets its own error kind (not NoModel) with a Fix action.
- Pending approvals survive restart: on startup, list pending sidecar permissions and re-present them; show the count in the Tasks badge; an expired or abandoned request is shown as such.
- Revocation truth: prove with a test that revoking a grant makes the NEXT matching request ask again, including grants given through the sidecar's "always" reply. If the sidecar keeps its own approval memory, revoke must clear it, or the UI must say it cannot.

16. THE OPENWORK STRUCTURE (the shell reference, from WP-B version 3)
The shell is built on the structure of the OpenWork desktop renderer, which was
read with REA and recorded in `research/openwork-ui/structure.md`, and then
looked at directly in the running application, whose screenshots are in
`research/openwork-ui/`. The structure, the layout and the interaction model
are followed. No OpenWork source code, asset, string or icon is copied, and no
Hermes UI is copied at all; Hermes contributes features and behaviour only.
- The frame: a 256 px left sidebar (48 px as icons), a 40 px top bar, the
  content in the middle and a right panel that is 72 px collapsed and 320 px
  expanded. The content background is the OpenWork radial wash over the
  surface colour.
- The sidebar, top to bottom: the titlebar row with the sidebar toggle and
  the history buttons; the brand row with the mark, the workspace name, the
  session search and the activity bell; "New session" with its shortcut; the
  primary navigation; the scroll region with Pinned, the workspace groups and
  the "Show N more" affordance; the profile footer.
- The top bar: the screen title and the workspace breadcrumb on the left, the
  action of the screen on the right, then the status chip and the panel
  toggles.
- The composer: a floating card, 18 px corners, one pixel border, no shadow,
  on a gradient scrim, at most 800 px wide. The body holds the text; the
  toolbar has a settings row (the engine, the model and the effort) above a
  row with the attachment button and the 36 px stop/send circle.
- The transcript: at most 3xl wide and centred; the person's message is a
  right-aligned rounded bubble; the answer is plain text; a tool step is a
  left rail with a verb and the file; the progress panel above the composer
  reads "Progress · N".
- The settings: a hub page of cards, grouped into Workspace and Global, with
  a grouped navigation on the left. The cards open the screens: Preferences,
  Permissions, Library, Advanced, Engines, Ollama, Appearance and Voice &
  avatar.
- The screens: Dashboard, Sessions, Projects, Board, Automations, Library,
  Tools & MCP and the settings. A screen that has no real data shows the
  OpenWork empty card: an icon, a headline, a line of explanation and one
  action.
- The design tokens are OpenWork's: the slate scale, the `dls-*` layer, the
  16 px and 24 px radii, a 13 px body and a near-black accent. The teal of
  the earlier mockup is gone.
- XELOXY keeps its own identity and its own screens: the avatar stage, the
  dual engine (Rig and OpenCode), the Kanban board, the MCP manager, the
  providers, the local profile and the approval gate.
- The avatar lives in the right panel: the full face when the panel is
  expanded, a small tile when it is collapsed. It is never removed.

17. WHAT IS DELIBERATELY NOT TAKEN FROM OPENWORK
OpenWork can migrate an OpenCode V1 chat history to V2. XELOXY has two
engines, not two versions of one engine, so that whole family of surfaces is
excluded: the upgrade notice toast, the "Upgrade chats?" consent dialog, the
migration progress dialog, the "Migrating chats to OpenCode v2" banner, the
"Stop tasks and switch" engine-switch prompt, the Settings -> Advanced
"OpenCode v1 / OpenCode v2 (preview)" selector, the command-palette entries
`opencode.switch-v1`, `opencode.switch-v2` and `opencode.migrate-v2`, and the
"Upgraded to OpenCode v2" toast. XELOXY's engine switch is a choice between
Rig and OpenCode and never a version migration. The eval browser, the
OpenWork Cloud sign-in, the organisation picker and the cloud account panels
are excluded as well: XELOXY has a local profile and every byte stays on this
machine.

18. THE LOCAL PROFILE
- The profile footer shows the local profile: the name the person chose, and
  "Local profile" as the second line, never a cloud account.
- The first run asks for a name and a password. The password is stored as a
  salted hash in the OS vault, never in the config file and never in the
  browser.
- The sign-in screen is local: the profile name and the password, with the
  app usable offline. There is no cloud sign-in and no sign-in code.
- Everything the app stores, the conversations, the board, the settings, the
  providers, stays in the profile directory on this machine.

# XELOXY UI spec

Version 2. This version replaces the earlier spec and matches the interactive reference file `docs/ui-reference/XELOXY_UI_REFERENCE.html`. Wherever the old text and this text disagree, this text wins.

## 0. Authority and how to use this document

- The reference file is the law for structure, layout, spacing, copy, states and interactions. Open it in a browser and click through every screen, popover and modal. This spec explains what the reference shows and adds the rules behind it.
- Precedence, highest first: the reference file, this spec, `docs/UI_DECISIONS.md`, `docs/openwork-ui/*` notes, earlier specs.
- A deviation from the reference is allowed only when a mechanism forces one. Each deviation gets a row in `docs/UI_DECISIONS.md` that names the constraint. A cosmetic difference (a select where the reference has a toggle, an expanded section where it is collapsed) is a defect, not a deviation.
- The reference contains sample content: names, models, servers, paths, skills, tasks, the placeholder avatar drawing. Sample content is never shipped. The real nano-cube avatar, its lip sync and the camera feature take the placeholder's place.
- The structure follows the OpenWork desktop app, read with REA and checked in the running app. No OpenWork source code, asset, string, icon, font or brand is copied or shipped, subject to `docs/openwork-ui/LICENSE_NOTE.md`. Hermes contributes features and behavior only, never UI.
- Where `docs/openwork-ui/DESIGN_TOKENS.md` holds a measured value that differs from the prototype's approximation, use the measured value and log the change.

## 1. Principles

- Every visible control works, is visibly disabled with a reason, or is hidden. A control that does nothing is a defect.
- The layout of a screen may be built before its backend. Until the backend exists, the screen shows an honest empty state or a disabled control with a reason. It never shows made-up data. The owner of each missing backend is logged in `docs/openwork-ui/UI_WIRING.md` and `docs/BACKEND_GAP_MAP.md`.
- Honest state: a status is shown only when it was proven. An error is one plain sentence with an action, never a ticked step, never an internal identifier.
- No silent fallback: any engine, model or sandbox fallback is visible in the UI and in telemetry. Nothing runs on the host when a sandbox was required.
- Local first: every byte stays on this machine unless the person chooses a provider that is remote. No account, no cloud sign-in, no telemetry, no network call without consent.
- Both engines are first class: OpenCode and Rig, chosen by the person or by capability-based Auto, with the reason on every task.
- The avatar is the differentiator and is never removed or redesigned.
- Approval first: every write, shell, network, MCP, skill-script or container action goes through the approval gate and the audit log, whichever engine or integration runs it.

## 2. Application frame

- Left sidebar, about 248 px, collapsing to icons at 800 px and below and to an overlay drawer with a menu button on very narrow windows.
- Each screen has a 48 px header: title and workspace breadcrumb on the left, the screen's main action on the right. Chat and New session also show the engine status chip, which reads `<engine> . <readiness>` (readiness is one of stopped, process_started, http_reachable, api_authenticated, model_ready, degraded, failed) and opens plain-language details: engine, provider, model, effort, voice, vision, resource use, profile path.
- Main area below the header. There is no bottom status bar; its facts live in the status chip's details.
- Right panel on Chat and New session: the avatar, 300 px wide, minimizing to a 72 px round tile that never overlaps content. Below 1100 px the panel becomes the tile.
- Popovers anchor to their trigger and close on Escape or an outside click. Modals are centered, close on Escape and the overlay, and become full-width sheets on narrow windows. Toasts are non-blocking.

## 3. Sidebar

Order from top to bottom:

1. Wordmark row: mark, XELOXY, session search (Ctrl+Shift+F), notifications bell.
2. New session (Ctrl+N), Dashboard, Automations, Board, Skills, Tools & MCP.
3. Pinned: chats pinned from any workspace. The group is hidden when nothing is pinned. A pinned chat is not repeated under its workspace.
4. Workspaces: group header with a "+" that opens the Create Workspace modal. Each workspace row shows a color dot, the name, a hover "+", a hover "..." and a chevron.
   - The chevron expands or collapses the workspace's chats. The state persists on the server side, because the shell has no stable browser storage.
   - The hover "+" opens the New session page with this workspace preselected. It creates nothing.
   - The "..." menu holds Rename, Open files (opens the file explorer for the workspace) and Remove from list. Remove never deletes files.
   - A workspace with no chats shows "No chats yet".
5. Profile footer: initial, display name, "Local profile", and a "..." that opens the account menu.

There is no Recent section and no top-level Workspaces screen. The old card page with Open, Rename and Remove buttons is removed; the workspace menu replaces it.

Chat rows: click opens the chat. Right-click, or the row's "..." button, opens the session menu with only these items: Pin session (Unpin session), Rename session, a divider, Delete session (confirmation first). The menu stays inside the window edge.

Create Workspace modal, two steps. Step one offers "Local workspace". Step two, "Pick a folder", explains what the workspace allows (read files, create and edit files with writes still asking first, work with documents in the folder), shows the chosen path or "No folder selected yet", and offers Select folder (the native Windows folder picker, any drive). Cancel and Create Workspace; Create stays disabled until a folder is chosen.

Account menu: only Settings and Log out. Log out locks the profile and returns to the local sign-in.

## 4. New session

- The pen "New session" button, Ctrl+N and a workspace's "+" all open this page. None of them creates a chat.
- Content: heading "What do you need done?", the centered composer, four starter cards (Plan a project, Write or fix code, Draft a document, Summarize a file) that only fill the composer, and a note that the session is created when the person sends.
- The composer has the attach button, the model chip, the workspace chip, the mic and the send arrow. The workspace chip lists every added workspace and "Add workspace...". A workspace's "+" preselects it.
- The chat is created only when the person presses Enter or the arrow. It is stored under the chosen workspace, titled from the first message, and opens with the transcript view. An empty send does nothing but ask for a task.
- Header: "New session . <workspace>". After creation: "<title> . <workspace>".

## 5. Chat

- Transcript, centered and at most about 760 px wide: the person's message is a right-aligned rounded bubble; the answer is plain text; activity is a quiet row of chips.
- Activity chips, driven by real engine events (OpenCode V2 event stream, Rig steps), never simulated:
  - Thought: a collapsible chip. While the model reasons it reads "Thinking..." with a shimmer. It follows Preferences, Show model reasoning.
  - Read and Edited chips carry the file name, shimmer while running, and Edited shows the real diff the agent wrote. Commands run show the command.
- Approvals appear inline as a card from the real approval gate: Allow once, Always for this project, Deny. A request left over from a previous run is shown as abandoned with a "Put it away" action.
- Streaming is shown where the engine streams (Rig). The send arrow becomes Stop while generating. Retry and Copy exist per message. Drafts persist per conversation on the server side.
- Skill use: when "Show which skills a chat used" is on, a small "Skill: <name>" chip appears for each skill that was actually loaded.
- The composer in a running chat has the attach button, one model chip, the mic and the send or stop button. There is no engine chip and no separate effort chip.

## 6. Model chip, popovers and Models window

- The chip reads `<model> . <effort>`. When the model has no effort levels it reads `<model> . Default`.
- Model popover: a search field, a Pinned section, then the other models. Each row shows a small monogram, the model name, the provider on a muted second line, a check on the selected model and Pin or Unpin. Rows come only from connected providers, and a model reachable through two providers appears once.
- Footer rows of the popover: Effort (value, shortcut, chevron; shown only when the model has levels), Engine (Auto, OpenCode, Rig; shown on the New session page only), then "Connect more providers" (goes to Settings, AI Providers) and "All models".
- Effort submenu: back arrow, the title and the model name, one line of explanation, then a plain list with a check on the current level.
- Engine submenu: Auto (picks by task, tools go to OpenCode), OpenCode (full agent with tools), Rig (in-process; says what it cannot do yet). Auto is offered only while the routing exists.
- Models window ("All models"): search, Pinned and all models, a collapsible Advanced options area with the effort levels as buttons, "Connect more providers", "My model connections" and Done.
- Effort rules: levels come from live engine metadata first (OpenCode V2 model variants where proven), then the catalogue marked unverified. A model with no levels shows no control. Changing the model re-validates the level and resets an unsupported one with a short notice. Where an engine cannot apply a level, one muted line says so inside the submenu; there is no banner. The level actually used shows in the status details and in task telemetry.
- A manual model choice is authoritative. An unavailable model shows an error and is never silently replaced.

## 7. Dashboard

- Four counters with real counts: conversations on this machine, board cards, requests waiting for you, providers connected.
- An engines card (OpenCode and Rig status) and a recent activity card filled from real events, with an empty state when there are none.
- To-do and reminders: add a task with an optional date and time and a Notification or Alarm reminder; check off, delete, snooze for five minutes, dismiss, and a test reminder. Reminders produce Windows notifications and, for alarms, a sound.
- The reminder scheduler is persisted in the profile and handles reminders that came due while the app was closed. What happens when the app is closed is stated plainly in the UI. Any background reminder service or startup entry needs the person's consent first.

## 8. Automations

- List: name, schedule, workspace, last run status, Run now, on or off switch. Empty state: "No automations yet" with one action.
- New automation: name, what it should do, workspace, repeat (once, every N minutes, daily, weekly), time, notify when finished.
- Detail page: schedule, workspace, notification setting, the unattended-runs rule, the prompt, and run history (time, status, duration, Open chat).
- Unattended runs: an action that needs approval waits for the person and sends a notification. Nothing is approved automatically. Missed runs on startup are shown, not silently replayed.
- Runs go through the normal engine, approval gate and audit log, in the chosen workspace, and each run is linked to a chat.

## 9. Board

- Trello-style: horizontal lists (default To do, In progress, Review, Done), add, rename and delete lists (delete asks first), inline add card, a filter box.
- Cards drag and drop between and within lists. A card shows its labels (text plus color), due date, checklist progress, comment count and a "Blocked by" badge while the blocking card is not in the last list.
- The card window: title, labels, description, due date, blocked-by dependency, checklist, comments, Run with agent, Delete card (confirmation first).
- Run with agent starts a real session in the workspace and links the run to the card; the run's status shows on the card. Everything persists in the board store with events and runs.

## 10. Skills

- Sidebar item and screen. Filter chips: All, Enabled, Built in, Mine, Workspace. Search. Cards with name, one-line description, source chip and an on or off switch. A detail page shows the description, source, availability, the tools the skill may ask for, usage count and the SKILL.md instructions, with Edit and Remove for skills that are not built in. Add skill: create from name, description, instructions and scope, or import from a folder with the native picker.
- A skill is a folder with SKILL.md (front matter with name and description, optional requested tools) plus optional scripts and files. Sources: built in, mine (`profile/skills`), workspace (`<workspace>/.xeloxy/skills`). Invalid front matter shows a plain error on the card.
- Built-in skills are only skills that were written, tested and cleared for redistribution. The sample skills in the reference are not shipped. The person's own skills are imported into the profile as Mine and are never bundled into the installer without an explicit review for rights and personal data.
- Both engines honor on or off and scope. A skill never grants itself permissions; its tool calls and bundled scripts go through the approval gate. Skill text is untrusted input for prompt-injection checks. Skills are never downloaded from the network without consent.

## 11. Tools & MCP

- The Library screen without Skills. Filter chips (All, Needs sign-in with a count), a name filter, refresh, and a table: Name, Kind, What it does, action. Statuses come from the supervisor: Connected, Needs sign-in, Starting, Failed with a short plain reason. Row actions follow the state: Details, Sign in, Retry, Disable.
- Details page: type, authentication, status, permissions, Sign in or Retry, Remove (with confirmation), Close.
- A collapsible "MCP settings" area holds Add MCP server. The add sheet: name (starts empty), Remote or Local toggle, a Server URL for Remote, one command line for Local, a collapsed OAuth section for Remote only (client ID, client secret stored in the vault and shown masked, scopes), Test connection, Cancel and Add always visible. There is no permissions or network row. New servers get safe defaults from the backend: no shell, no file writes, no network grants, and every call goes through the approval gate. When the Kiri integration is enabled, a Local server shows a "Run in a Kiri container" checkbox.
- The UI never claims a sandbox that does not exist. What is enforced and what is only checked at call time is stated in `docs/UI_DECISIONS.md`.

## 12. Settings

Back to app, then the groups. Included pages:

- Workspace group: Preferences (show model reasoning, auto context compaction, desktop notifications, open links in, default model and effort; no analytics), Permissions (authorized folders with a Project root badge and a native Add folder; revocable "Always allowed" grants; default for new tool requests; shell and network off until allowed), Advanced (runtime health for OpenCode and Rig, default engine, a "How agents run here" table, developer mode, local cache repair, repair and reset).
- Global group: AI Providers (status per provider, Disconnect, a Connect a provider modal with filter, On this device and Available to add, keys stored in the vault and shown masked), Ollama (status with refresh, installed models with size and an estimated VRAM fit, embedding models marked not for chat, the selected model marked), Voice & avatar (section 14), Skills (skill folders, behavior toggles), Integrations (Kiri, section 15), Appearance (theme System, Light, Dark; language; window options), Keyboard shortcuts (model shortcuts that really switch models, chat shortcuts, no conflict with Ctrl+Alt+Space), Updates (section 16).
- Profile group: Account (section 13).
- Excluded from settings: Usage, Environment, Library, Help, Cloud, organization server, cloud diagnostics, analytics, and any OpenCode V1 to V2 option.

## 13. Account, profile and lock

- Local only. First run asks for a display name and an optional password. The footer shows the name and "Local profile".
- Account page: display name, password set or change (Argon2id with a per-profile salt; the UI states what the password protects), auto-lock, Lock now, switch profile, export and import, delete profile (confirmation, and an irreversible reset only after the person agrees to it), a recovery key shown once.
- The lock is enforced by the backend, so another program on this machine cannot use the local API while the profile is locked. Each profile has its own vault entries and data folder. The password locks access to the app; provider keys stay in the operating system's credential store. The UI never claims encryption it does not have.

## 14. Avatar, voice and camera

- The avatar panel keeps the existing nano-cube face, its WebGL fallback message and its lip sync. Header: title, camera button, minimize chevron. Footer chips: Idle or Speaking, the model in use, Camera on. The stage shows real states (Idle, Listening, Thinking, Speaking) driven by real events.
- The camera button opens the consent dialog. It names the provider that will receive the frame and says whether the frame stays on this machine. The frame that will be sent is shown with a way to remove it. Grants are per session and can be withdrawn. "Keep camera frames on this device" limits vision to local models and says so when a frame is not sent.
- Voice & avatar page, same content as before with a cleaner layout: the voice stack (speech output, speech input, brain for voice, Try the voice); cloud voice providers (MiniMax, OpenAI, Groq, ElevenLabs, Deepgram, Cartesia) whose keys go to the operating system's credential store and never to a file; available voices with their real status; the Avatar section (Show the avatar, Speak the replies out loud, the WebGL note, the viseme-frames lip-sync note); the Camera section (Keep camera frames on this device with its on and off explanations). Every sentence must match how the code works.

## 15. Integrations and Kiri

- Settings, Integrations. Kiri is an optional container runtime that the person installs separately. XELOXY never downloads, installs or starts it. It shows the text name only, never the Kiri logo.
- The card shows the status (Not found, Installed and not running, Running), found by looking for the `kiri` command, its Docker context and the Docker Engine API. The enable switch stays off, with a reason, until Kiri is detected. A Download button only opens the Kiri download page in the browser. Open Kiri launches it.
- When enabled: run agent shell commands in a fresh container with only the authorized folders mounted (read-only unless the workspace allows writing), network off by default, limits and cleanup; run local MCP servers in a container; run skill scripts in a container; network and folder policy; default image; a list of containers XELOXY started (labelled `xeloxy.managed=true`) with Stop. XELOXY never touches other containers.
- A container isolates an action; it does not approve it. The approval gate runs first. If Kiri stops, a task that needs it fails visibly. It never runs on the host instead.

## 16. Updates

- Three cards: the XELOXY app (current and latest version, Check now, Download, Install and restart, check and download automatically, both off by default), the OpenCode engine (version, update mode Off, Notify me or Install when idle, Check now, Roll back, previous versions), and Rig (built-in version, updated with app releases).
- Engine manager rules: opt-in, zero update requests while off, official source over HTTPS with a pinned host and checksum, side-by-side versions, a compatibility probe in a temporary profile before activation, a health check with automatic rollback, manual rollback that restores the sidecar state backup, never switching while a task runs.

## 17. Visual system

- Dark theme by default, with a light theme. The reference CSS variables are the starting tokens: background `#0f0f12`, sidebar `#131316`, card `#18181c`, hover `#1f1f24`, divider `#26262c`, text `#ececf0`, muted text `#8b8b95`, primary button `#f2f2f5` with dark text, accent `#5ad1c8`, ok `#4cc38a`, warning `#f2b24c`, danger `#f0706b`. The light theme variables are in the reference.
- The primary button is a light pill with dark text. The accent is used sparingly: the brand mark, toggles that are on, focus rings, selected dots and avatar-related chips.
- Radii: 8 to 10 for controls, 12 for cards and popovers, 16 for modals and the composer, pills for chips. Spacing on an 8 px grid. Body 14 px, secondary 12 px, at least 4.5 to 1 contrast. One scroll region per view.
- Status colors always come with a text label. Motion is limited to the shimmer on active chips, small transitions and the avatar; honor reduced-motion settings.
- Fonts: bundle a font with its license or use the system UI font. Never load fonts, scripts, images or any asset from a remote host. Icons are drawn for XELOXY, not taken from another product.

## 18. Responsive and accessibility

- Breakpoints from the reference: at 1100 px and below the avatar panel becomes the tile; at 800 px and below the sidebar shows icons; on very narrow windows it becomes an overlay drawer. Tables stack, modals become sheets, no horizontal scrolling, touch targets at least 32 px, and the avatar tile never covers the composer.
- Test at 1920x1080, 1440x900, 1280x720, 1000x700, 800x600 and the 640x480 minimum, at 100, 125 and 150 percent scaling.
- Real buttons with labels or aria-labels, tooltips on icon-only buttons, keyboard navigation, a visible focus ring, aria-expanded on chevrons, aria-current on the active page, and a state described in text as well as color.

## 19. Excluded on purpose

OpenWork Cloud, Den, Gateway, OpenWork Models, cloud sign-in, organization pickers, billing and usage pages, telemetry and analytics, the OpenCode V1 to V2 upgrade and migration surfaces (toast, consent dialog, progress dialog, banner, engine-switch prompt, the V1 and V2 selector, the command palette entries `opencode.switch-v1`, `opencode.switch-v2`, `opencode.migrate-v2`), editing of OpenWork or OpenCode config files outside the XELOXY profile, the eval browser, Usage, Environment, Library inside Settings, Help. XELOXY's engine switch is a choice between Rig and OpenCode, never a version migration. No sample content ships.

## 20. Acceptance for every UI package

- Release-build screenshots from the real WebView2 at 1280x720, 1000x700 and 800x600 for the screens touched, with minimize and restore, empty states, an error state captured from a real failure, the approval card, the model popover and effort submenu, and a model without effort levels.
- For each reference screen, a side-by-side image: the reference rendered in a browser on the left, the real app on the right. Remaining differences are listed with their mechanism reason.
- No console errors. The UI smoke script and the dead-control crawler pass and cover the new flows: create on send, workspace chip, session menu, pin, model popover and effort, workspace modal, reminders, automation run, board drag and drop, card window, skills, integrations, voice settings, camera consent.
- Without screenshots and passing checks, a package is not done.

## 21. Honesty items

- Effort with OpenCode: apply the level through model variants where the engine exposes them and the application is proven. Where the engine cannot apply a level, say so in one muted line and in telemetry. Never imply it was applied.
- Pending approvals survive a restart, are shown again, and an abandoned request is shown as abandoned.
- Revoking a grant makes the next matching request ask again, including grants made through the sidecar's own "always" reply. If the sidecar keeps memory of a grant, revoke clears it or the UI says it cannot.
- Streaming is real only where the engine streams.

## 22. User-friendliness mandate

Within the reference's layout and visual language, add what a normal user needs, provided each addition is backed by real functionality, uses the same language, has a test or screenshot and is logged in `docs/UI_DECISIONS.md`. When unsure, choose fewer controls and more honest state.

- First: first-run setup (welcome, local profile, connect a provider, pick model and effort, live test; skippable and reopenable), empty states with one action, plain errors with Fix or Retry, message actions, sessions (new, rename, pin, delete, search), remembered window size, position, stage state and last workspace, confirmations for destructive actions, toasts, approvals badge with revocable grants.
- Next, if cheap: command palette entries for every screen and action, drag-and-drop attachments, Markdown export, "Copy diagnostics" with secrets redacted, Settings search, light theme, resource figures from the HAL, version information.
- Later: density options, extra themes, a guided tour.
- Never add: navigation to a feature that has no screen, dummy data, telemetry, displayed secrets, or anything that loosens the security rules.

## 23. Backend ownership

The source of truth is `docs/BACKEND_GAP_MAP.md`. The expected owners, to be confirmed there:

| Feature | Backend |
|---|---|
| Sessions, workspaces, pins, drafts | existing session and task stores, extended with a mandatory workspace |
| Model pins, shortcuts, effort variants | router catalogue, profile settings, engine adapters |
| Transcript activity | OpenCode V2 event stream and Rig steps, mapped to one event model |
| Reminders, automations | a persisted scheduler with Windows notifications and the engine run path |
| Board runs | board store, task engine and session creation |
| Skills | a skills loader with validation, scope and engine adapters |
| Kiri | an integration module speaking the Docker Engine API, behind the approval gate |
| Updates and engine manager | installer and engine manager with side-by-side versions |
| Local profile, lock, per-profile vault | security crate and the profile API |
| MCP OAuth | MCP crate and the vault |
| Workspace tools (Git, diff, terminal, timeline) | workspace crate and task engine |

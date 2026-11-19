# XELOXY queue status

One row per queue item, so the state of the work is readable without
reading the whole master to-do. Items 0 to 5 are the continuation queue
in `docs/MASTER_TODO.md`; items 6 to 13 are the open items recorded on
2026-11-18. Items 14 and up were added on 2026-11-20 from the master
continuity directive. Evidence for every claim lives in
`docs/CONTINUATION_AUDIT.md`, `docs/PLAN_RECHECK.md` and
`docs/UI_DECISIONS.md`.

Last updated: 2026-11-20.

| # | Item | Status | Notes |
|---|---|---|---|
| 0 | Housekeeping | DONE | Section-15 work committed with `docs/SIDECAR_ISOLATION.md`. The temporary sidecar password file on C: was deleted. The whole-history secret scan found one NVIDIA-shaped fixture in `crates/xeloxy-security/src/redact.rs`, replaced forward with a synthetic value; scrubbing the history is item 9. |
| 1 | Camera privacy and consent | DONE | Committed as `fba1424`. The consent names the provider and says whether the frames stay on this machine. The grant is per session and can be withdrawn. A frame is never written to disk, to a log or to the repository. |
| 2 | UI audit and crawler sprint | DONE | `tools/ui-crawl/crawl.js` walks every screen and reports the controls that do nothing, the ones with no accessible name and the disabled ones with no readable reason. The run of 2026-11-20 covered 20 screens and found nothing wrong. The crawler skips destructive controls and checks the connected provider set before and after, so it cannot disconnect a provider. |
| 3 | Sidecar model resolution | DONE | The sidecar is the OpenCode V2 engine and only V2. The live run answers on `nvidia/nemotron-3.5-lightning-30b-a3b` with `prompt_transport "v2"`. |
| 4 | Profile hardening | DONE | The sidecar owns its data, configuration, cache, state and home directory inside the XELOXY profile. The live sidecar's log watches no path outside the profile. |
| 5 | WP-C to WP-I | IN PROGRESS | WP-C is done for the board dependencies and the comment write; the comment read path, the board events and the runs are not. WP-D has the file explorer over bound folders (routes `/api/workspace/tree` and `/api/workspace/file`) and the 2026-11-18 pass that trimmed the conversation row menu, made drafts save and clear when their conversation is left, and raised the chat answer cap to 300 seconds. The editor, the diff view, the terminal, the Git panel, the task timeline and the approvals inbox are still to come. WP-E to WP-I are open. |
| 6 | P1: UI exactness from the reference | IN PROGRESS | The reference is law and overrides earlier UI specs. The attached file and the installed copy are the same file: 76,019 bytes, SHA-256 `D738B022…8747`. The eight main screens compare within the 0.05 % tolerance. The remaining P1 work is the directive's own overrides, listed as items 16 to 21. |
| 7 | P2: make the reference UI functional | OPEN | Follows P1. Every control works, is visibly disabled with a reason, or is hidden. The Automations screen is the clearest case: it is drawn, and there is no scheduler behind it. |
| 8 | HAL hardening | OPEN | The `/api/hal` handler runs blocking `Command::output()` calls (nvidia-smi, `ollama ps`) on the async runtime, and a hang in one of them froze the whole server on 2026-11-18. The fix is `tokio::task::spawn_blocking` for `cached_profile()` and timeouts on the blocking calls. Not blocking: a fresh process served `/api/hal` in 858 ms and the freeze did not reproduce. |
| 9 | History scrub decision | NEEDS USER | The NVIDIA-key-shaped fixture in `crates/xeloxy-security/src/redact.rs` has been in the git history since `af3f7806`. It is fixed forward; rewriting the history is irreversible and is the person's call. Rotation advice applies if that key could ever have been live. |
| 10 | Skills section | DONE | The reference arrived and settles the placement: a Skills screen in the left sidebar and a Skills page in Settings. `modules/views/skills.js` and `skillSettings()` in `modules/views/settings.js` both exist. The functional work is item 24. |
| 11 | Updated reference HTML | DONE | The attached `XELOXY_UI_REFERENCE.html` is byte-identical to the installed copy. No replacement was needed. |
| 12 | Effort as an OpenCode variant | OPEN | The effort is recorded in the run binding but the OpenCode path cannot pass it to the provider call. Proving it needs `GET /api/model` variants on the live sidecar and a usage-evidence prompt. Until then the chip's notice stays. |
| 13 | The intermittent silent exit | OPEN | `xeloxy-desktop` was observed once to exit silently with no log line. One occurrence, no reproduction; a separate look when the gate is quiet. |
| 14 | The 300 second answer delay | DONE | The V2 server ends a run with `session.execution.succeeded` and never sends `session.idle`, which is what the old code waited for. `crates/xeloxy-engine/src/client.rs` now ends the wait on the execution event and turns a failed run into an error carrying the server's reason. A live reply takes 2 seconds. |
| 15 | The frontend rebuild | DONE | The app is drawn into `#root` from one store across 24 modules under `crates/xeloxy-ui/src/assets/modules/`. The gate, the smoke test, the crawler and the visual comparison all pass on `df8539b`. |
| 16 | The session row overrides | DONE | The three-dot button is off every chat row. The hover pin and delete icons are on, and they show on pointer and on focus. The right-click menu with Pin, Rename and Delete still works, and the delete asks first. |
| 17 | The sidebar structure | DONE | The sidebar is a fixed top, a scrolling middle with a hidden scrollbar and a fixed bottom, so the profile row stays put. The separator drags between 180 and 480 pixels, the keyboard moves it too, and the width is kept in the settings and comes back after a restart. A click with no movement changes nothing. |
| 18 | The model menu in existing chats | DONE | The Engine row is drawn in an existing chat as well. The model list scrolls on its own while Effort, Engine, Connect more providers and All models stay put. The popover is anchored to the chip and clamped to the viewport. |
| 19 | The MCP detail screen | PARTLY DONE | The detail screen is a screen and not a modal, which is what the directive asks for. The Edit permissions, Sign in and Retry buttons are still toasts. |
| 20 | The avatar panel | DONE | The header carries no word "Avatar". The footer shows the model on one line, the speaking state only while the audio plays, and a Speak button that calls `/api/voice/speak` and plays what comes back. The avatar engine itself is untouched. |
| 21 | The microphone and speech | PARTLY DONE | The microphone button asks for consent, records, converts to 16 kHz mono and calls `/api/voice/transcribe`, and the transcript lands in the composer. `/api/voice/speak` plays the real audio. The live recording has not been run; it needs the person present. |
| 22 | The board checklist and comments | OPEN | Comments persist in the store but the frontend never reads `/api/board/cards/{id}`, so a posted comment vanishes from the screen on the next refresh. The checklist has no field in `UpdateCardRequest` and is not persisted at all. |
| 23 | The automations scheduler | OPEN | There is no scheduler in the Rust backend. The screen is drawn with nothing behind it. |
| 24 | The skills write path | OPEN | `GET /api/skills` reads the real folders. There is no write path, no front matter validation, no folder import and no skill security test. |
| 25 | The Kiri detection | OPEN | The Integrations page is drawn and the toggle is disabled with a reason, but the state comes from the frontend. The only real Kiri check is in the installer's stages. |
| 26 | The MCP OAuth start and the permissions editor | OPEN | The callback route exists; the start route does not, so the sign-in flow cannot be driven from the UI. |
| 27 | The model pin and session selection persistence | OPEN | The model, engine and effort live in memory. A reopened chat does not restore its selection. |
| 28 | Streaming and cancellation | OPEN | The chat request is one blocking call. The stop button clears the local state and does not cancel the run. |
| 29 | The notifications and reminders | OPEN | The to-do list persists through the settings. The Windows notification, the alarm, dismiss and snooze do not exist. |
| 30 | The licensing audit, the SBOM and the installer | OPEN | None of the three has started. The portrait redistribution question is item 33. |
| 31 | The missing documents | OPEN | `docs/UI_WIRING.md`, `docs/openwork-ui/UI_WIRING.md`, `docs/openwork-ui/COVERAGE.md`, `docs/SKILLS.md`, `docs/KIRI_INTEGRATION.md`, `docs/LICENSE_NOTE.md`, `docs/OPENWORK_EXCLUSIONS.md`, `docs/REFERENCE_ANALYSIS.md`, `docs/ARCHITECTURE.md`, `docs/BUILD_STATUS.md`, `docs/INSTALLATION.md` and `docs/THIRD_PARTY_NOTICES.md` do not exist. |
| 32 | The visual comparison coverage | OPEN | Eight screens are compared. The directive names 26 states, including the hover controls, the right-click menu, the model and effort submenus, the MCP details and add sheet, the permissions editor and the settings pages. The viewport sizes and the 100 % to 150 % scaling are not covered. |
| 33 | The avatar portrait rights | NEEDS USER | The portrait is unchanged in the development build. A licence or written permission is needed before it can go into a commercially distributed installer. |
| 34 | The Kiri live test | NEEDS USER | Kiri is not installed. XELOXY never installs it. |
| 35 | The background reminder service | NEEDS USER | No background service and no Windows startup entry has been created. Both need approval. |
| 36 | The C: cleanup | NEEDS USER | It follows a working E: install and reinstall. The old data stays until then. |
| 37 | The Ollama model discovery | OPEN | The app says Ollama is running and how many models it has, but it cannot name them, so the Ollama section lists no models. The local Ollama desktop app and its models are already on this machine. The work is item D-18 in the master to-do. |
| 38 | The brain for voice | OPEN | The Voice and avatar settings show "Brain for voice" as a fixed line. It should open the same model picker the composer uses, so the person can choose which model speaks the replies. The work is item D-19 in the master to-do. |

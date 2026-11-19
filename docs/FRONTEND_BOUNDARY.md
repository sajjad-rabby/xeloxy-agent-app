# Frontend / backend boundary audit

Audit date: 2026-11-19 · Branch `wip/phase0-2026-11-07` · HEAD at audit: `e03100e`

This document fixes the boundary of the clean frontend rebuild: what is removed,
what is preserved, and what the new frontend talks to. It is the input to
`docs/MASTER_TODO.md`.

## 1. The frontend boundary (removed and rebuilt)

Everything under `crates/xeloxy-ui/src/assets/` except the Avatar and the
vendored runtime is old frontend and is removed.

| File | Size | Fate | Reason |
| --- | --- | --- | --- |
| `assets/index.html` | 22.7 KB | **REMOVE** | Old shell: sidebar, header, old right panel, old view containers |
| `assets/styles.css` | 57.9 KB | **REMOVE** | Old theme, old layout, old avatar panel styles, old responsive rules |
| `assets/app.js` | 227.8 KB | **REMOVE** | Old monolithic app: views, state, event delegation, old avatar wiring |

The old frontend is archived in two places before removal:

- Git history — commit `8d97a8b` ("wip(ui): P1 rework snapshot before the clean
  frontend rebuild") holds the last state of all three files.
- File backup — `E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo`.

## 2. The Avatar boundary (preserved, unchanged)

| File | Size | Fate |
| --- | --- | --- |
| `assets/avatar/nanocube.js` | 35.1 KB | **KEEP** — copied forward byte-for-byte |
| `assets/avatar/portrait.jpg` | 185.3 KB | **KEEP** — copied forward byte-for-byte |
| `assets/vendor/three.module.js` | 1,243.1 KB | **KEEP** — vendored Three.js |
| `assets/vendor/three/addons/**` | 31.4 KB | **KEEP** — bloom pipeline |

Contract: `docs/AVATAR_MODULE.md`. Independent backup:
`E:\XELOXY-Rust\backups\avatar-module-20261119\`.

## 3. Rust code that serves the frontend (changed, not removed)

`crates/xeloxy-ui/src/lib.rs` embeds the frontend with `include_str!` /
`include_bytes!` and serves it over axum.

| Item | Current | Action |
| --- | --- | --- |
| `INDEX_HTML` | `include_str!("assets/index.html")` | Points at the new `index.html` |
| `APP_CSS` | `include_str!("assets/styles.css")` | Points at the new `styles.css` |
| `APP_JS` | `include_str!("assets/app.js")` | Replaced by the new module set |
| `THREE_JS`, `NANOCUBE_JS`, `PORTRAIT_JPG`, `THREE_ADDONS` | avatar + vendor | **UNCHANGED** |
| `GET /` | `index` | Unchanged |
| `GET /assets/styles.css` | `styles` | Unchanged |
| `GET /assets/app.js` | `script` | Replaced by the new module routes |
| `GET /assets/avatar/*`, `GET /assets/vendor/*` | avatar + vendor | **UNCHANGED** |
| `fallback_service(ServeDir::new("assets"))` | static fallback | Unchanged |

The new frontend is served the same way: embedded at compile time, served from
the loopback origin. No CDN, no external origin, no new runtime dependency.

## 4. The backend boundary (preserved in full)

All 19 crates stay. Nothing in this list is deleted, rewritten, or "cleaned up"
as part of the frontend rebuild:

`xeloxy-core`, `xeloxy-hal`, `xeloxy-router`, `xeloxy-voice`, `xeloxy-vision`,
`xeloxy-engine`, `xeloxy-mcp`, `xeloxy-connectors`, `xeloxy-memory`,
`xeloxy-py`, `xeloxy-migrate`, `xeloxy-security`, `xeloxy-tasks`,
`xeloxy-workspace`, `xeloxy-ui` (API side), `xeloxy`, `xeloxy-desktop`,
`xeloxy-installer`, `xeloxy-rig`.

### API surface the new frontend uses

~100 routes are already registered in `crates/xeloxy-ui/src/lib.rs`. The new
frontend consumes them; it does not replace them.

| Area | Routes |
| --- | --- |
| Status / hardware | `/api/status`, `/api/hal`, `/api/hardware`, `/api/hardware/camera`, `/api/hardware/microphone` |
| Providers / models | `/api/providers`, `/api/providers/connect`, `/api/providers/disconnect`, `/api/providers/discover`, `/api/models`, `/api/models/select`, `/api/engine/select` |
| Chat / sessions | `/api/chat`, `/api/sessions` (GET/POST), `/api/sessions/{id}` (GET/PATCH/DELETE), `/api/sessions/{id}/messages` |
| Workspaces / files | `/api/workspaces`, `/api/workspace/tree`, `/api/workspace/file`, `/api/workspace/pick-folder`, `/api/workspace/reveal`, `/api/settings/workspaces*` |
| Voice / vision | `/api/voices`, `/api/voice/speak`, `/api/voice/transcribe`, `/api/vision/*` |
| MCP | `/api/mcp/servers` (GET/POST), `/api/mcp/servers/update`, `/remove`, `/test`, `/allow-address`, `/credentials`, `/credentials/remove`, `/api/mcp/servers/{id}/oauth/start`, `/api/mcp/oauth/callback`, `/api/mcp/permissions` |
| Profile / auth | `/api/profile` (GET/POST), `/api/profile/signin`, `/api/profile/password` |
| Approvals / security | `/api/approvals`, `/api/approvals/{id}`, `/api/approvals/{id}/dismiss`, `/api/approvals/grants`, `/api/approvals/revoke` |
| Board | `/api/board`, `/api/board/cards*`, `/api/board/comments*`, `/api/board/dependencies`, `/api/board/columns*` |
| Settings / engines | `/api/settings` (GET/POST), `/api/engines`, `/api/engines/update-mode` |
| Skills | `/api/skills` (GET) |
| Connectors | `/api/connectors`, `/api/connectors/slack/*` |
| Memory / migration | `/api/memory*`, `/api/migration/*` |
| Usage / breakers | `/api/usage*`, `/api/breakers*` |
| Live events | `/api/events` (SSE) |

### Gaps already visible in the route table

These are recorded here for `docs/BACKEND_GAP_MAP.md` (Phase 7) and are **not**
worked on until the new UI is visually complete:

- No automation/schedule routes (the reference's Automations screen).
- No notification/reminder routes (the reference's to-do reminders and alarms).
- No Kiri/integration detection routes (the reference's Integrations page).
- No dashboard aggregate route (the reference's Dashboard composes several).
- No model-pin / shortcut routes visible in the table (may live inside settings).

## 5. The desktop shell (preserved)

`crates/xeloxy-desktop/src/main.rs` — Tauri shell that binds a loopback port,
starts the UI server, and points the webview at it. It also owns the hardware
permission gate: the webview may only open the camera or microphone when the
backend gate allows it and the request comes from the app's own origin. This is
a security control and is **not** touched by the frontend rebuild.

## 6. New frontend asset layout (planned)

```
crates/xeloxy-ui/src/assets/
  index.html          the shell, matching the reference structure
  styles.css          the reference's CSS, verbatim tokens and rules
  app.js              entry point: boot, routing, event wiring
  modules/
    state.js          one store, one shape, explicit updates
    api.js            the only place that talks to /api
    dom.js            tiny helpers (el, on, clear)
    views/            one module per screen
      new-session.js  chat.js  dashboard.js  automations.js
      board.js        skills.js  tools.js  settings.js
    components/       composer, model-popover, workspace-menu, session-menu,
                      account-menu, avatar-panel, modal, toast
    avatar.js         the adapter around the preserved nanocube module
    fixtures.js       development-only sample data, never loaded in release
```

The reference's CSS is copied verbatim; the reference's JavaScript is split by
view and its prototype state is replaced by the real store. The rendered result
must match the reference exactly.

## 7. Removal rules

- The old `index.html`, `styles.css` and `app.js` are deleted from the repo.
- No old CSS rule survives into the new stylesheet.
- No old view function, event handler, or state field survives into the new
  modules.
- The Avatar module and the vendored runtime are the only old frontend files
  that remain, and they remain byte-identical.

# app-dist: REA evidence extract

- evidence id: `ev_8cb71c37a23164dadc6b8ef320d8f185fa092386507a09aa8b24916f9c2cad17`
- provider: REA JavaScript application analyzer 1
- format: directory
- root sha256: `e8dbf50896148eec6d57c9353a208329bd0ef8b19a6dc4a80e98c8ecbd025190`
- local path: `C:\Users\Sajjad\AppData\Local\Programs\@openworkdesktop\resources\app-dist`
- graph nodes: 1520
- inventory manifest: `agm_1ae29400643c56b885f29a7bff6b685ea3f2ec203b29b142dbe98882bee2403c`
- integrity contradictions: 0

## Node kinds

| kind | count |
|---|---|
| javascript-module | 1041 |
| javascript-asset | 374 |
| endpoint | 74 |
| storage | 25 |
| javascript-chunk | 3 |
| artifact | 2 |
| electron-renderer | 1 |

## Electron entrypoint

- declared `index.html`, resolved `index.html`, status resolved

## Storage keys (16)

| namespace | key | mechanism |
|---|---|---|
| local-storage | `openwork_mode_pref` | call:window.localStorage.removeItem |
| local-storage | `openwork.acknowledgedProviders` | call:window.localStorage.getItem |
| local-storage | `openwork.debug.disableLogger` | call:window.localStorage.getItem |
| local-storage | `openwork.debug.enableLoggerInProd` | call:window.localStorage.getItem |
| local-storage | `openwork.debug.profiler` | call:window.localStorage.getItem |
| local-storage | `openwork.debug.profilerOverlay` | call:window.localStorage.setItem |
| local-storage | `openwork.debug.renderOverlay` | call:window.localStorage.setItem |
| local-storage | `openwork.developerMode` | call:window.localStorage.getItem |
| local-storage | `openwork.modelChoice.explicit` | call:window.localStorage.setItem |
| local-storage | `openwork.orgOnboardingSeen` | call:window.localStorage.removeItem |
| local-storage | `openwork.preferences` | call:window.localStorage.setItem |
| local-storage | `openwork.seenProviderIds` | call:window.localStorage.getItem |
| local-storage | `openwork.server.active` | call:window.localStorage.setItem |
| local-storage | `openwork.server.list` | call:window.localStorage.setItem |
| local-storage | `openwork.server.token` | call:window.localStorage.getItem |
| local-storage | `openwork.server.urlOverride` | call:window.localStorage.getItem |

## URL and path endpoints (20)

| key | mechanism | source |
|---|---|---|
| `/` | property:path | `assets/app-wParlLfH.js` |
| `/activity` | property:path | `assets/app-wParlLfH.js` |
| `/apps` | property:path | `assets/app-wParlLfH.js` |
| `/apps/:appId` | property:path | `assets/app-wParlLfH.js` |
| `/automations` | property:path | `assets/app-wParlLfH.js` |
| `/calendar` | property:path | `assets/app-wParlLfH.js` |
| `/dashboard` | property:path | `assets/app-wParlLfH.js` |
| `/dashboard/apps/:appId` | property:path | `assets/app-wParlLfH.js` |
| `/extensions/*` | property:path | `assets/app-wParlLfH.js` |
| `/onboarding` | property:path | `assets/app-wParlLfH.js` |
| `/session` | property:path | `assets/app-wParlLfH.js` |
| `/session/:sessionId` | property:path | `assets/app-wParlLfH.js` |
| `/settings/*` | property:path | `assets/app-wParlLfH.js` |
| `/settings/ai` | property:route | `assets/app-wParlLfH.js` |
| `/signin` | property:path | `assets/app-wParlLfH.js` |
| `/welcome` | property:path | `assets/app-wParlLfH.js` |
| `/workspace/:workspaceId/extensions/*` | property:path | `assets/app-wParlLfH.js` |
| `/workspace/:workspaceId/session` | property:path | `assets/app-wParlLfH.js` |
| `/workspace/:workspaceId/session/:sessionId` | property:path | `assets/app-wParlLfH.js` |
| `/workspace/:workspaceId/settings/*` | property:path | `assets/app-wParlLfH.js` |

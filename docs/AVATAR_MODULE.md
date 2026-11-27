# The Avatar module — protected, isolated contract

The Avatar is the **only** part of the old frontend that survives the clean rebuild.
Everything else in the old UI is removed. This document is the contract the new
frontend must honor so the real Avatar keeps working, with none of its old shell.

## 1. What is preserved

| File | Size | Role |
| --- | --- | --- |
| `crates/xeloxy-ui/src/assets/avatar/nanocube.js` | 35.1 KB | The avatar module: displaced portrait surface + nano-cube layer, blink/gaze/pulse, viseme-driven mouth, 2D fallback |
| `crates/xeloxy-ui/src/assets/avatar/portrait.jpg` | 185.3 KB | The portrait that carries the likeness (luminance + edge sampling) |
| `crates/xeloxy-ui/src/assets/vendor/three.module.js` | 1,243.1 KB | Vendored Three.js (no CDN dependency) |
| `crates/xeloxy-ui/src/assets/vendor/three/addons/postprocessing/*` | 28.2 KB | EffectComposer, RenderPass, UnrealBloomPass, OutputPass, MaskPass, Pass, ShaderPass |
| `crates/xeloxy-ui/src/assets/vendor/three/addons/shaders/*` | 3.2 KB | CopyShader, LuminosityHighPassShader, OutputShader |

These files are **not** rewritten during the rebuild. They are copied forward
unchanged into the new frontend's asset tree.

### Independent backup

`E:\Xeloxy Agent APP\.local\backups\xeloxy-rust-backups\avatar-module-20261119\assets\`
— 13 files, 1,492.9 KB. (Taken as
`E:\XELOXY-Rust\backups\avatar-module-20261119\assets\`; the folder moved
with the rest of the scratch area on 2026-11-27.)

Verified on 2026-11-19:

- All 13 files are byte-identical to the source (SHA-256 compared file by file).
- All 12 JavaScript modules parse as ESM (`node --check`).
- All 16 import edges resolve **inside the backup tree alone** — relative imports
  against their own importer, and the bare `three` specifier through the app's
  importmap (`"three" -> /assets/vendor/three.module.js`).
- The full repository backup at
  `E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo` also contains them.

## 2. Module API (unchanged)

```js
import { createNanoCubeAvatar, createFallbackAvatar } from "/assets/avatar/nanocube.js";

const handle = createNanoCubeAvatar({
  canvas,        // required: the visible canvas element
  container,     // optional: defaults to canvas.parentElement
  cubeBudget,    // optional: 0 = CPU-only tier (no 3D face, fallback is used)
  onLost,        // optional: called with a reason when the GPU context is lost
});
```

The handle exposes:

| Member | Meaning |
| --- | --- |
| `mode` | `"webgl"` or `"fallback"` |
| `error` | The reason, when the fallback is in use |
| `setState(name)` | Drive the animation state machine |
| `setMouth(openness, viseme)` | Drive the mouth from a real viseme frame |
| `blink()` / `gaze()` / `pulse()` | One-shot reactions |
| `stats()` | `{ ready, error, cubes, total, fps, state, dpr, reduced }` |
| `dispose()` | Release the GPU resources |

`createNanoCubeAvatar` returns `null` when WebGL is unavailable; the caller then
keeps `createFallbackAvatar(reason)`, which carries the reason so a swallowed
WebGL failure can never leave the stage blank.

### Animation states

`idle`, `listening`, `thinking`, `speaking`, `executing`, `awaiting_approval`,
`success`, `error`.

Every transition is caused by a real backend operation — never a random cycle.

## 3. Integration contract for the NEW frontend

The new UI mounts the Avatar in the reference's right-hand `.av` panel. The
reference's placeholder canvas renderer is replaced by the real module; the
reference's surrounding design (panel width, bar, footer chips, minimize
behaviour) is kept exactly as the reference defines it.

### 3.1 Mount and lifecycle

- The canvas must be **visible and laid out** when `createNanoCubeAvatar` is
  called. A WebGL context created inside a hidden or zero-height panel is
  dropped by the browser. The old code guarded this with
  `if (!stage.getBoundingClientRect().height) return;` — the new frontend must
  keep that guard and start the avatar when the panel first has a size.
- The **panel stays in the page on every screen**. It is hidden on the screens
  that do not show it, which takes it out of the layout in the same way an
  absent panel does. A canvas that leaves the document loses its WebGL
  context, so removing the panel would lose the face every time the person
  moved to another screen.
- The module is given the **canvas** as its container, not the panel around
  it. The module watches that element for visibility and stops its loop when
  it is not on screen. The panel is drawn again on every change, so watching
  the panel would leave the module looking at a panel that is no longer in
  the page, and the face would stay frozen after the first change. The canvas
  is the one element that survives a redraw.
- A lost GPU context is **recovered**: the adapter notices the loss, puts the
  reason on the panel, releases the old context and builds the face again on
  a fresh canvas. The 2D fallback stays as the last resort, for a machine
  with no WebGL at all.
- The reference's `.av.min` state (72×72 round tile) is the minimized avatar.
  It maps to the existing `stage_collapsed` setting, so the preference survives
  restarts.
- `avatar_enabled` (Settings → Voice & avatar → "Show the avatar") hides the
  panel entirely. The reference's Settings page carries the same toggle.

### 3.2 Backend events → avatar state

`GET /api/events` (SSE) delivers `{"type":"avatar_state","state":"<name>"}`.
The frontend calls `handle.setState(state)`. This is the only source of state
changes; the avatar never invents a state.

### 3.3 Voice → mouth

`POST /api/voice/speak` returns audio plus `frames[]`, each with
`{ time_ms, openness, viseme }`. The mouth follows the frames **on the audio
clock** (Web Audio `currentTime`), not on a timer, so the lips stay in step with
the sound. On playback end: `setMouth(0, "rest")` and `setState("idle")`.

### 3.4 Fallback

When WebGL is unavailable or the context is lost, the panel shows the reason
instead of an empty box. The old UI did this with `#avatar-unavailable` and
`#avatar-unavailable-reason`; the new frontend keeps the same behaviour with the
reference's panel styling.

### 3.5 Camera (backend capability preserved)

The camera is the avatar's eyes. The backend owns the consent record; the
frontend only asks and reports.

| Endpoint | Use |
| --- | --- |
| `GET /api/vision/destination` | Where a frame would go — names the provider, and whether it stays local |
| `GET /api/vision/devices` | Cameras the webview can see |
| `POST /api/vision/capture` | Start a consented capture session |
| `GET /api/vision/capture` | Capture session status |
| `POST /api/vision/frame` | Send a captured frame back to the backend |
| `POST /api/vision/analyze` | Analyze images with the selected model |

The reference's avatar bar has a camera button. It opens the reference's camera
consent modal, whose wording names the destination provider. The consent gate
itself stays in the backend — the frontend cannot bypass it.

### 3.6 Settings

`GET/POST /api/settings` carry `avatar_enabled` and `stage_collapsed`. Both are
already implemented in `crates/xeloxy-ui/src/settings_api.rs` and must keep
working with the new frontend.

## 4. What is NOT carried over

The following are removed with the old UI and must not reappear:

- The old right panel markup (`#right-panel`, `#stage-body`, `.stage-body`).
- The old avatar CSS (`.avatar-canvas`, `.avatar-unavailable`, `.right-panel`,
  `.avatar-hidden`, `.avatar-collapsed` and their rules).
- The old panel controls and their layout: `#avatar-panel-toggle`,
  `#avatar-panel-close`, the old camera button placement, the old footer.
- The old sidebar, header, and every other old shell element.

The reference defines the Avatar's surroundings: the `.av` panel, its bar
(`Avatar` label, camera button, minimize chevron), the canvas area, and the
footer chips (`Idle`/`Speaking`, model name, `Camera on`, `Speak (demo)`).

## 5. Backend routes that serve the Avatar

Registered in `crates/xeloxy-ui/src/lib.rs`:

| Route | Handler |
| --- | --- |
| `GET /assets/avatar/nanocube.js` | `nanocube_js` |
| `GET /assets/avatar/portrait.jpg` | `portrait_jpg` |
| `GET /assets/vendor/three.module.js` | vendored Three.js |
| `GET /assets/vendor/three/addons/**` | vendored addons |

These routes stay as they are. The new frontend requests the same URLs.

## 6. Acceptance criteria for Phase 1

- [x] Avatar implementation identified (module, portrait, vendored runtime).
- [x] Isolated, independently backed-up copy exists and is byte-identical.
- [x] Backup verified to work standalone (syntax + import graph).
- [x] Integration contract written (mount, lifecycle, events, voice, fallback, camera, settings).
- [x] Old shell explicitly excluded from the carry-over.
- [ ] Real Avatar renders in the new reference panel (verified in Phase 6 visual verification).
- [ ] Avatar state events and viseme mouth verified against the live backend (Phase 8 integration).

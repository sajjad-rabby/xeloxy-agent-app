/* The adapter around the preserved nano-cube avatar.

   The module itself is not changed. This file only mounts it in the
   reference's panel, keeps it alive while the panel is on screen, and gives
   the rest of the app a small, stable surface to talk to.

   The canvas is kept across draws. A new canvas would lose the WebGL
   context, and the face would blink on every change in the interface. The
   panel stays in the page for the same reason: a canvas that leaves the
   document loses its context for good, and the face would be rebuilt every
   time the person moved to another screen.

   See docs/AVATAR_MODULE.md. */

import { createNanoCubeAvatar } from "/assets/avatar/nanocube.js";
import { state } from "./state.js";

let handle = null;
let canvas = null;

/* The GPU context went away and the face has not come back yet. */
let lost = false;
let lostReason = "";
let recovery = 0;

/* The page is going away. A GPU context that is lost while the window is
   closing is not a failure, so it is not reported as one. */
let unloading = false;
if (typeof window !== "undefined") {
  window.addEventListener("beforeunload", () => {
    unloading = true;
  });
  window.addEventListener("pagehide", () => {
    unloading = true;
  });
}

/* Show the reason instead of an empty panel. */
function showFallback(reason) {
  const notice = document.querySelector("#avatar-fallback");
  if (!notice) return;
  notice.textContent = reason || "The 3D avatar is unavailable on this machine.";
  notice.hidden = false;
}

/* The face is back: the notice goes away with it. */
function hideFallback() {
  const notice = document.querySelector("#avatar-fallback");
  if (notice) notice.hidden = true;
}

/* Give the GPU context back. A canvas that keeps a lost context holds a
   slot that the browser will not hand to the next face. */
function releaseContext(target) {
  try {
    const gl = target.getContext("webgl2") || target.getContext("webgl");
    gl?.getExtension("WEBGL_lose_context")?.loseContext();
  } catch {
    /* The context is already gone. */
  }
}

/* The GPU context can go away when the machine changes graphics hardware or
   when the browser reclaims it. The face is rebuilt on a fresh canvas
   rather than leaving the panel on the fallback for good. */
function scheduleRecovery(reason) {
  if (recovery) return;
  recovery = setTimeout(() => {
    recovery = 0;
    if (!lost || unloading) return;
    const old = canvas;
    if (!old) return;
    const fresh = old.cloneNode(false);
    old.replaceWith(fresh);
    releaseContext(old);
    handle = null;
    canvas = null;
    lost = false;
    ensureAvatar();
    if (lost) showFallback(reason || "the GPU context was lost");
  }, 800);
}

/* Build the face. A WebGL context created inside a hidden or zero-height
   panel is dropped by the browser, so the avatar is only built once the
   panel has a size. */
export function ensureAvatar() {
  const current = document.querySelector("#av");
  if (!current) return;

  /* The face is already on this canvas. The panel is drawn again on every
     change, so the notice is put back only when the face is really gone. */
  if (handle && current === canvas) {
    if (lost) showFallback(lostReason);
    else hideFallback();
    return;
  }

  /* The panel was rebuilt with a new canvas: the old face goes with it. */
  if (handle) {
    handle.dispose?.();
    handle = null;
    canvas = null;
  }

  if (!current.getBoundingClientRect().height) return;

  canvas = current;
  lost = false;
  lostReason = "";
  handle = createNanoCubeAvatar({
    canvas: current,
    /* The canvas is what the module watches for visibility, and the canvas
       is the one element that survives a redraw. The panel around it is
       drawn again every time, so watching the panel would leave the module
       looking at a panel that is no longer in the page, and the face would
       stop moving after the first change. */
    container: current,
    onLost: (reason) => {
      /* The window is closing: the context goes with it. */
      if (unloading) return;
      lost = true;
      lostReason = reason || "the GPU context was lost";
      showFallback(lostReason);
      scheduleRecovery(lostReason);
    },
  });

  if (handle && handle.mode === "webgl") {
    /* Only the 3D hologram choice shows this canvas. Another avatar choice
       keeps it hidden so it cannot cover that avatar. */
    current.hidden = state.avStyle !== "hologram";
    hideFallback();
  } else if (state.avStyle === "hologram") {
    showFallback(handle?.error || "the 3D avatar is unavailable on this machine.");
  } else {
    hideFallback();
  }
}

export function setAvatarState(name) {
  handle?.setState?.(name);
}

export function setAvatarMouth(openness, viseme) {
  handle?.setMouth?.(openness, viseme);
}

export function avatarStats() {
  return handle?.stats?.() || null;
}

/* The adapter around the preserved nano-cube avatar.

   The module itself is not changed. This file only mounts it in the
   reference's panel, keeps it alive while the panel is on screen, and gives
   the rest of the app a small, stable surface to talk to.

   The canvas is kept across draws. A new canvas would lose the WebGL
   context, and the face would blink on every change in the interface.

   See docs/AVATAR_MODULE.md. */

import { createNanoCubeAvatar, createFallbackAvatar } from "/assets/avatar/nanocube.js";

let handle = null;
let canvas = null;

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

/* Build the face. A WebGL context created inside a hidden or zero-height
   panel is dropped by the browser, so the avatar is only built once the
   panel has a size. */
export function ensureAvatar() {
  const current = document.querySelector("#av");
  if (!current) return;

  /* The face is already on this canvas. */
  if (handle && current === canvas) return;

  /* The panel was rebuilt with a new canvas: the old face goes with it. */
  if (handle) {
    handle.dispose?.();
    handle = null;
    canvas = null;
  }

  if (!current.getBoundingClientRect().height) return;

  canvas = current;
  handle = createNanoCubeAvatar({
    canvas: current,
    container: current.parentElement,
    onLost: (reason) => {
      /* The window is closing: the context goes with it. */
      if (unloading) return;
      handle = createFallbackAvatar(reason || "the GPU context was lost");
      showFallback(reason || "the GPU context was lost");
    },
  });

  if (handle && handle.mode === "webgl") {
    current.hidden = false;
  } else {
    showFallback(handle?.error || "the 3D avatar is unavailable on this machine.");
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

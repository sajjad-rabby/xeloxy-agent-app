/* The avatar panel.
   The panel itself is the reference's: its width, its bar, its canvas area
   and its footer are the specification. Only the canvas contents differ —
   the reference draws a placeholder face there, XELOXY draws the real
   nano-cube avatar. See docs/AVATAR_MODULE.md.

   The wrapper is the person's own correction to the reference: the header
   carries no word "Avatar", the footer is a clean status and action row
   rather than a row of chips, the model name never wraps, and the speaking
   state appears only while the speech is actually playing. */

import { state, currentModel } from "../state.js";
import { ic } from "./icons.js";
import { escapeHtml } from "../dom.js";

/* The screens that carry the panel. The rule lives here so the shell and
   the settings screen cannot drift apart. */
export function avatarVisible() {
  return (state.view === "chat" || state.view === "new") && state.t.showav;
}

/* The panel stays in the page even when the screen in front of it does not
   show it. A canvas that leaves the document loses its WebGL context, and
   the face would be rebuilt every time the person moved to another screen.
   The panel is hidden instead, which takes it out of the layout in exactly
   the way the reference's absent panel does. */
export function avatarPanel(visible = true) {
  const model = currentModel();
  const name = model?.n || "No model";
  return `<aside class="av ${state.avOpen ? "" : "min"}"${visible ? "" : " hidden"}><div class="bar"><span class="row"><button data-a="cam" aria-label="Camera" title="Camera" style="${state.camOn ? "color:var(--ac)" : ""}">${ic("cm")}</button><button data-a="avt" aria-label="Minimize">${ic("ch")}</button></span></div><canvas id="av" data-a="${state.avOpen ? "" : "avt"}"></canvas><div class="avatar-fallback" id="avatar-fallback" hidden></div><div class="ft"><div class="ft-row"><span class="ft-model" title="${escapeHtml(name)}">${escapeHtml(name)}</span>${state.speaking ? '<span class="ft-state">Speaking</span>' : ""}</div><button class="ft-btn" data-a="speak">Speak</button></div></aside>`;
}

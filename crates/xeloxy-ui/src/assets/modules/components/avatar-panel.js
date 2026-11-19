/* The avatar panel.
   The panel itself is the reference's: its width, its bar, its canvas area and
   its footer chips are the specification. Only the canvas contents differ —
   the reference draws a placeholder face there, XELOXY draws the real
   nano-cube avatar. See docs/AVATAR_MODULE.md. */

import { state, currentModel } from "../state.js";
import { ic } from "./icons.js";
import { escapeHtml } from "../dom.js";

export function avatarPanel() {
  const model = currentModel();
  return `<aside class="av ${state.avOpen ? "" : "min"}"><div class="bar"><b class="sm">Avatar</b><span class="row"><button data-a="cam" aria-label="Camera" title="Camera" style="${state.camOn ? "color:var(--ac)" : ""}">${ic("cm")}</button><button data-a="avt" aria-label="Minimize">${ic("ch")}</button></span></div><canvas id="av" data-a="${state.avOpen ? "" : "avt"}"></canvas><div class="avatar-fallback" id="avatar-fallback" hidden></div><div class="ft"><span class="chip">${state.speaking ? "Speaking" : "Idle"}</span><span class="chip">${escapeHtml(model?.n || "No model")}</span>${state.camOn ? '<span class="chip" style="color:var(--ac)">Camera on</span>' : ""}<button class="chip" data-a="speak">Speak</button></div></aside>`;
}

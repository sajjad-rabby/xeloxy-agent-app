/* The model list, shared by the composer picker and the "All models" sheet.

   The models are grouped under the provider that serves them, so the local
   models are found under "Ollama" instead of at the bottom of one long run
   of cloud models. The local providers come first, because the local models
   are the ones that are easiest to miss.

   Each model carries the mark of its own family, not the mark of the
   provider that happens to serve it. */

import { state } from "./state.js";
import { ic } from "./components/icons.js";
import { escapeHtml } from "./dom.js";
import { modelMark } from "./model-marks.js";

/* The line under the model's name: what the caller says, or the provider
   when the caller says nothing. */
function noteFor(model, note) {
  if (typeof note === "function") return note(model);
  return note || model.p;
}

/* One model in the list. The action is the one that picks the model, and
   the note is the line under the name when it says something other than
   the provider. The selected id is the one that carries the tick, which is
   the composer's model in the composer and the voice brain in the voice
   picker. */
export function modelRow(model, action = "pm", note = "", selected = state.model) {
  const under = noteFor(model, note);
  return `<div class="row"><button class="pr" data-a="${action}" data-v="${escapeHtml(model.id)}">${modelMark(model)}<span style="flex:1;min-width:0"><div>${escapeHtml(model.n)}</div><div class="mu sm">${escapeHtml(under)}</div></span>${model.id === selected ? ic("ck") : ""}</button>${action === "pm" ? `<button class="sm" data-a="mp" data-v="${escapeHtml(model.id)}">${state.mpin.includes(model.id) ? "Unpin" : "Pin"}</button>` : ""}</div>`;
}

/* The models under each provider, the local providers first. */
export function modelGroups(list) {
  const groups = new Map();
  for (const model of list) {
    const key = model.pid || model.p || "";
    if (!groups.has(key)) {
      groups.set(key, {
        name: model.p || "Other",
        local: !!model.local,
        models: [],
      });
    }
    groups.get(key).models.push(model);
  }
  const ordered = [...groups.values()];
  ordered.sort((a, b) => Number(b.local) - Number(a.local));
  return ordered;
}

/* The list, grouped under the provider that serves each model. */
export function modelListHtml(list, action = "pm", note = "", selected = state.model) {
  return modelGroups(list)
    .map(
      (group) =>
        `<div class="grp">${escapeHtml(group.name)}<span class="mu sm" style="margin-left:6px">${group.models.length}</span></div>${group.models.map((model) => modelRow(model, action, note, selected)).join("")}`,
    )
    .join("");
}

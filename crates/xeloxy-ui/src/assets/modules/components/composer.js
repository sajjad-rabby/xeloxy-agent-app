/* The composer and the model picker.
   The markup is the reference's, copied exactly: the chip reads
   "<model> · <effort>", the workspace chip is separate, and the model
   popover carries search, Pinned, All models, Effort and (on a new session
   only) Engine. */

import { state, currentModel, currentEffort, currentWorkspace } from "../state.js";
import { ic } from "./icons.js";
import { escapeHtml } from "../dom.js";

export function chipLabel() {
  const model = currentModel();
  return `${model?.n || "No model"} · ${currentEffort() || "Default"}`;
}

function modelRow(model) {
  return `<div class="row"><button class="pr" data-a="pm" data-v="${model.id}"><span class="logo" style="width:22px;height:22px;font-size:11px;background:var(--hv);color:var(--tx)">${escapeHtml(model.n[0] || "?")}</span><span style="flex:1;min-width:0"><div>${escapeHtml(model.n)}</div><div class="mu sm">${escapeHtml(model.p)}</div></span>${model.id === state.model ? ic("ck") : ""}</button><button class="sm" data-a="mp" data-v="${model.id}">${state.mpin.includes(model.id) ? "Unpin" : "Pin"}</button></div>`;
}

/* The model popover, with its Effort and Engine submenus. */
export function popModel() {
  const query = state.q.toLowerCase();
  const list = state.models.filter((model) => `${model.n}${model.p}`.toLowerCase().includes(query));
  const model = currentModel();
  const isNew = state.view === "new";
  const back = (title, description) =>
    `<button class="pr" data-a="popm"><span class="mu">${ic("bk")}</span><span><b>${title}</b><div class="mu sm">${escapeHtml(model?.n || "")}</div></span></button><div class="mu sm" style="padding:2px 12px 8px">${description}</div>`;

  if (state.pop.sub === "eff") {
    const efforts = model?.e || [];
    return `<div class="pop" style="left:18px;bottom:100%;width:320px">${back("Effort", "How hard the model thinks before it answers.")}${efforts
      .map(
        (effort) =>
          `<button class="pr" data-a="se" data-v="${effort}"><b style="flex:1">${effort}</b>${effort === currentEffort() ? ic("ck") : ""}</button>`,
      )
      .join("")}</div>`;
  }

  if (state.pop.sub === "eng") {
    const engines = [
      ["Auto", "Picks by task"],
      ["OpenCode", "Full agent with tools"],
      ["Rig", "In-process, text only for now"],
    ];
    return `<div class="pop" style="left:18px;bottom:100%;width:320px">${back("Engine", "Auto picks by task: tools go to OpenCode.")}${engines
      .map(
        (engine) =>
          `<button class="pr" data-a="sg" data-v="${engine[0]}"><span style="flex:1"><b>${engine[0]}</b><div class="mu sm">${engine[1]}</div></span>${state.engine === engine[0] ? ic("ck") : ""}</button>`,
      )
      .join("")}</div>`;
  }

  const pinned = list.filter((model) => state.mpin.includes(model.id));
  return `<div class="pop" style="left:18px;bottom:100%;width:380px"><input class="in" data-a="mq" placeholder="Search models…" value="${escapeHtml(state.q)}" autofocus>${pinned.length ? '<div class="grp">Pinned</div>' + pinned.map(modelRow).join("") : ""}<div class="grp">All models</div>${list
    .filter((model) => !state.mpin.includes(model.id))
    .map(modelRow)
    .join("")}<hr style="border:0;border-top:1px solid var(--ln)">${model?.e.length ? `<button class="pr" data-a="pe"><b>Effort</b><span class="sp"></span><span class="mu">${currentEffort()}</span><span class="kb">Ctrl+Alt+T</span>${ic("ch")}</button>` : ""}${isNew ? `<button class="pr" data-a="pg"><b>Engine</b><span class="sp"></span><span class="mu">${state.engine}</span>${ic("ch")}</button>` : ""}<div class="row" style="justify-content:space-between"><button class="pr mu" data-a="sub" data-v="providers" style="width:auto">Connect more providers</button><button class="pr mu" data-a="allm" style="width:auto">All models</button></div></div>`;
}

/* The composer. */
export function composer() {
  const isNew = state.view === "new";
  const workspace = currentWorkspace();
  const modelPop = state.pop && state.pop.t === "model" ? popModel() : "";
  const workspacePop =
    state.pop && state.pop.t === "wsp"
      ? `<div class="pop" style="left:260px;bottom:100%;width:260px">${state.ws
          .map(
            (item) =>
              `<button class="pr" data-a="wsel" data-v="${item.key}"><span class="dot" style="background:${item.c}"></span><span style="flex:1">${escapeHtml(item.n)}</span>${item.key === workspace?.key ? ic("ck") : ""}</button>`,
          )
          .join("")}<hr style="border:0;border-top:1px solid var(--ln)"><button class="pr" data-a="wsAdd">+ Add workspace…</button></div>`
      : "";

  return `<div class="cmp">${modelPop}${workspacePop}
<div class="cb"><textarea id="dr" placeholder="Describe your task…">${escapeHtml(state.draft || "")}</textarea><div class="row"><button data-a="T" data-v="Attach a file or use the camera" aria-label="Attach">${ic("pl")}</button><button class="chip" data-a="mdl">${escapeHtml(chipLabel())} ▾</button>${isNew ? `<button class="chip" data-a="wchip"><span class="dot" style="background:${workspace?.c || "var(--ln)"}"></span>${escapeHtml(workspace?.n || "No workspace")} ▾</button>` : ""}<span class="sp"></span><button data-a="T" data-v="Voice input" aria-label="Voice">${ic("mic")}</button><button class="pb" data-a="${state.run ? "stop" : "send"}" aria-label="${state.run ? "Stop" : "Send"}">${ic(state.run ? "sq" : "up")}</button></div></div></div>`;
}

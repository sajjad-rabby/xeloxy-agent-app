/* The composer and the model picker.
   The markup is the reference's, copied exactly: the chip reads
   "<model> · <effort>", the workspace chip is separate, and the model
   popover carries search, Pinned, All models, Effort and Engine.

   The popover is the same in a new session and in an existing chat. Only
   the model list scrolls; Effort, Engine, Connect more providers and All
   models stay in a fixed area under it, so they are always reachable. */

import { state, currentModel, currentEffort, effortLabel, currentWorkspace } from "../state.js";
import { ic } from "./icons.js";
import { escapeHtml, titleCase } from "../dom.js";
import { modelListHtml, modelRow } from "../model-list.js";
import { subagentTrackerHtml } from "../subagents.js";
import { followUpRailHtml } from "../followups.js";
import { computerClusterHtml } from "../computer.js";

export function chipLabel() {
  const model = currentModel();
  return `${model?.n || "No model"} · ${effortLabel()}`;
}

/* The model popover, with its Effort and Engine submenus. */
export function popModel() {
  const query = state.q.toLowerCase();
  const list = state.models.filter((model) => `${model.n}${model.p}`.toLowerCase().includes(query));
  const model = currentModel();
  const back = (title, description) =>
    `<button class="pr" data-a="popm"><span class="mu">${ic("bk")}</span><span><b>${title}</b><div class="mu sm">${escapeHtml(model?.n || "")}</div></span></button><div class="mu sm" style="padding:2px 12px 8px">${description}</div>`;

  if (state.pop.sub === "eff") {
    const efforts = model?.e || [];
    return `<div class="pop pop-model" data-pop="model" style="width:320px">${back("Effort", "How hard the model thinks before it answers.")}<div class="pop-list">${efforts
      .map(
        (effort) =>
          `<button class="pr" data-a="se" data-v="${escapeHtml(effort)}"><b style="flex:1">${escapeHtml(titleCase(effort))}</b>${effort === currentEffort() ? ic("ck") : ""}</button>`,
      )
      .join("")}</div></div>`;
  }

  if (state.pop.sub === "eng") {
    const engines = [
      ["Auto", "Picks by task"],
      ["OpenCode", "Full agent with tools"],
      ["Rig", "In-process, text only for now"],
    ];
    return `<div class="pop pop-model" data-pop="model" style="width:320px">${back("Engine", "Auto picks by task: tools go to OpenCode.")}<div class="pop-list">${engines
      .map(
        (engine) =>
          `<button class="pr" data-a="sg" data-v="${engine[0]}"><span style="flex:1"><b>${engine[0]}</b><div class="mu sm">${engine[1]}</div></span>${state.engine === engine[0] ? ic("ck") : ""}</button>`,
      )
      .join("")}</div></div>`;
  }

  const pinned = list.filter((model) => state.mpin.includes(model.id));
  const rest = list.filter((model) => !state.mpin.includes(model.id));
  return `<div class="pop pop-model" data-pop="model" style="width:380px"><input class="in" data-a="mq" placeholder="Search models…" value="${escapeHtml(state.q)}" autofocus><div class="pop-list">${pinned.length ? '<div class="grp">Pinned</div>' + pinned.map(modelRow).join("") : ""}${modelListHtml(rest)}</div><div class="pop-actions">${model?.e.length ? `<button class="pr" data-a="pe"><b>Effort</b><span class="sp"></span><span class="mu">${effortLabel()}</span><span class="kb">Ctrl+Alt+T</span>${ic("ch")}</button>` : ""}<button class="pr" data-a="pg"><b>Engine</b><span class="sp"></span><span class="mu">${state.engine}</span>${ic("ch")}</button><div class="row" style="justify-content:space-between"><button class="pr mu" data-a="sub" data-v="providers" style="width:auto">Connect more providers</button><button class="pr mu" data-a="allm" style="width:auto">All models</button></div></div></div>`;
}

/* The composer. */
export function composer() {
  const isNew = state.view === "new";
  const workspace = currentWorkspace();
  const modelLabel = escapeHtml(chipLabel());
  const folderLabel = escapeHtml(workspace?.n || "No workspace");
  const modelPop = state.pop && state.pop.t === "model" ? popModel() : "";
  const workspacePop =
    state.pop && state.pop.t === "wsp"
      ? `<div class="pop fx" data-pop="workspace" style="width:260px">${state.ws
          .map(
            (item) =>
              `<button class="pr" data-a="wsel" data-v="${escapeHtml(item.key)}"><span class="dot" style="background:${escapeHtml(item.c)}"></span><span style="flex:1">${escapeHtml(item.n)}</span>${item.key === workspace?.key ? ic("ck") : ""}</button>`,
          )
          .join("")}<hr style="border:0;border-top:1px solid var(--ln)"><button class="pr" data-a="wsAdd">+ Add workspace…</button></div>`
      : "";

  /* The camera preview lives in the composer, so it is on every screen that
     can send a message. The stream is reattached after each draw. */
  const camera = state.camOn
    ? `<div class="cd pad" style="margin-bottom:8px"><div class="row"><b>Camera</b><span class="sp"></span><button class="ol" data-a="attach">Attach frame</button><button class="ol" data-a="cam">Turn off</button></div><video id="cam-preview" autoplay playsinline muted style="width:100%;max-height:200px;background:#000;border-radius:8px;margin-top:8px"></video>${state.pendingFrame ? '<div class="mu sm" style="margin-top:6px">A frame is attached to your next message.</div>' : ""}</div>`
    : "";

  /* The desktop computer controls sit above the other rails: taking the
     computer over is a bigger decision than watching a child agent, so it
     is read first. The cluster is empty in a browser tab, where there is
     no desktop shell to ask. */
  const computer = computerClusterHtml(state.computer);

  /* Child agents sit in one quiet rail immediately above the composer. It
     stays out of the transcript and keeps the controls the person needs
     while a parent run is still working. */
  const tracker = subagentTrackerHtml(state.subagents || [], {
    expanded: state.subagentsExpanded !== false,
    stopping: state.subagentStopping || {},
  });
  const followups = followUpRailHtml(state.queueItems || []);

  /* While a turn is working, the composer offers the two safe ways to add
   * context. OpenCode steers the active turn in place; Rig stops the turn
   * and continues with the new message. The button says which one it is. */
  const rigActive = (state.activeEngine || "").toLowerCase() === "rig";
  const followUpControls = state.run
    ? `<button type="button" class="fu-mode" data-a="send" data-v="queue" title="Queue this follow-up until the current turn finishes">Queue</button><button type="button" class="fu-mode" data-a="send" data-v="steer" title="${rigActive ? "Stop the current turn and continue with this message" : "Send this into the active OpenCode turn"}">${rigActive ? "Continue" : "Steer"}</button><button type="button" class="pb sq" data-a="stop" aria-label="Stop the current turn">${ic("sq")}</button>`
    : `<button type="button" class="pb sq" data-a="send" aria-label="Send">${ic("up")}</button>`;

  return `<div class="cmp">${modelPop}${workspacePop}${camera}${computer}${tracker}${followups}
<div class="cb">
  <textarea id="dr" aria-label="Describe your task" data-conversation="${escapeHtml(state.cur || "__new__")}" placeholder="Describe your task…">${escapeHtml(state.draft || "")}</textarea>
  <div class="row cmp-controls">
    <button type="button" class="ib" data-a="attach" data-v="Attach a camera frame" aria-label="Attach" title="Attach a camera frame">${ic("pl")}</button>
    <button type="button" class="chip" data-a="mdl" aria-expanded="${!!modelPop}" title="${modelLabel}">${ic("stack")}<span>${modelLabel}</span>${ic("down")}</button>
    ${isNew ? `<button type="button" class="chip" data-a="wchip" aria-expanded="${!!workspacePop}" title="${folderLabel}">${ic("folder")}<span>${folderLabel}</span>${ic("down")}</button>` : ""}
    <span class="sp"></span>
    <button type="button" class="ib" data-a="${state.listening ? "micstop" : "mic"}" aria-label="${state.listening ? "Stop recording" : "Voice input"}" title="${state.listening ? "Stop recording" : "Voice input"}">${ic(state.listening ? "sq" : "mic")}</button>
    ${followUpControls}
  </div>
</div></div>`;
}

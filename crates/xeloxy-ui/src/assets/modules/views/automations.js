/* The automations screen: the list, the create modal and the detail view. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";

const schedule = (automation) =>
  automation.type === "daily"
    ? `Every day at ${escapeHtml(automation.time)}`
    : automation.type === "weekly"
      ? `Every ${escapeHtml(automation.day)} at ${escapeHtml(automation.time)}`
      : automation.type === "interval"
        ? `Every ${escapeHtml(automation.every)} minutes`
        : `Once at ${escapeHtml(automation.time)}`;

const statusClass = (status) =>
  status === "Succeeded" ? "ok" : status === "Running" ? "" : status === "Failed" ? "er" : "wn";

const workspaceName = (id) => (state.ws.find((workspace) => workspace.key === id) || { n: "?" }).n;

/* The list and the detail view. */
export function autos() {
  if (state.autoSel) {
    const automation = state.autos.find((item) => String(item.id) === String(state.autoSel));
    if (!automation) {
      state.autoSel = 0;
    } else {
      const runs = automation.runs.length
        ? automation.runs
            .map(
              (run) =>
                `<div class="row sr" style="padding:12px 16px;border-top:0"><span style="flex:1">${escapeHtml(run.t)}</span><span class="${statusClass(run.s)}">● ${escapeHtml(run.s)}</span>${run.conversation ? `<button class="ol" data-a="chat" data-v="${escapeHtml(run.conversation)}">Open chat</button>` : ""}</div>`,
            )
            .join("")
        : '<div class="pad mu">No runs yet.</div>';

      return `<div class="hd"><button class="hb" data-a="aback">${ic("bk")} Automations</button><span class="sp"></span><button class="ol" data-a="arun" data-v="${escapeHtml(automation.id)}">Run now</button><button class="ol er" data-a="adel" data-v="${escapeHtml(automation.id)}">Delete</button></div><div class="body"><div class="wrap"><div class="row"><h1 style="margin:0;flex:1">${escapeHtml(automation.n)}</h1><button class="tg ${automation.on ? "on" : ""}" data-a="aon" data-v="${escapeHtml(automation.id)}" role="switch" aria-checked="${!!automation.on}" aria-label="Run this automation"><i></i></button></div><div class="cd pad" style="margin-top:14px">${row("Schedule", 0, schedule(automation))}${row("Workspace", 0, escapeHtml(workspaceName(automation.ws)))}${row("Notify when finished", "Windows notification", automation.nf ? "On" : "Off")}${row("Unattended runs", "Actions that need approval wait for you and notify you. Nothing is approved automatically.", "")}<div class="mu sm" style="margin-top:10px">Prompt</div><div style="margin-top:4px">${escapeHtml(automation.p)}</div></div><h3>Run history</h3><div class="cd">${runs}</div></div></div>`;
    }
  }

  const list = state.autos.length
    ? state.autos
        .map(
          (automation) =>
            `<div class="cd pad row" style="margin-bottom:10px"><button style="flex:1;min-width:0;text-align:left" data-a="asel" data-v="${escapeHtml(automation.id)}"><b>${escapeHtml(automation.n)}</b><div class="mu sm">${schedule(automation)} · ${escapeHtml(workspaceName(automation.ws))}</div></button><span class="${statusClass(automation.runs[0]?.s || "")} sm" style="flex:none;min-width:96px;text-align:right">${automation.runs[0] ? `● ${escapeHtml(automation.runs[0].s)}` : "Never run"}</span><button class="ol" data-a="arun" data-v="${escapeHtml(automation.id)}">Run now</button><button class="tg ${automation.on ? "on" : ""}" data-a="aon" data-v="${escapeHtml(automation.id)}" role="switch" aria-checked="${!!automation.on}" aria-label="Run this automation"><i></i></button></div>`,
        )
        .join("")
    : '<div class="cd pad" style="text-align:center"><b>No automations yet</b><p class="mu sm" style="margin:6px 0 14px">Run a task on a schedule, on this computer.</p><button class="pb" data-a="aadd">New automation</button></div>';

  /* The list and the detail view share one measure, so moving between them
     does not move the content sideways. */
  return `<div class="hd"><b>Automations</b><span class="sp"></span><button class="pb" data-a="aadd">New automation</button></div><div class="body"><div class="wrap">${list}</div></div>`;
}

/* The create modal. */
export function autoModal() {
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">New automation</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div class="mu sm" style="margin-top:10px">Name</div><input class="in" id="an" placeholder="e.g. Morning summary"><div class="mu sm" style="margin-top:10px">What should it do?</div><textarea class="in" id="ap" style="min-height:80px" placeholder="Describe the task"></textarea><div class="g2" style="margin-top:10px"><div><div class="mu sm">Workspace</div><select class="in" id="aw">${state.ws.map((workspace) => `<option value="${escapeHtml(workspace.key)}">${escapeHtml(workspace.n)}</option>`).join("")}</select></div><div><div class="mu sm">Repeat</div><select class="in" id="as"><option value="daily">Every day</option><option value="weekly">Every week</option><option value="interval">Every N minutes</option><option value="once">Once</option></select></div><div><div class="mu sm">Time</div><input class="in" id="at" type="time" value="09:00"></div><div><div class="mu sm">Day or interval</div><div class="row"><select class="in" id="ad"><option>Mon</option><option>Tue</option><option>Wed</option><option>Thu</option><option>Fri</option><option>Sat</option><option>Sun</option></select><input class="in" id="ae" type="number" min="1" value="60" style="width:80px"></div></div></div><label class="row" style="margin-top:12px"><input type="checkbox" id="anf" checked> Notify me when it finishes</label><p class="mu sm">Model and engine come from your defaults. Actions that need approval wait for you; nothing is approved automatically.</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="asave">Create automation</button></div></div>`;
}

/* A labelled row, the shape the reference uses throughout. */
export function row(title, description, control) {
  return `<div class="sr"><div><b>${title}</b><div class="mu sm">${description || ""}</div></div>${control || ""}</div>`;
}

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

/* Preview-only rows. They never write to the profile or the scheduler. */
const SAMPLES = [
  {
    n: "Morning standup summary",
    type: "daily",
    time: "09:00",
    ws: "This machine",
    on: true,
    last: "Succeeded",
    hint: "Summarize overnight commits and open pull requests.",
  },
  {
    n: "Weekly dependency audit",
    type: "weekly",
    day: "Mon",
    time: "10:00",
    ws: "XELOXY app",
    on: false,
    last: "Never run",
    hint: "Check outdated packages and draft a short risk note.",
  },
  {
    n: "Inbox triage",
    type: "interval",
    every: 60,
    ws: "This machine",
    on: true,
    last: "Running",
    hint: "Sort waiting approvals and flag anything blocked.",
  },
];

function statusPill(label) {
  const text = label || "Never run";
  return `<span class="page-pill ${statusClass(text)}"><i></i>${escapeHtml(text)}</span>`;
}

function autoCard(automation, { sample = false } = {}) {
  const last = sample ? automation.last : automation.runs[0]?.s || "Never run";
  const meta = sample
    ? `${schedule(automation)} · ${escapeHtml(automation.ws)}`
    : `${schedule(automation)} · ${escapeHtml(workspaceName(automation.ws))}`;
  const actions = sample
    ? `<button class="ol" data-a="aadd" title="Create your own">Use as template</button>`
    : `<button class="ol" data-a="arun" data-v="${escapeHtml(automation.id)}">Run now</button>
       <button class="tg ${automation.on ? "on" : ""}" data-a="aon" data-v="${escapeHtml(automation.id)}" role="switch" aria-checked="${!!automation.on}" aria-label="Run this automation"><i></i></button>`;
  const open = sample
    ? `<div class="auto-main"><b>${escapeHtml(automation.n)}</b><div class="mu sm">${meta}</div>${automation.hint ? `<p class="auto-hint">${escapeHtml(automation.hint)}</p>` : ""}</div>`
    : `<button class="auto-main" data-a="asel" data-v="${escapeHtml(automation.id)}"><b>${escapeHtml(automation.n)}</b><div class="mu sm">${meta}</div></button>`;

  return `<div class="cd pad row auto-row${sample ? " is-sample" : ""}">${open}${statusPill(last)}${actions}</div>`;
}

function emptyState() {
  return `<section class="page-empty">
    <div class="page-empty-icon">${ic("cl")}</div>
    <b>No automations yet</b>
    <p>Run a task on a schedule, on this computer. Model and engine follow your defaults; anything that needs approval still waits for you.</p>
    <button class="pb" data-a="aadd">${ic("pl")} New automation</button>
  </section>
  <div class="page-sample-banner"><span class="chip sm">Sample preview</span><span class="mu sm">Not saved on this computer. Create one to make it real.</span></div>
  <div class="auto-list">${SAMPLES.map((item) => autoCard(item, { sample: true })).join("")}</div>`;
}

function stats(list) {
  const on = list.filter((item) => item.on).length;
  const ran = list.filter((item) => item.runs?.length).length;
  return `<dl class="page-stats">
    <div><dt>Total</dt><dd>${list.length}</dd></div>
    <div><dt>Enabled</dt><dd>${on}</dd></div>
    <div><dt>Have run</dt><dd>${ran}</dd></div>
  </dl>`;
}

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
    ? `${stats(state.autos)}<div class="auto-list">${state.autos.map((item) => autoCard(item)).join("")}</div>`
    : emptyState();

  return `<div class="hd"><b>Automations</b><span class="sp"></span><button class="pb" data-a="aadd">${ic("pl")} New automation</button></div>
<div class="body page auto-page"><div class="wrap">
<p class="page-lead">Scheduled tasks that run on this machine. Approvals still wait for you.</p>
${list}
</div></div>`;
}

/* The create modal. */
export function autoModal() {
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">New automation</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div class="mu sm" style="margin-top:10px">Name</div><input class="in" id="an" placeholder="e.g. Morning summary"><div class="mu sm" style="margin-top:10px">What should it do?</div><textarea class="in" id="ap" style="min-height:80px" placeholder="Describe the task"></textarea><div class="g2" style="margin-top:10px"><div><div class="mu sm">Workspace</div><select class="in" id="aw">${state.ws.map((workspace) => `<option value="${escapeHtml(workspace.key)}">${escapeHtml(workspace.n)}</option>`).join("")}</select></div><div><div class="mu sm">Repeat</div><select class="in" id="as"><option value="daily">Every day</option><option value="weekly">Every week</option><option value="interval">Every N minutes</option><option value="once">Once</option></select></div><div><div class="mu sm">Time</div><input class="in" id="at" type="time" value="09:00"></div><div><div class="mu sm">Day or interval</div><div class="row"><select class="in" id="ad"><option>Mon</option><option>Tue</option><option>Wed</option><option>Thu</option><option>Fri</option><option>Sat</option><option>Sun</option></select><input class="in" id="ae" type="number" min="1" value="60" style="width:80px"></div></div></div><label class="row" style="margin-top:12px"><input type="checkbox" id="anf" checked> Notify me when it finishes</label><p class="mu sm">Model and engine come from your defaults. Actions that need approval wait for you; nothing is approved automatically.</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="asave">Create automation</button></div></div>`;
}

/* A labelled row, the shape the reference uses throughout. */
export function row(title, description, control) {
  return `<div class="sr"><div><b>${title}</b><div class="mu sm">${description || ""}</div></div>${control || ""}</div>`;
}

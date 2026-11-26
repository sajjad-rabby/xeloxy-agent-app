/* The dashboard: what is on this machine right now. */

import { state } from "../state.js";
import { escapeHtml } from "../dom.js";

const countChats = () => state.ws.reduce((total, workspace) => total + (workspace.chats || []).length, 0);
const countCards = () => state.board.reduce((total, column) => total + column.cards.length, 0);

function dueText(task) {
  return task.due
    ? new Date(task.due).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })
    : "No time";
}

export function dash() {
  const tiles = [
    [countChats(), "Conversations on this machine"],
    [countCards(), "Cards on the board"],
    [(state.approvals || []).length, "Requests waiting for you"],
    [state.prov.length, "Providers connected"],
  ];

  const engines = state.engines || {};
  const opencode = engines.opencode || { label: "Not checked", ok: false };
  const rig = engines.rig || { label: "Not checked", ok: false };

  const approvals = (state.approvals || []).length
    ? state.approvals
        .map(
          (item) =>
            `<div class="sr"><div style="flex:1"><b>${escapeHtml(item.summary || item.capability || "Permission request")}</b><div class="mu sm">${escapeHtml(item.detail || "")}${item.project ? ` · ${escapeHtml(item.project)}` : ""}${item.state === "abandoned" ? " · left over from a run that ended" : ""}</div></div>${item.state === "abandoned" ? `<button class="ol" data-a="apprd" data-v="${escapeHtml(item.id)}">Dismiss</button>` : `<button class="ol" data-a="appr" data-v="${escapeHtml(item.id)}" data-answer="once">Allow once</button><button class="ol" data-a="appr" data-v="${escapeHtml(item.id)}" data-answer="always">Always</button><button class="ol er" data-a="appr" data-v="${escapeHtml(item.id)}" data-answer="reject">Reject</button>`}</div>`,
        )
        .join("")
    : '<div class="mu sm">Nothing is waiting for you.</div>';

  const tasks = state.todos.length
    ? state.todos
        .map(
          (task) =>
            `<div class="sr"><button class="ib" data-a="tdn" data-v="${escapeHtml(task.id)}" aria-pressed="${!!task.done}">${task.done ? "☑" : "☐"}</button><div style="flex:1;${task.done ? "text-decoration:line-through;color:var(--mu)" : ""}">${escapeHtml(task.t)}<div class="mu sm">${dueText(task)}${task.type === "alarm" ? " · Alarm" : task.type === "note" ? " · Notification" : ""}${task.snoozedUntil ? " · Snoozed" : ""}</div></div><button class="ib" data-a="tdx" data-v="${escapeHtml(task.id)}" aria-label="Delete">×</button></div>`,
        )
        .join("")
    : '<div class="mu">No tasks yet.</div>';

  return `<div class="hd"><b>Dashboard</b></div><div class="body"><div class="wrap" style="max-width:980px"><div class="mu" style="margin-bottom:12px">What is on this machine right now.</div><div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:12px">${tiles
    .map((tile) => `<div class="cd pad"><b style="font-size:20px">${tile[0]}</b><div class="mu">${tile[1]}</div></div>`)
    .join("")}</div>
<div class="g2" style="margin-top:16px"><div class="cd pad"><b>Engines</b><div class="mu sm" style="margin-top:6px"><div>OpenCode <span class="${opencode.ok ? "ok" : "wn"}">● ${escapeHtml(opencode.label)}</span>${opencode.reason ? ` · ${escapeHtml(opencode.reason)}` : ""}</div><div style="margin-top:4px">Rig <span class="${rig.ok ? "ok" : "wn"}">● ${escapeHtml(rig.label)}</span>${rig.reason ? ` · ${escapeHtml(rig.reason)}` : ""}</div></div></div><div class="cd pad"><b>Recent activity</b><div class="mu sm" style="margin-top:6px">Real events only; empty until something happens.${
    state.recent && state.recent.length
      ? " " + state.recent.map((item) => escapeHtml(item)).join(" ")
      : ""
     }</div></div></div>
${(state.approvals || []).length ? `<div class="cd pad" style="margin-top:16px"><div class="row"><b>Requests waiting for you</b><span class="sp"></span><span class="mu sm">Nothing is approved automatically</span></div><div style="margin-top:8px">${approvals}</div></div>` : ""}
<div class="cd pad" style="margin-top:16px"><div class="row"><b>To-do and reminders</b><span class="sp"></span><button class="ol" data-a="tdtest">Test reminder in 5 s</button></div>
<div class="row" style="margin:12px 0;flex-wrap:wrap"><input class="in" id="tdt" placeholder="Add a task" style="flex:2;min-width:180px"><input class="in" id="tdd" type="datetime-local" style="flex:1;min-width:190px" title="When the reminder is due"><select class="in" id="tdy" style="width:150px" title="What the reminder does"><option value="note">Notification</option><option value="alarm">Alarm</option></select><button class="pb" data-a="tdadd">Add</button></div>
${tasks}
<p class="mu sm">A reminder with a time comes back as a Windows notification while XELOXY is running, and an alarm also sounds.</p></div></div></div>`;
}

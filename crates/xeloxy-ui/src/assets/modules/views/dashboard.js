/* A profile-wide view of the sessions, models and work already in the store. */
import { state, currentTheme } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";
import { landscape } from "./new-session.js";

const ranges = [7, 14, 30];
const shortDate = new Intl.DateTimeFormat("en", { month: "short", day: "numeric" });
const fullDate = new Intl.DateTimeFormat("en", { weekday: "long", month: "long", day: "numeric", year: "numeric" });
const number = (value) => value.toLocaleString();

function metrics(chatCount) {
  const cards = state.board.reduce((total, column) => total + column.cards.length, 0);
  const items = [
    ["chat", "Conversations", chatCount],
    ["bd", "Board cards", cards],
    ["shield", "Pending requests", state.approvals.length],
    ["pg", "Connected providers", state.prov.length],
  ];
  return `<dl class="dash-metrics">${items.map(([icon, label, count], i) => `
    <div class="dash-card dash-metric">
      <dt>${ic(icon)}${label}</dt><dd>${number(count)}</dd>
      ${i === 0 ? landscape : ""}
    </div>`).join("")}</dl>`;
}

/* Calendar days, not 24-hour intervals: a local day can include a DST change.
   Only creation counts. Reopening a conversation must not move it to today. */
export function conversationSeries(chats, days, now = new Date()) {
  const bins = new Map();
  for (let i = days - 1; i >= 0; i--) {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - i);
    bins.set(date.getTime(), { date, count: 0 });
  }
  for (const chat of chats) {
    if (!chat.createdAt || chat.createdAt > now.getTime()) continue;
    const day = new Date(chat.createdAt).setHours(0, 0, 0, 0);
    const bin = bins.get(day);
    if (bin) bin.count++;
  }
  return [...bins.values()];
}

function activityChart(chats, now) {
  const days = ranges.includes(state.dashboardDays) ? state.dashboardDays : 7;
  const series = conversationSeries(chats, days, now);
  const total = series.reduce((sum, day) => sum + day.count, 0);
  const step = Math.max(1, Math.ceil(Math.max(...series.map((day) => day.count)) / 4));
  const points = series.map(({ date, count }, i) => ({
    x: i * 100 / (days - 1), y: 100 - count * 100 / (4 * step),
    label: shortDate.format(date), count,
  }));
  const line = points.map(({ x, y }) => `${x},${y}`).join(" ");
  const tabs = ranges.map((n) => `<button id="dash-${n}" data-a="dashRange" data-v="${n}"
    aria-label="Last ${n} days" aria-pressed="${days === n}">${n}D</button>`).join("");
  const ticks = [0, 1, 2, 3, 4].map((i) => `<div class="dash-gridline" style="bottom:${i * 25}%"><span>${number(i * step)}</span></div>`);
  // Seven date labels on desktop, only the start, middle and end on narrow cards.
  const labels = Array.from({ length: 7 }, (_, i) => Math.round(i * (days - 1) / 6));
  const markers = points.map(({ x, y, count, label }, i) => {
    const tick = labels.indexOf(i);
    return `<span class="dash-sample" style="left:${x}%;width:${100 / (days - 1)}%;--point:${y}%">
      <span class="dash-value">${label} · ${number(count)}</span>
      ${tick >= 0 ? `<span class="dash-date${tick % 3 ? " minor" : ""}">${label}</span>` : ""}
    </span>`;
  }).join("");
  return `<section class="dash-card dash-activity">
    <div class="dash-heading">
      <h2>Conversation activity</h2>
      <div class="dash-ranges" role="group" aria-label="Activity period">${tabs}</div>
    </div>
    <div class="dash-caption" aria-live="polite">${points[0].label} – ${points.at(-1).label} · ${number(total)} new conversation${total === 1 ? "" : "s"}</div>
    <div class="dash-plot" role="img" aria-label="New conversations by day. ${points.map((p) => `${p.label}: ${p.count}`).join(", ")}">
      ${ticks.join("")}
      <svg aria-hidden="true" viewBox="0 0 100 100" preserveAspectRatio="none">
        <defs><linearGradient id="dash-area" x1="0" y1="0" x2="0" y2="1">
          <stop stop-color="currentColor" stop-opacity=".21"/><stop offset="1" stop-color="currentColor" stop-opacity=".015"/>
        </linearGradient></defs>
        ${total ? `<polygon fill="url(#dash-area)" points="0,100 ${line} 100,100"/>` : ""}
        <polyline points="${line}" vector-effect="non-scaling-stroke" stroke="currentColor" stroke-linejoin="round" stroke-width="2" fill="none"/>
      </svg>
      ${!total ? `<span class="dash-no-data">Start a conversation to see activity here.</span>` : ""}
      <div class="dash-points${days === 30 ? " dense" : ""}">${markers}</div>
    </div>
  </section>`;
}

/* This is the model catalogue, not usage or spend. The legend and the ring
   always cover the same total even when there are many connected providers. */
export function providerGroups(models) {
  const groups = new Map();
  for (const model of models) {
    const name = model.p || model.pid || "Unknown";
    const key = model.pid || name;
    if (!groups.has(key)) groups.set(key, { name, count: 0 });
    groups.get(key).count++;
  }
  const rows = [...groups.values()].sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  if (rows.length > 4) {
    const rest = rows.splice(3);
    rows.push({ name: "Other providers", count: rest.reduce((sum, row) => sum + row.count, 0) });
  }
  return rows;
}

function modelChart() {
  const total = state.models.length;
  const groups = providerGroups(state.models);
  let offset = 0;
  const arcs = groups.map(({ count }, i) => {
    const share = 100 * count / total;
    const gap = groups.length > 1 ? Math.min(.7, share / 4) : 0;
    const arc = `<circle class="dash-series-${i}" cx="60" cy="60" r="50" pathLength="100"
      stroke-dasharray="${share - gap} ${100 - share + gap}" stroke-dashoffset="${-offset}"/>`;
    offset += share;
    return arc;
  }).join("");
  return `<section class="dash-card dash-catalog">
    <div class="dash-heading"><h2>Models by provider</h2>
      <button class="ib" data-a="sub" data-v="providers" title="Manage providers" aria-label="Manage providers">${ic("insert")}</button>
    </div>
    <div class="dash-distribution">
      <div class="dash-ring">
        <svg viewBox="0 0 120 120" fill="none" stroke-width="15" aria-hidden="true">
          ${arcs || '<circle cx="60" cy="60" r="50" stroke="var(--ln)"/>'}
        </svg>
        <strong>${number(total)}</strong><span>${total === 1 ? "Model" : "Models"}</span>
      </div>
      <ul class="dash-legend">${groups.map(({ name, count }, i) => `<li class="dash-series-${i}">
        <span title="${escapeHtml(name)}">${escapeHtml(name)}</span><b>${number(count)}</b>
      </li>`).join("") || '<li class="mu">No models available</li>'}</ul>
    </div>
  </section>`;
}

function engines() {
  return `<section class="dash-card dash-engines">
    <div class="dash-heading"><h2>${ic("chip")}Engine status</h2>
      <button class="ib" data-a="sub" data-v="updates" aria-label="App and engine versions" title="App and engine versions">${ic("insert")}</button>
    </div>
    ${["OpenCode", "Rig"].map((name) => {
      const engine = state.engines[name.toLowerCase()] || {};
      const tone = engine.ok ? "ok" : engine.state === "failed" ? "er" : engine.label ? "wn" : "mu";
      const status = `<b>${name}</b><span class="dash-status ${tone}">${escapeHtml(engine.label || "Not checked")}</span>`;
      return engine.reason
        ? `<details class="dash-engine"><summary>${status}${ic("down")}</summary><p>${escapeHtml(engine.reason)}</p></details>`
        : `<div class="dash-engine">${status}</div>`;
    }).join("")}
  </section>`;
}

function approvals() {
  if (!state.approvals.length) return "";
  return `<section class="dash-card dash-wide">
    <div class="dash-heading"><h2>${ic("shield")}Requests waiting for you</h2><span class="mu sm">Nothing is approved automatically</span></div>
    ${state.approvals.map((item) => {
      const id = escapeHtml(item.id);
      const abandoned = item.state === "abandoned";
      const detail = [item.detail, item.project, abandoned && "Run ended"].filter(Boolean).join(" · ");
      return `<div class="dash-request">
        <div><b>${escapeHtml(item.summary || item.capability || "Permission request")}</b><div class="mu sm">${escapeHtml(detail)}</div></div>
        ${abandoned ? `<button class="ol" data-a="apprd" data-v="${id}">Dismiss</button>` : `
          <button class="ol" data-a="appr" data-v="${id}" data-answer="once">Allow once</button>
          <button class="ol" data-a="appr" data-v="${id}" data-answer="always">Always</button>
          <button class="ol er" data-a="appr" data-v="${id}" data-answer="reject">Reject</button>`}
      </div>`;
    }).join("")}
  </section>`;
}

function taskRow(task) {
  const title = escapeHtml(task.t);
  const id = escapeHtml(task.id);
  const due = task.due ? new Date(task.due).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }) : "";
  const meta = [due, due && (task.type === "alarm" ? "Alarm" : "Notification"), task.snoozedUntil && "Snoozed"].filter(Boolean);
  return `<div class="dash-task">
    <button class="ib" data-a="tdn" data-v="${id}" aria-label="Complete ${title}" aria-pressed="${!!task.done}"><span>${task.done ? ic("ck") : ""}</span></button>
    <div><span>${title}</span>${meta.length ? `<div class="mu sm">${escapeHtml(meta.join(" · "))}</div>` : ""}</div>
    <button class="ib" data-a="tdx" data-v="${id}" aria-label="Delete ${title}">${ic("trash")}</button>
  </div>`;
}

function tasks() {
  const draft = state.taskDraft;
  const done = state.todos.filter((t) => t.done).length;
  return `<section class="dash-card dash-tasks">
    <div class="dash-heading">
      <h2>${ic("tasks")}Tasks &amp; reminders${state.todos.length ? `<small>${done}/${state.todos.length} done</small>` : ""}</h2>
      <button class="dash-link" data-a="tdtest" title="Test reminder in 5 seconds">${ic("bell")}Test in 5s</button>
    </div>
    <form class="dash-form">
      <input class="in" id="tdt" aria-label="Task title" placeholder="Add a task…" value="${escapeHtml(draft.tdt)}">
      <input class="in" id="tdd" type="datetime-local" aria-label="Reminder time (optional)" title="Reminder time (optional)" value="${escapeHtml(draft.tdd)}">
      <select class="in" id="tdy" aria-label="Reminder type"><option value="note">Notification</option><option value="alarm" ${draft.tdy === "alarm" ? "selected" : ""}>Alarm</option></select>
      <button class="pb" type="submit" data-a="tdadd">${ic("pl")}Add</button>
    </form>
    ${state.todos.map(taskRow).join("")}
    <p class="dash-hint">Reminders run while XELOXY is open. Alarms also play a sound.</p>
  </section>`;
}

function recentActivity(chats) {
  const latest = chats.filter((chat) => chat.updatedAt > 0)
    .sort((a, b) => b.updatedAt - a.updatedAt).slice(0, 5);
  return `<section class="dash-card dash-wide dash-recent">
    <div class="dash-heading"><h2>${ic("cl")}Recent activity</h2></div>
    ${latest.map((chat) => `<button class="dash-chat" data-a="chat" data-v="${escapeHtml(chat.id)}">
      ${ic("chat")}<span>${escapeHtml(chat.t)}</span>
      <time>${escapeHtml(new Date(chat.updatedAt).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }))}</time>${ic("ch")}
    </button>`).join("")}
    ${state.recent.map((event) => `<div class="dash-event">${escapeHtml(event)}</div>`).join("")}
    ${latest.length || state.recent.length ? "" : '<p class="dash-hint">Your latest conversations will appear here.</p>'}
  </section>`;
}

export function dash() {
  const now = new Date();
  const chats = state.ws.flatMap((workspace) => workspace.chats || []);
  const next = currentTheme() === "dark" ? "light" : "dark";
  return `<header class="hd dash-header">
    <h1>Dashboard</h1><span class="sp"></span>
    <span class="dash-today">${ic("calendar")}${fullDate.format(now)}</span>
    <button class="ib" data-a="th" data-v="${next}" aria-label="Switch to ${next} theme" title="Switch to ${next} theme">${ic(next === "light" ? "sun" : "moon")}</button>
  </header>
  <div class="body dashboard">
    <div class="dash-layout">
      ${metrics(chats.length)}
      ${approvals()}
      ${activityChart(chats, now)}
      ${modelChart()}
      ${tasks()}
      ${engines()}
      ${recentActivity(chats)}
    </div>
  </div>`;
}

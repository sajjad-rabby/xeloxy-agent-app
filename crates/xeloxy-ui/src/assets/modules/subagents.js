/* Child-agent inventory for the chat composer.
 *
 * The backend is the authority on ownership, ancestry, current-turn
 * boundaries, and which earlier children remain visible. This module only
 * translates that answer into the small, dense rail XELOXY shows above the
 * composer. */

import { escapeHtml } from "./dom.js";

const STATUSES = new Set(["working", "attention", "error", "done", "stopped"]);

function statusFor(child) {
  const status = String(child?.status || "").toLowerCase();
  if (STATUSES.has(status)) return status;
  if (child?.outcome === "failed") return "error";
  if (child?.outcome === "interrupted") return "stopped";
  if (child?.outcome === "succeeded") return "done";
  return "working";
}

function number(value) {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : 0;
}

function elapsedSeconds(child, now) {
  if (child?.elapsed_seconds !== undefined) return Math.max(0, number(child.elapsed_seconds));
  if (child?.elapsed_ms !== undefined) return Math.max(0, number(child.elapsed_ms) / 1000);
  const created = number(child?.created_at || child?.created_at_ms || child?.time?.created);
  if (!created) return 0;
  return Math.max(0, (number(now) - created) / 1000);
}

function elapsedLabel(seconds) {
  const total = Math.max(0, Math.floor(seconds));
  if (total < 60) return `${total}s`;
  const minutes = Math.floor(total / 60);
  if (minutes < 60) return `${minutes}m ${total % 60}s`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h ${minutes % 60}m`;
}

/* Keep the backend's answer in one predictable shape. Unknown fields are
 * ignored, and the current turn is moved before earlier work without
 * changing the order inside either group. */
export function normalizeSubagents(payload) {
  const source = Array.isArray(payload) ? payload : payload?.children || payload?.subagents || [];
  if (!Array.isArray(source)) return [];
  const children = source
    .filter((child) => child && typeof child === "object" && child.id)
    .map((child) => ({
      id: String(child.id),
      parent_id: child.parent_id || child.parentID || "",
      agent: String(child.agent || child.name || "Agent"),
      title: String(child.title || child.task || child.description || "Sub-agent task"),
      status: statusFor(child),
      attention: child.attention || child.waiting_for || child.waitingFor || null,
      outcome: child.outcome || null,
      created_at: number(child.created_at || child.created_at_ms || child.time?.created),
      updated_at: number(child.updated_at || child.updated_at_ms || child.time?.updated),
      current_turn: child.current_turn === true || child.currentTurn === true,
      can_stop: child.can_stop !== false,
      message_count: number(child.message_count || child.messageCount),
    }));
  return [
    ...children.filter((child) => child.current_turn),
    ...children.filter((child) => !child.current_turn),
  ];
}

export function subagentSummary(children) {
  const count = (status) => children.filter((child) => child.status === status).length;
  const attention = count("attention");
  const working = count("working");
  const error = count("error");
  const settled = count("done") + count("stopped");
  return [
    attention ? { status: "attention", text: `${attention} ${attention === 1 ? "needs" : "need"} you` } : null,
    working ? { status: "working", text: `${working} working` } : null,
    error ? { status: "error", text: `${error} failed` } : null,
    settled ? { status: "done", text: `${settled} done` } : null,
  ].filter(Boolean);
}

export function subagentStatusText(child, now = Date.now()) {
  if (child?.stopping) return "Stopping";
  if (child?.status === "attention") {
    if (child.attention === "permission") return "Needs permission";
    return "Waiting for answer";
  }
  if (child?.status === "stopped") return "Stopped";
  if (child?.status === "error") return "Failed";
  if (child?.status === "done") return "Done";
  const elapsed = elapsedLabel(elapsedSeconds(child, now));
  return elapsed === "0s" ? "Working" : elapsed;
}

function rowHtml(child, options) {
  const stopping = !!options?.stopping?.[child.id];
  const status = stopping ? "working" : child.status;
  const statusText = subagentStatusText({ ...child, stopping }, options?.now);
  const canStop = child.can_stop && (status === "working" || status === "attention");
  const stopLabel = `Stop ${child.agent || "agent"}`;
  const openLabel = `Open ${child.agent || "agent"} chat`;
  return `<div class="sat-row" data-subagent-tracker-row="${escapeHtml(child.id)}" data-subagent-tracker-kind="${escapeHtml(status)}">
<button class="sat-name" data-a="subopen" data-v="${escapeHtml(child.id)}" aria-label="${escapeHtml(openLabel)}"><b>${escapeHtml(child.agent || "Agent")}</b><span>${escapeHtml(child.title || "Sub-agent task")}</span></button>
<span class="sat-status sat-status--${escapeHtml(status)}" data-subagent-tracker-status>${escapeHtml(statusText)}</span>
<span class="sat-actions"><button class="sat-action" data-a="substop" data-v="${escapeHtml(child.id)}" aria-label="${escapeHtml(stopLabel)}" ${canStop ? "" : "hidden"} ${stopping ? "disabled" : ""}>Stop</button><button class="sat-action" data-a="subopen" data-v="${escapeHtml(child.id)}" aria-label="${escapeHtml(openLabel)}">Open</button></span>
</div>`;
}

/* The rail itself. It is deliberately one quiet surface rather than a set
 * of cards, so it belongs to the composer without competing with it. */
export function subagentTrackerHtml(children, options = {}) {
  if (!children.length) return "";
  const summary = subagentSummary(children);
  const expanded = options.expanded !== false;
  const summaryText = summary.map((entry) => entry.text).join(", ");
  return `<section class="sat" data-subagent-tracker data-subagent-tracker-count="${children.length}" data-subagent-tracker-expanded="${expanded ? "true" : "false"}" aria-label="Child agents">
<button class="sat-head" data-a="subtoggle" aria-expanded="${expanded ? "true" : "false"}"><b>Agents</b><span class="sat-summary" role="status" aria-live="polite">${escapeHtml(summaryText)}</span><span class="sat-chevron" aria-hidden="true">›</span></button>
<div class="sat-list" ${expanded ? "" : "hidden"}>${children.map((child) => rowHtml(child, options)).join("")}</div>
</section>`;
}

/* A read-only transcript for the child detail sheet. */
export function subagentDetailHtml(detail) {
  if (detail?.loading) return '<div class="mu sm">Loading the child transcript…</div>';
  if (detail?.error) return `<div class="er">${escapeHtml(detail.error)}</div>`;
  const child = detail?.child || {};
  const messages = Array.isArray(detail?.messages) ? detail.messages : [];
  const rows = messages.length
    ? messages
        .map((message) => {
          const role = message.role === "user" ? "User" : message.role === "assistant" ? "Agent" : "Event";
          const content = message.content || message.text || "";
          return `<div class="sat-message sat-message--${escapeHtml(message.role || "event")}"><span class="mu sm">${escapeHtml(role)}</span><div>${escapeHtml(content)}</div></div>`;
        })
        .join("")
    : '<div class="mu sm">The child has not written a transcript yet.</div>';
  return `<div class="sat-detail"><div class="row"><b>${escapeHtml(child.agent || "Agent")}</b><span class="mu sm">${escapeHtml(child.title || "Sub-agent task")}</span></div><div class="sat-detail-status">${escapeHtml(subagentStatusText(child))}</div><div class="sat-messages">${rows}</div></div>`;
}

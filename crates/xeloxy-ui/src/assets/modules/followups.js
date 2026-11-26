/* Durable follow-ups for the chat composer.
 *
 * Rust owns admission and persistence. This module keeps the small pieces
 * of policy that the composer and the live event stream share, and renders
 * the queue the backend reports without interpreting it as an engine answer. */

import { escapeHtml } from "./dom.js";
import { ic } from "./components/icons.js";

export const DELIVERY_MODES = Object.freeze(["send", "queue", "steer"]);

export const QUEUE_EVENT_TYPES = Object.freeze([
  "queued",
  "admitted",
  "admission_unknown",
  "queued_done",
  "queue_changed",
]);

const STATUS_LABELS = {
  queued: "Waiting",
  waiting: "Waiting",
  sending: "Sending",
  admitted: "Sent",
  running: "Running",
  unknown: "Checking",
  retrying: "Retrying",
  completed: "Done",
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
};

const STATUS_ORDER = [
  "queued",
  "waiting",
  "sending",
  "unknown",
  "retrying",
  "admitted",
  "running",
  "failed",
  "cancelled",
  "completed",
  "done",
];

function normalizedDelivery(value) {
  const delivery = String(value || "send").trim().toLowerCase();
  return DELIVERY_MODES.includes(delivery) ? delivery : "";
}

/* Resolve the delivery named by a control.
 *
 * A plain Enter is "send", but it becomes "queue" while a turn is active.
 * The explicit Queue and Steer controls keep the mode they name. */
export function resolveDelivery(mode, running = false) {
  const delivery = normalizedDelivery(mode) || "send";
  return delivery === "send" && running ? "queue" : delivery;
}

/* Queue and Steer are follow-ups. Their HTTP success means that the durable
 * request was accepted, not that the parent turn produced an empty answer. */
export function isFollowUpDelivery(value) {
  const delivery = normalizedDelivery(value);
  return delivery === "queue" || delivery === "steer";
}

/* Read the backend's chat reply without confusing an accepted follow-up for
 * a finished answer. */
export function classifyChatReply(reply, requestedDelivery = "send") {
  const body =
    reply?.reply && typeof reply.reply === "object"
      ? reply.reply
      : reply && typeof reply === "object"
        ? reply
        : {};
  const requested = normalizedDelivery(requestedDelivery) || "send";
  const responseDelivery = normalizedDelivery(body.delivery);
  const delivery = responseDelivery || requested;
  const followUp =
    isFollowUpDelivery(requested) ||
    isFollowUpDelivery(delivery) ||
    body.queued === true;
  const answer = followUp
    ? ""
    : String(body.reply || body.text || body.message || "");
  return {
    accepted: Boolean(reply),
    delivery,
    followUp,
    queued: body.queued === true,
    queueItem: String(body.queue_item || ""),
    answer,
    body,
    requiresAnswer: !followUp,
    preserveActiveRun: followUp,
  };
}

/* Start the run that the backend says is active in the open conversation. */
export function applyChatStarted(target, payload) {
  const conversation = String(payload?.conversation_id || "");
  const runId = String(payload?.run_id || "");
  if (!conversation || !runId) return false;
  if (conversation !== String(target.cur || "")) return false;
  target.run = 1;
  target.runId = runId;
  target.activeEngine = String(payload?.engine || "");
  target.streamText = "";
  return true;
}

/* Clear only the run that actually finished. A late event from another run
 * must not hide the run that is active now. */
export function applyChatDone(target, payload) {
  const runId = String(payload?.run_id || "");
  if (!runId || runId !== String(target.runId || "")) return false;
  target.run = 0;
  target.runId = "";
  target.streamText = "";
  target.activeEngine = "";
  return true;
}

/* The queue events all mean the same thing to the interface: read the
 * durable queue again, but only when the event belongs to the open chat. */
export function queueRefreshTrigger(payload, openConversation) {
  const type = String(payload?.type || payload?.event || "").toLowerCase();
  const conversation = String(payload?.conversation_id || "");
  const open = String(openConversation || "");
  const known = QUEUE_EVENT_TYPES.includes(type);
  return {
    refresh: known && !!conversation && !!open && conversation === open,
    conversation,
    type,
  };
}

/* An in-flight queue read may be shared only while it belongs to the same
 * conversation and the same open-conversation generation. Reopening the same
 * conversation advances that generation, so the stale read must not be
 * reused. */
export function followUpReadCanReuse(active, requested, generation) {
  return active?.conversation === requested && active?.generation === generation;
}

/* The two durable queue actions use only local API routes. */
export function followUpItemPath(conversation, id, operation = "remove") {
  const base = `/api/sessions/${encodeURIComponent(String(conversation || ""))}/queue/${encodeURIComponent(String(id || ""))}`;
  return operation === "retry" ? `${base}/retry` : base;
}

function status(item) {
  const value = String(item?.status || item?.outcome || "queued").toLowerCase();
  if (value === "waiting") return "queued";
  if (value === "done") return "completed";
  return STATUS_LABELS[value] ? value : "queued";
}

function statusLabel(item) {
  return STATUS_LABELS[status(item)];
}

function ordered(items) {
  return [...items].sort((left, right) => {
    const a = STATUS_ORDER.indexOf(status(left));
    const b = STATUS_ORDER.indexOf(status(right));
    if (a !== b) return a - b;
    return Number(left?.created_at_ms || 0) - Number(right?.created_at_ms || 0);
  });
}

function failureReason(item) {
  const reason = item?.reason;
  if (typeof reason === "string" && reason.trim()) return reason.trim();
  const error = item?.error;
  if (typeof error === "string" && error.trim()) return error.trim();
  return "";
}

/* The quiet rail above the composer. It is one grouped surface rather than
 * a stack of cards, so the transcript remains the main object in view. */
export function followUpRailHtml(items, options = {}) {
  const list = ordered(Array.isArray(items) ? items : []);
  if (!list.length) return "";

  const rows = list
    .map((item) => {
      const id = escapeHtml(item?.id || "");
      const text = escapeHtml(item?.text || "Follow-up");
      const deliveryValue = String(item?.delivery || "queue").toLowerCase();
      const delivery = deliveryValue === "steer" ? "Steer" : deliveryValue === "send" ? "Send" : "Queue";
      const itemStatus = status(item);
      const failed = itemStatus === "failed";
      const cancelled = itemStatus === "cancelled";
      const terminal = itemStatus === "completed" || failed || cancelled;
      const reason = failureReason(item);
      const reasonMarkup =
        failed || reason
          ? `<span class="fu-reason" role="status">${escapeHtml(reason || "The follow-up failed.")}</span>`
          : "";
      const retry = failed
        ? `<button type="button" class="fu-act" data-a="qretry" data-v="${id}" aria-label="Retry this follow-up">Retry</button>`
        : "";
      const removeLabel = terminal
        ? "Remove this follow-up"
        : "Remove this queued follow-up";
      const remove = `<button type="button" class="fu-act fu-remove" data-a="qremove" data-v="${id}" aria-label="${removeLabel}">${ic("trash")}</button>`;
      return `<div class="fu-row" role="listitem" data-qid="${id}">
        <div class="fu-copy">
          <span class="fu-text" title="${text}">${text}</span>
          <span class="fu-meta"><span>${delivery}</span><span aria-hidden="true">·</span><span class="fu-status fu-${itemStatus}">${statusLabel(item)}</span></span>
          ${reasonMarkup}
        </div>
        <div class="fu-actions">${retry}${remove}</div>
      </div>`;
    })
    .join("");

  return `<section class="fu-rail" aria-label="Queued follow-ups" aria-live="polite" aria-relevant="additions text">
    <div class="fu-head"><span>Follow-ups</span><span class="fu-count">${list.length}</span></div>
    <div class="fu-list" role="list">${rows}</div>
  </section>`;
}

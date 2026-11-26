/* The desktop computer controls.
 *
 * The desktop shell answers six questions about the computer the agent is
 * working with: what it is showing, who is in the crew, taking the
 * computer over, giving it back, ending the computer session, and ending
 * the agent's turn.
 *
 * A plain browser tab has no shell to ask. Everything here checks for the
 * shell first, so the module can be loaded and called anywhere: the
 * controls simply stay hidden. The names of the four buttons are fixed,
 * and they are deliberately unlike the chat's "Stop" and the Rig's
 * "Continue": one of those stops a run and the other asks a model to carry
 * on, while these four act on the computer itself. */

import { escapeHtml } from "./dom.js";

/* The four labels the controls carry. */
export const COMPUTER_LABELS = {
  takeover: "Take over",
  giveBack: "Give back",
  stopSession: "End computer session",
  endTurn: "End agent turn",
};

/* The commands the desktop shell answers. */
export const COMPUTER_COMMANDS = {
  snapshot: "computer_snapshot",
  crew: "computer_crew",
  takeover: "computer_takeover",
  giveBack: "computer_continue",
  stopSession: "computer_stop",
  endTurn: "computer_end_turn",
};

/* The action names the delegated click handler knows. */
export const COMPUTER_ACTIONS = {
  takeover: "computertakeover",
  giveBack: "computergiveback",
  stopSession: "computerstop",
  endTurn: "computerendturn",
};

const EMPTY_MODEL = {
  available: false,
  code: "",
  message: "",
  app: "",
  paused: false,
  hasSession: false,
  window: null,
  members: [],
  busy: "",
  error: "",
  cleanupConfirmed: false,
  cleanupPending: false,
  endedTurn: false,
  runStopped: false,
  resumed: false,
  pausedSessions: 0,
};

/* Whether the page is running inside the desktop shell. */
export function desktopShellAvailable() {
  try {
    return typeof window !== "undefined" && typeof window.__TAURI__?.core?.invoke === "function";
  } catch {
    return false;
  }
}

/* A sentence the interface may show.
 *
 * The shell only ever refuses with a sentence of its own, but an error can
 * also come from the browser, and a browser error can carry anything. Only
 * a short piece of text is taken, and anything else becomes a plain
 * sentence. */
function safeMessage(error) {
  const text = typeof error === "string" ? error.trim() : "";
  if (text && text.length <= 200) return text;
  return "The computer controls could not be reached.";
}

/* Ask the desktop shell one thing.
 *
 * The answer is always an object. A browser tab has no shell to ask, and
 * the shell may refuse, so the reason is carried in the answer rather than
 * in an exception the caller has to catch. */
export async function invokeComputer(command, conversationId) {
  if (!desktopShellAvailable()) {
    return {
      ok: false,
      code: "not_available",
      message: "The computer controls are only available in the desktop app.",
      payload: null,
    };
  }
  try {
    const payload = await window.__TAURI__.core.invoke(command, { conversationId });
    return { ok: true, code: "ok", message: "", payload };
  } catch (error) {
    return { ok: false, code: "failed", message: safeMessage(error), payload: null };
  }
}

function number(value) {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : 0;
}

/* The window the broker last saw. */
function normalizeWindow(window) {
  if (!window || typeof window !== "object") return null;
  const width = number(window.width);
  const height = number(window.height);
  if (!width || !height) return null;
  return { width, height };
}

/* The crew, by name, application and state. */
function normalizeMembers(members) {
  const source = Array.isArray(members) ? members : [];
  return source
    .filter((member) => member && typeof member === "object")
    .map((member) => ({
      displayName: String(member.displayName || member.display_name || "XELOXY"),
      app: String(member.app || ""),
      state: String(member.state || ""),
    }));
}

/* The answer as the interface reads it.
 *
 * Unknown fields are ignored, and a missing answer is an answer that says
 * the controls do not apply. */
export function normalizeComputer(payload) {
  const source = payload && typeof payload === "object" ? payload : {};
  const code = String(source.code || "");
  return {
    ...EMPTY_MODEL,
    available: source.available === true,
    code,
    message: String(source.message || ""),
    app: String(source.app || ""),
    paused: source.paused === true,
    hasSession: code === "ok" || code === "partial" || code === "uncertain",
    window: normalizeWindow(source.window),
    members: normalizeMembers(source.members),
    cleanupConfirmed: source.cleanupConfirmed === true,
    cleanupPending: source.cleanupPending === true,
    endedTurn: source.endedTurn === true,
    runStopped: source.runStopped === true,
    resumed: source.resumed === true,
    pausedSessions: number(source.pausedSessions),
  };
}

/* The state the cluster shows in its own line. */
export function computerStateText(model) {
  if (!model?.available) return "";
  if (model.paused) return "You have the computer";
  if (model.code && model.code !== "ok") return model.message || "The computer is not ready";
  if (model.app) return `The agent is working in ${model.app}`;
  return "The agent has the computer";
}

/* One member of the crew. */
function crewRowHtml(member) {
  const state = member.state || "waiting";
  return `<li class="cmpt-member"><b>${escapeHtml(member.displayName)}</b><span class="cmpt-member-app">${escapeHtml(member.app)}</span><span class="cmpt-member-state cmpt-member-state--${escapeHtml(state)}">${escapeHtml(state)}</span></li>`;
}

/* The cluster of controls.
 *
 * It is one quiet surface rather than a set of cards, so it belongs to the
 * composer without competing with it. Every button is a real button, so
 * the keyboard reaches all four of them. */
export function computerClusterHtml(model) {
  if (!desktopShellAvailable()) return "";
  if (!model?.available) return "";
  const busy = !!model.busy;
  const disabled = busy || !model.hasSession ? " disabled" : "";
  const stateText = computerStateText(model);
  const members = Array.isArray(model.members) ? model.members : [];
  const crew = members.length
    ? `<ul class="cmpt-crew">${members.map(crewRowHtml).join("")}</ul>`
    : "";
  const error = model.error
    ? `<div class="cmpt-error" role="alert">${escapeHtml(model.error)}</div>`
    : "";
  const geometry = model.window
    ? `<span class="cmpt-window">${escapeHtml(String(model.window.width))} × ${escapeHtml(String(model.window.height))}</span>`
    : "";
  const note = model.cleanupPending
    ? "The computer session is still waiting for confirmed cleanup."
    : model.cleanupConfirmed
      ? "The computer session has ended."
      : "";
  const noteHtml = note ? `<div class="cmpt-note">${escapeHtml(note)}</div>` : "";
  return `<section class="cmpt" data-computer-cluster aria-label="Computer controls" aria-busy="${busy ? "true" : "false"}">
<div class="cmpt-head"><b>Computer</b><span class="cmpt-state" role="status" aria-live="polite">${escapeHtml(stateText)}</span>${geometry}</div>
${crew}
<div class="cmpt-actions"><button type="button" class="cmpt-btn" data-a="${COMPUTER_ACTIONS.takeover}" aria-label="${escapeHtml(COMPUTER_LABELS.takeover)}"${busy || model.paused || !model.hasSession ? " disabled" : ""}>${escapeHtml(COMPUTER_LABELS.takeover)}</button><button type="button" class="cmpt-btn" data-a="${COMPUTER_ACTIONS.giveBack}" aria-label="${escapeHtml(COMPUTER_LABELS.giveBack)}"${busy || !model.paused ? " disabled" : ""}>${escapeHtml(COMPUTER_LABELS.giveBack)}</button><button type="button" class="cmpt-btn" data-a="${COMPUTER_ACTIONS.endTurn}" aria-label="${escapeHtml(COMPUTER_LABELS.endTurn)}"${disabled}>${escapeHtml(COMPUTER_LABELS.endTurn)}</button><button type="button" class="cmpt-btn" data-a="${COMPUTER_ACTIONS.stopSession}" aria-label="${escapeHtml(COMPUTER_LABELS.stopSession)}"${disabled}>${escapeHtml(COMPUTER_LABELS.stopSession)}</button></div>
${noteHtml}${error}
</section>`;
}

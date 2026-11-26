/* Conversation drafts.

   A draft belongs to the conversation it was typed in. The Rust store keeps
   the durable copy; this module keeps the live copy, debounces writes, and
   keeps a newer local edit from being replaced by a slower older request. */

import { state } from "./state.js";
import { api } from "./api.js";

const NEW_DRAFT = "__new__";
const SAVE_DELAY_MS = 800;

const versions = new Map();
const persisted = new Map();
const dirty = new Set();
let timer = null;

function keyFor(conversationId) {
  return conversationId || NEW_DRAFT;
}

function storedValue(conversationId) {
  if (!conversationId) return state.newDraft || "";
  return state.drafts[conversationId] || "";
}

/* Put a value in the live store. The version changes only when the value
   really changes, so a redraw does not make an old request look stale. */
export function rememberDraft(value, conversationId = state.cur) {
  const text = value == null ? "" : String(value);
  const id = conversationId || null;
  const changed = storedValue(id) !== text;
  /* Only the open conversation owns the visible composer value. */
  if ((!id && !state.cur) || (id && id === state.cur)) state.draft = text;
  if (id) state.drafts[id] = text;
  else state.newDraft = text;
  if (id && changed) {
    versions.set(id, (versions.get(id) || 0) + 1);
    if (persisted.get(id) === text) dirty.delete(id);
    else dirty.add(id);
  }
  return changed;
}

/* Whether this conversation has a local edit that is not safely persisted. */
export function hasDirtyDraft(conversationId) {
  return !!conversationId && dirty.has(conversationId);
}

/* Put a server copy in the live store. A dirty local edit wins, because it
   is newer than the copy that was read. */
export function restoreDraft(value, conversationId = state.cur) {
  const id = conversationId || null;
  const text = value == null ? "" : String(value);
  if (id && dirty.has(id)) {
    if (id === state.cur) state.draft = storedValue(id);
    return;
  }
  rememberDraft(text, id);
  if (id) {
    persisted.set(id, text);
    dirty.delete(id);
  }
}

/* Write one draft to the Rust store. The version check keeps a late reply
   from marking a newer edit as saved. */
async function saveDraftNow(conversationId, value, version) {
  if (!conversationId) return false;
  if (!dirty.has(conversationId) && persisted.get(conversationId) === value) {
    return true;
  }
  try {
    await api(`/api/sessions/${encodeURIComponent(conversationId)}`, {
      method: "PATCH",
      body: { draft: value },
    });
  } catch {
    /* A failed draft write is kept in memory and retried by the next edit
       or conversation switch. It is not worth interrupting the composer. */
    return false;
  }
  if (versions.get(conversationId) === version) {
    persisted.set(conversationId, value);
    dirty.delete(conversationId);
  }
  return true;
}

/* Save a moment after typing stops, so a keystroke is not a request. */
export function scheduleDraftSave() {
  const field = document.getElementById("dr");
  const conversationId = state.cur;
  const value = field ? field.value : state.draft;
  rememberDraft(value, conversationId);
  if (timer) clearTimeout(timer);
  timer = null;
  if (!conversationId) return;
  const version = versions.get(conversationId) || 0;
  timer = setTimeout(() => {
    timer = null;
    void saveDraftNow(conversationId, value, version);
  }, SAVE_DELAY_MS);
}

/* Save the outgoing conversation before its text is replaced. */
export async function flushDraft(conversationId = state.cur, value = state.draft) {
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
  if (!conversationId) return false;
  rememberDraft(value, conversationId);
  const version = versions.get(conversationId) || 0;
  return saveDraftNow(conversationId, value, version);
}

/* Clear a draft after its words were accepted by the engine. */
export async function clearDraft(conversationId) {
  if (!conversationId) {
    state.draft = "";
    state.newDraft = "";
    return true;
  }
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
  rememberDraft("", conversationId);
  const version = versions.get(conversationId) || 0;
  return saveDraftNow(conversationId, "", version);
}

/* Put an unsent submission back after a failed run. A newer edit is never
   overwritten. */
export async function restoreFailedDraft(conversationId, value) {
  if (!conversationId) {
    rememberDraft(value, null);
    return true;
  }
  if (storedValue(conversationId)) return false;
  rememberDraft(value, conversationId);
  const version = versions.get(conversationId) || 0;
  return saveDraftNow(conversationId, value, version);
}

/* Forget a deleted conversation's local copy. */
export function forgetDraft(conversationId) {
  if (!conversationId) return;
  delete state.drafts[conversationId];
  versions.delete(conversationId);
  persisted.delete(conversationId);
  dirty.delete(conversationId);
}

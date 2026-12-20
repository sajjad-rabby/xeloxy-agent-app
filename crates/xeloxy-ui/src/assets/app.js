/* The entry point: boot and the events.

   The views live in modules/views, the pieces in modules/components, the
   store in modules/state.js, the drawing in modules/render.js and the
   network in modules/api.js. This file wires them together and owns
   nothing else. */

import { state, lightSystem, currentTheme } from "./modules/state.js";
import { narrowPanel, avatarVisible } from "./modules/components/avatar-panel.js";
import { api, events } from "./modules/api.js";
import { $, delegate } from "./modules/dom.js";
import { render, toast } from "./modules/render.js";
import { setAvatarState } from "./modules/avatar.js";
import { actions, playAlarm } from "./modules/actions.js";
import { rememberDraft, scheduleDraftSave } from "./modules/drafts.js";
import { applyChatDone, applyChatStarted, queueRefreshTrigger } from "./modules/followups.js";
import { signIn, setupProfile, readProfile } from "./modules/gate.js";
import { loadAll, refreshCache, refreshComputer, refreshFollowUps, refreshMcp, refreshSessions, refreshSubagents } from "./modules/loader.js";

/* The sidebar's width. The narrowest and the widest it may be dragged. */
const SIDEBAR_MIN = 180;
const SIDEBAR_MAX = 480;

/* The last time the person did something. The app locks itself after a
   while when they asked for it, and only when it has been left alone. */
let lastActivity = Date.now();

/* Note that the person is still there. */
function noteActivity() {
  lastActivity = Date.now();
}

/* Lock the app when it has been left alone for as long as the person
   asked for. The lock is the server's, so the server is asked to lock. */
async function watchTheIdleTime() {
  setInterval(async () => {
    if (state.locked || state.needsSetup) return;
    const minutes = Number(state.autoLock) || 0;
    if (!minutes) return;
    /* A profile with no password cannot be locked, so there is nothing to
       do until one is set. */
    if (!state.profile?.has_password) return;
    if (Date.now() - lastActivity < minutes * 60 * 1000) return;
    const locked = await api("/api/profile/lock", { method: "POST" }).catch(() => null);
    if (!locked) return;
    state.locked = true;
    state.gateError = "";
    render();
  }, 30000);
}

/* Set the sidebar's width and tell the separator about it. */
function setSidebarWidth(width) {
  const clamped = Math.max(SIDEBAR_MIN, Math.min(SIDEBAR_MAX, Math.round(width)));
  state.sidebarWidth = clamped;
  document.documentElement.style.setProperty("--sdw", `${clamped}px`);
  const handle = document.querySelector("[data-rz]");
  if (handle) handle.setAttribute("aria-valuenow", String(clamped));
}

/* Keep the width in the profile, so it comes back the way it was left. */
function saveSidebarWidth() {
  api("/api/settings", { method: "POST", body: { sidebar_width: state.sidebarWidth } }).catch(() => {});
}

/* Drag the separator. The width follows the pointer and is kept when the
   pointer is let go. A click that does not move is not a drag, so a stray
   click on the separator leaves the width alone. */
function dragSidebar(event) {
  const startX = event.clientX;
  const startWidth = state.sidebarWidth;
  let moved = false;
  const move = (moveEvent) => {
    const delta = moveEvent.clientX - startX;
    /* The first few pixels are the hand settling, not a drag. */
    if (!moved && Math.abs(delta) < 3) return;
    moved = true;
    setSidebarWidth(startWidth + delta);
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    if (moved) saveSidebarWidth();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

/* The avatar image picker stays on the body, outside #root, because a redraw
   replaces everything inside #root and would discard the input while the
   person is still choosing a file. */
function ensureAvatarFileInput() {
  let input = document.getElementById("av-file");
  if (input && input.parentElement === document.body) return input;
  if (input) input.remove();
  input = document.createElement("input");
  input.type = "file";
  input.id = "av-file";
  input.accept = "image/*";
  input.hidden = true;
  document.body.appendChild(input);
  return input;
}

/* The events. */
function wireEvents() {
  ensureAvatarFileInput();
  narrowPanel?.addEventListener("change", () => {
    state.avFloating = false;
    if (!state.locked && !state.needsSetup && avatarVisible()) render();
  });
  lightSystem?.addEventListener("change", () => {
    if (state.theme !== "system") return;
    document.documentElement.dataset.theme = currentTheme();
    if (!state.locked && !state.needsSetup && ["new", "dash"].includes(state.view)) render();
  });

  delegate(document, "click", "[data-a]", (event, target) => {
    const name = target.dataset.a;
    if (name === "mq" || name === "bq" || name === "skq") return;
    if (name === "avpick") {
      actions.avpick();
      return;
    }
    /* Select controls dispatch on change, not on the click that opens them. */
    if (target.tagName === "SELECT") return;
    const handler = actions[name];
    if (!handler) return;
    event.preventDefault();
    handler(target.dataset.v, target, event);
    render();
  });

  /* A click outside a popover closes it. */
  document.addEventListener("click", (event) => {
    if (!event.target.closest("[data-a]")) {
      if (state.pop && !event.target.closest(".pop")) {
        state.pop = null;
        render();
      }
    }
  });

  /* A click on the backdrop of a sheet closes it. A click inside the sheet
     does not, and does not redraw it, so a field that has been typed or
     pasted into keeps what is in it. */
  document.addEventListener("click", (event) => {
    const overlay = event.target.closest(".ov");
    if (!overlay || event.target !== overlay) return;
    state.modal = null;
    state.prompt = null;
    state.mcpEdit = null;
    render();
  });

  document.addEventListener("input", (event) => {
    const name = event.target.dataset.a;
    // Keep an unfinished reminder when the chart range or session data changes.
    if (["tdt", "tdd", "tdy"].includes(event.target.id)) {
      state.taskDraft[event.target.id] = event.target.value;
      return;
    }
    /* The composer belongs to the open conversation. Keep that copy live
       and save it after typing stops. */
    if (event.target.id === "dr") {
      rememberDraft(event.target.value, state.cur);
      scheduleDraftSave();
      return;
    }
    /* The prompt field keeps its text in the store, so a redraw does not
       throw away what has been typed. */
    if (name === "pn") {
      if (state.prompt) state.prompt.value = event.target.value;
      return;
    }
    /* The disassembler path is kept in the store so a redraw does not throw
       it away while it is being typed. The redraw also keeps the Disassemble
       button in step with the path that has been entered. */
    if (name === "disasmSetPath") {
      const position = event.target.selectionStart;
      actions.disasmSetPath(event.target.value);
      render();
      const next = document.querySelector('[data-a="disasmSetPath"]');
      if (next) {
        next.focus();
        next.setSelectionRange(position, position);
      }
      return;
    }
    /* The fields in a sheet keep their text in the store as well. They do
       not redraw on every keystroke, so the caret stays where it is. */
    const drafts = {
      mn: "mcpDraft.name", mu: "mcpDraft.url",
      mci: "mcpOAuthDraft.clientId", mcs: "mcpOAuthDraft.clientSecret",
      mcpscope: "mcpOAuthDraft.scope",
      mcpOrigins: "mcpEdit.originsText",
    };
    if (drafts[name]) {
      const [group, field] = drafts[name].split(".");
      if (group === "mcpDraft") state.mcpDraft[field] = event.target.value;
      else if (group === "mcpOAuthDraft") state.mcpOAuthDraft[field] = event.target.value;
      else if (state.mcpEdit) state.mcpEdit[field] = event.target.value;
      return;
    }
    const fields = { mq: "q", bq: "bq", skq: "skq", mcpfilter: "mcpFilter", shortcutq: "shortcutQ" };
    if (!fields[name]) return;
    state[fields[name]] = event.target.value;
    const position = event.target.selectionStart;
    render();
    const next = document.querySelector(`[data-a=${name}]`);
    if (next) {
      next.focus();
      next.setSelectionRange(position, position);
    }
  });

  /* The disassembler's selects are changed rather than clicked. */
  document.addEventListener("change", (event) => {
    const action = event.target.dataset.a;
    if (action === "disasmSetFolder") {
      actions.disasmSetFolder(event.target.value);
      render();
      return;
    }
    if (action === "disasmSetPageSize") {
      actions.disasmSetPageSize(event.target.value);
      render();
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && event.target.id === "dr") {
      event.preventDefault();
      actions.send();
      return;
    }
    if (event.key === "Enter" && !event.shiftKey && event.target.id === "avm") {
      event.preventDefault();
      actions.avsend().then(() => render());
      return;
    }
    /* The prompt field submits on Enter. */
    if (event.key === "Enter" && !event.shiftKey && event.target.id === "pn") {
      event.preventDefault();
      actions.pok();
      render();
      return;
    }
    if (event.key === "Escape") {
      state.pop = null;
      state.modal = null;
      state.prompt = null;
      render();
      return;
    }
    if (event.ctrlKey && event.key === "n") {
      event.preventDefault();
      actions.newchat();
      return;
    }
    if (event.ctrlKey && event.key === "k") {
      event.preventDefault();
      toast("Command palette");
      return;
    }
    /* A model shortcut switches to the model it belongs to. The keys are
       the ones the backend accepts, so only a key that is really assigned
       does anything. */
    if (event.ctrlKey && !event.shiftKey && !event.altKey && /^[1-9]$/.test(event.key)) {
      const key = `ctrl+${event.key}`;
      const model = Object.entries(state.shortcuts).find(([, value]) => value === key)?.[0];
      if (model) {
        event.preventDefault();
        actions.pm(model);
        const chosen = state.models.find((item) => item.id === model);
        toast(chosen ? `Switched to ${chosen.n}.` : "The model was switched.");
      }
    }
  });

  /* The session menu also opens on right click. */
  document.addEventListener("contextmenu", (event) => {
    const target = event.target.closest("[data-a=chat]");
    if (!target) return;
    event.preventDefault();
    state.pop = { t: "chat", id: target.dataset.v, x: event.clientX, y: event.clientY };
    render();
  });

  /* The workspace menu opens on right click too. In a narrow window the
     sidebar folds to icons and the hover buttons are gone, so the right
     click is the way to reach the workspace menu. */
  document.addEventListener("contextmenu", (event) => {
    const target = event.target.closest("[data-a=ws]");
    if (!target) return;
    event.preventDefault();
    state.pop = { t: "wm", id: Number(target.dataset.v), x: event.clientX, y: event.clientY };
    render();
  });

  /* The sidebar separator. */
  document.addEventListener("pointerdown", (event) => {
    const target = event.target;
    const handle = target && typeof target.closest === "function" ? target.closest("[data-rz]") : null;
    if (!handle) return;
    event.preventDefault();
    dragSidebar(event);
  });

  /* The separator is reachable with the keyboard, so the sidebar can be
     resized without a pointer. */
  document.addEventListener("keydown", (event) => {
    const target = event.target;
    const handle = target && typeof target.closest === "function" ? target.closest("[data-rz]") : null;
    if (!handle) return;
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const step = event.key === "ArrowLeft" ? -16 : 16;
    setSidebarWidth(state.sidebarWidth + step);
    saveSidebarWidth();
  });

  /* The board's drag and drop. */
  document.addEventListener("dragstart", (event) => {
    const card = event.target.closest("[data-card]");
    if (!card) return;
    state.drag = card.dataset.card;
    event.dataTransfer.setData("text", "c");
  });

  document.addEventListener("dragover", (event) => {
    if (state.drag && event.target.closest("[data-list]")) event.preventDefault();
  });

  document.addEventListener("drop", (event) => {
    const column = event.target.closest("[data-list]");
    if (!state.drag || !column) return;
    event.preventDefault();
    actions.moveCard(state.drag, column.dataset.list, event.target.closest("[data-card]"));
  });

  document.addEventListener("dragend", () => {
    state.drag = 0;
  });

  /* The card fields. */
  document.addEventListener("change", (event) => {
    const field = event.target.dataset.f;
    if (field && state.cardSel) {
      actions.setCardField(field, event.target.value);
      return;
    }
    /* The time the app waits before it locks itself. */
    if (event.target.dataset.a === "autolock") {
      actions.setAutoLock(Number(event.target.value));
      return;
    }
    /* How the app looks for a new engine version. */
    if (event.target.dataset.a === "updatemode") {
      actions.updatemode(event.target.value);
      return;
    }
    /* Custom avatar image upload: center-crop to a 256px square so it stays
       crisp inside the round portrait and fits cleanly in localStorage. */
    if (event.target.id === "av-file") {
      const file = event.target.files?.[0];
      if (!file) return;
      const reader = new FileReader();
      reader.onload = () => {
        const img = new Image();
        img.onload = () => {
          const size = 256;
          const canvas = document.createElement("canvas");
          canvas.width = size;
          canvas.height = size;
          const ctx = canvas.getContext("2d");
          if (!ctx || !img.width || !img.height) {
            toast("That image could not be used. Choose another image.", true);
            return;
          }
          const side = Math.min(img.width, img.height);
          const sx = (img.width - side) / 2;
          const sy = (img.height - side) / 2;
          ctx.drawImage(img, sx, sy, side, side, 0, 0, size, size);
          const dataUrl = canvas.toDataURL("image/webp", 0.9);
          state.avImage = dataUrl;
          state.avStyle = "custom";
          state.modal = "avatar";
          try {
            localStorage.setItem("xeloxy.avatar.custom", dataUrl);
            localStorage.setItem("xeloxy.avatar.style", "custom");
          } catch {}
          event.target.value = "";
          render();
        };
        img.onerror = () => {
          event.target.value = "";
          toast("That image could not be read. Choose a PNG, JPG, or WebP image.", true);
        };
        img.src = String(reader.result || "");
      };
      reader.onerror = () => {
        toast("That image could not be read. Choose another image.", true);
      };
      reader.readAsDataURL(file);
    }
  });

  /* Any activity means the person is still there. The app only locks
     itself when it has been left alone. */
  for (const name of ["pointerdown", "keydown", "wheel"]) {
    document.addEventListener(name, noteActivity, { passive: true });
  }

  /* The profile gate. */
  document.addEventListener("submit", async (event) => {
    if (event.target.id !== "gate-form") return;
    event.preventDefault();
    const password = $("#gate-password")?.value || "";
    try {
      if (state.needsSetup) {
        const name = $("#gate-name")?.value.trim();
        if (!name) {
          state.gateError = "Give the profile a name.";
          render();
          return;
        }
        await setupProfile(name, password);
      } else {
        await signIn(password);
      }
      state.locked = false;
      state.gateError = "";
      /* The profile may still need a name. The gate asks for it then,
         rather than opening an app that has no profile behind it. */
      const profile = await readProfile();
      if (profile && !profile.configured) {
        state.needsSetup = true;
        render();
        return;
      }
      state.needsSetup = false;
      await start();
    } catch (err) {
      state.gateError = err.message || "That did not work.";
      render();
    }
  });
}

/* The live events: the avatar state, the engine state and the status lines. */
function wireLiveEvents() {
  events((payload) => {
    const type = payload.type || payload.event;
    if (type === "avatar_state") {
      setAvatarState(payload.state || "idle");
    }
    if (type === "status" && payload.message) {
      state.status = payload.message;
      /* A server that connects or fails says so in the status line, so the
         list is read again to show the state it is in now. This is how the
         interface learns that a sign-in finished. */
      if (payload.message.includes("MCP server")) {
        refreshMcp().then(() => render());
      }
    }
    /* The backend says which run is active and which engine is serving it.
       A background queued run becomes the active run here. */
    if (type === "chat_started") {
      if (applyChatStarted(state, payload)) render();
    }
    /* The pieces of an answer arrive as the engine makes them, so the
       person reads the answer while it is being written. Only the run that
       is in flight is shown: a piece from an earlier run belongs to a
       message that is already in the transcript. */
    if (type === "chat_delta" && payload.run_id === state.runId) {
      state.streamText = `${state.streamText || ""}${payload.text || ""}`;
      /* The pieces arrive faster than the screen can be drawn, so the screen
         is drawn once per frame instead of once per piece. */
      if (!state.streamPending) {
        state.streamPending = true;
        requestAnimationFrame(() => {
          state.streamPending = false;
          render();
        });
      }
    }
    if (type === "chat_done") {
      if (applyChatDone(state, payload)) {
        const conversation = state.cur;
        render();
        if (conversation) {
          refreshSubagents(conversation).then((changed) => {
            if (changed && state.cur === conversation) render();
          });
          refreshFollowUps(conversation).then((changed) => {
            if (changed && state.cur === conversation) render();
          });
          /* The computer controls are read again when a turn ends, because
             a turn is when a computer session usually begins or ends. */
          refreshComputer(conversation).then((changed) => {
            if (changed && state.cur === conversation) render();
          });
        }
      }
    }
    /* Queue events never carry queue rows. They say that the durable queue
       changed, so the open conversation is read again from its own route. */
    const queueTrigger = queueRefreshTrigger(payload, state.cur);
    if (queueTrigger.refresh) {
      refreshFollowUps(queueTrigger.conversation).then((changed) => {
        if (changed && state.cur === queueTrigger.conversation) render();
      });
    }
    /* A reminder came due. The alarm box is shown, and an alarm sounds. */
    if (type === "reminder") {
      state.alarm = {
        id: payload.id,
        title: payload.title || "",
        kind: payload.kind || "note",
        dueAt: payload.due_at || 0,
      };
      if (state.alarm.kind === "alarm") playAlarm();
      render();
    }
    /* A cache job moved on. The repair surface shows the step and how far
       the job has got, so the person sees the work instead of waiting on
       a button. */
    if (type === "cache_job") {
      state.cacheJob = {
        kind: payload.kind || "repair",
        phase: payload.phase || "working",
        step: payload.step || "",
        done: payload.done || 0,
        total: payload.total || 0,
        message: payload.message || "",
        freedBytes: payload.freed_bytes || 0,
      };
      refreshCache().then(() => render());
    }
  });
}

/* Load the data and draw the app. This is what runs after the gate is
   passed, and what runs at boot when the profile is not locked. */
async function start() {
  /* The real data comes first: the backend is the source of truth. */
  await loadAll();

  /* The development fixtures are loaded only when the backend says the
     fixtures switch is on and the page asks for them. The switch is off in
     an installed build, so the app always shows the person's own data. */
  const wantsFixtures = new URLSearchParams(window.location.search).has("fixtures");
  if (wantsFixtures) {
    try {
      const status = await api("/api/status");
      if (status && status.fixtures) {
        const { applyFixtures } = await import("./modules/fixtures.js");
        applyFixtures(state);
      }
    } catch {
      /* The backend is not reachable; the UI still renders. */
    }
  }

  render();
  wireLiveEvents();
  watchTheIdleTime();

  /* The conversations are watched, so a session made elsewhere shows up
     without a reload. */
  setInterval(async () => {
    if (state.locked || state.needsSetup) return;
    const changed = await refreshSessions();
    if (changed) render();
  }, 10000);

  /* Child agents are watched more closely while their parent run is active.
     The read is bounded by the backend and the interface ignores a late
     answer from a conversation that has already been closed. */
  setInterval(async () => {
    if (state.locked || state.needsSetup || !state.cur) return;
    if (!state.run && !(state.subagents || []).length) return;
    const changed = await refreshSubagents(state.cur);
    if (changed && state.cur) render();
  }, 2500);

  /* The durable follow-up queue is watched while a turn or a queue item is
     present. Refreshes are serialized by the loader, so a slow answer never
     overlaps the next poll. */
  setInterval(async () => {
    if (state.locked || state.needsSetup || !state.cur) return;
    if (!state.run && !(state.queueItems || []).length) return;
    const changed = await refreshFollowUps(state.cur);
    if (changed && state.cur) render();
  }, 2000);

  window.addEventListener("focus", async () => {
    if (state.locked || state.needsSetup) return;
    const changed = await refreshSessions();
    if (changed) render();
    if (state.cur) {
      const conversation = state.cur;
      const [childChanged, queueChanged] = await Promise.all([
        refreshSubagents(conversation),
        refreshFollowUps(conversation),
      ]);
      if ((childChanged || queueChanged) && state.cur === conversation) render();
      const computerChanged = await refreshComputer(conversation);
      if (computerChanged && state.cur === conversation) render();
    }
  });
}

/* Boot. */
async function boot() {
  wireEvents();

  /* The profile gate. The backend keeps the profile behind a password, and
     the app is not drawn until the person has signed in. */
  try {
    const profile = await readProfile();
    if (profile) {
      state.profile = profile;
      state.profileName = profile.name || "Local profile";
    }
    if (profile && profile.locked) {
      state.locked = true;
      render();
      return;
    }
    if (profile && !profile.configured) {
      state.needsSetup = true;
      render();
      return;
    }
  } catch {
    /* The backend is not reachable; the interface still renders. */
  }

  await start();
}

boot();

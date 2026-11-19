/* The entry point: boot and the events.

   The views live in modules/views, the pieces in modules/components, the
   store in modules/state.js, the drawing in modules/render.js and the
   network in modules/api.js. This file wires them together and owns
   nothing else. */

import { state } from "./modules/state.js";
import { api, events } from "./modules/api.js";
import { $, delegate } from "./modules/dom.js";
import { render, toast } from "./modules/render.js";
import { setAvatarState } from "./modules/avatar.js";
import { actions } from "./modules/actions.js";
import { signIn, setupProfile, readProfile } from "./modules/gate.js";
import { loadAll, refreshSessions } from "./modules/loader.js";

/* The events. */
function wireEvents() {
  delegate(document, "click", "[data-a]", (event, target) => {
    const name = target.dataset.a;
    if (name === "mq" || name === "bq" || name === "skq") return;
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

  document.addEventListener("input", (event) => {
    const name = event.target.dataset.a;
    /* The prompt field keeps its text in the store, so a redraw does not
       throw away what has been typed. */
    if (name === "pn") {
      if (state.prompt) state.prompt.value = event.target.value;
      return;
    }
    const fields = { mq: "q", bq: "bq", skq: "skq" };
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

  document.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && event.target.id === "dr") {
      event.preventDefault();
      actions.send();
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
      state.view = "new";
      render();
      return;
    }
    if (event.ctrlKey && event.key === "k") {
      event.preventDefault();
      toast("Command palette");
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
    if (!field || !state.cardSel) return;
    actions.setCardField(field, event.target.value);
  });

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
      state.needsSetup = false;
      state.gateError = "";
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
    }
  });
}

/* Load the data and draw the app. This is what runs after the gate is
   passed, and what runs at boot when the profile is not locked. */
async function start() {
  /* The real data comes first: the backend is the source of truth. */
  await loadAll();

  /* The development fixtures are loaded only when the backend says the
     development UI is on and the page asks for them. A release build never
     shows sample data. */
  const wantsFixtures = new URLSearchParams(window.location.search).has("fixtures");
  if (wantsFixtures) {
    try {
      const status = await api("/api/status");
      if (status && status.dev) {
        const { applyFixtures } = await import("./modules/fixtures.js");
        applyFixtures(state);
      }
    } catch {
      /* The backend is not reachable; the UI still renders. */
    }
  }

  render();
  wireLiveEvents();

  /* The conversations are watched, so a session made elsewhere shows up
     without a reload. */
  setInterval(async () => {
    if (state.locked || state.needsSetup) return;
    const changed = await refreshSessions();
    if (changed) render();
  }, 10000);

  window.addEventListener("focus", async () => {
    if (state.locked || state.needsSetup) return;
    const changed = await refreshSessions();
    if (changed) render();
  });
}

/* Boot. */
async function boot() {
  wireEvents();

  /* The profile gate. The backend keeps the profile behind a password, and
     the app is not drawn until the person has signed in. */
  try {
    const profile = await readProfile();
    if (profile && profile.has_password) {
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

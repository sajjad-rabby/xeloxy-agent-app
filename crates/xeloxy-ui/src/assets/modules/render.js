/* Drawing.
   The whole interface is drawn from the store into #root. This module owns
   that drawing and nothing else, so the views, the actions and the entry
   point all agree on what is on screen. */

import { state, currentTheme } from "./state.js";
import { rememberDraft } from "./drafts.js";
import { $, escapeHtml } from "./dom.js";
import { shell } from "./views/shell.js";
import { newView } from "./views/new-session.js";
import { chatView } from "./views/chat.js";
import { dash } from "./views/dashboard.js";
import { autos, autoModal } from "./views/automations.js";
import { boardView, cardModal } from "./views/board.js";
import { skills, skillModal } from "./views/skills.js";
import { tools, mcpModal } from "./views/tools.js";
import { settings, voiceBrainPopover } from "./views/settings.js";
import { provModal, modelsModal, wsModal, delModal, camModal, micModal, promptModal, mcpPermModal, slackModal, cacheModal, shortcutModal, passwordModal, profilesModal, deleteProfileModal, exportModal, subagentModal } from "./views/modals.js";
import { accountMenu, avatarMenu, listMenu, sessionMenu, workspaceMenu } from "./components/menus.js";
import { avatarModal, avatarPanel, avatarVisible, callStage } from "./components/avatar-panel.js";
import { ensureAvatar } from "./avatar.js";
import { signInScreen, setupScreen } from "./gate.js";

/* The toast, the way the reference shows it. */
let toastTimer = null;

export function toast(message, isError = false) {
  state.toast = message;
  state.toastError = isError;
  render();
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    state.toast = "";
    render();
  }, 2200);
}

/* The avatar panel is in the page on every screen. It is hidden on the
   screens that do not show it, so the canvas keeps its WebGL context while
   the person moves between screens. A canvas that leaves the document loses
   its context for good, and the face would be rebuilt every time. */
function avatarSlot() {
  return avatarPanel(avatarVisible());
}

/* The view that is on screen. */
function view() {
  if (state.view === "settings") return `${settings()}${avatarSlot()}`;
  const views = {
    new: newView,
    chat: chatView,
    tools,
    dash,
    auto: autos,
    board: boardView,
    skills,
  };
  const renderView = views[state.view] || newView;
  return shell(renderView());
}

/* The floating menus. */
function popovers() {
  if (!state.pop) return "";
  if (state.pop.t === "acct") return accountMenu();
  if (state.pop.t === "chat") return sessionMenu();
  if (state.pop.t === "wm") return workspaceMenu();
  if (state.pop.t === "list") return listMenu();
  if (state.pop.t === "avmenu") return avatarMenu();
  if (state.pop.t === "vbrain") return voiceBrainPopover();
  return "";
}

/* The modal host. */
function modalHost() {
  /* The prompt is its own host: it is asked for on top of whatever screen
     is open, and it closes back to that screen. */
  if (state.prompt) return `<div class="ov">${promptModal()}</div>`;
  if (!state.modal) return "";
  const modals = {
    mcp: mcpModal,
    prov: provModal,
    models: modelsModal,
    ws: wsModal,
    cam: camModal,
    auto: autoModal,
    card: cardModal,
    skill: skillModal,
    mic: micModal,
    mcpperm: mcpPermModal,
    slack: slackModal,
    cache: cacheModal,
    shortcut: shortcutModal,
    password: passwordModal,
    profiles: profilesModal,
    deleteprofile: deleteProfileModal,
    exportprofile: exportModal,
    subagent: subagentModal,
    avatar: avatarModal,
  };
  const body = (modals[state.modal] || delModal)();
  /* The overlay carries no action of its own. A click on the backdrop is
     caught by its own listener, so a click on a field inside the sheet is
     left alone and what has been typed in it stays. */
  return `<div class="ov">${body}</div>`;
}

/* The reminder that is firing. */
function alarmBox() {
  if (!state.alarm) return "";
  const kind = state.alarm.kind || "note";
  return `<div class="cd pad fx" style="top:16px;right:16px;z-index:60;width:min(300px,calc(100vw - 32px));border-color:var(--ac)"><b>${kind === "alarm" ? "Alarm" : "Reminder"}</b><div style="margin:6px 0 12px">${escapeHtml(state.alarm.title || "")}</div><div class="row"><button class="ol" data-a="snz">Snooze 5 min</button><button class="pb" data-a="dis">Dismiss</button></div></div>`;
}

/* Composer popovers are anchored to the chip they were opened from.
   It opens above the chip when there is room and below it when there is
   not, and it is never allowed to leave the window. */
function placeComposerPopover() {
  const pop = document.querySelector(".cmp [data-pop]");
  const chip = document.querySelector(".cmp-controls [aria-expanded=true]");
  if (!pop || !chip) return;
  const box = chip.getBoundingClientRect();
  const width = pop.offsetWidth || 380;
  const height = pop.offsetHeight || 420;
  const gap = 8;
  const margin = 8;
  let top = box.top - height - gap;
  if (top < margin) top = box.bottom + gap;
  if (top + height > window.innerHeight - margin) {
    top = Math.max(margin, window.innerHeight - height - margin);
  }
  let left = box.left;
  if (left + width > window.innerWidth - margin) left = window.innerWidth - width - margin;
  if (left < margin) left = margin;
  pop.style.left = `${Math.round(left)}px`;
  pop.style.top = `${Math.round(top)}px`;
}

/* The voice brain picker is anchored to the button it was opened from, in
   the settings page. It opens below the button, because the button is in
   the upper half of the page and there is more room under it. */
function placeVoiceBrainPopover() {
  const pop = document.querySelector("[data-pop=vbrain]");
  const button = document.querySelector("[data-a=vb]");
  if (!pop || !button) return;
  const box = button.getBoundingClientRect();
  const width = pop.offsetWidth || 380;
  const height = pop.offsetHeight || 420;
  const gap = 8;
  const margin = 8;
  let top = box.bottom + gap;
  if (top + height > window.innerHeight - margin) {
    top = Math.max(margin, box.top - height - gap);
  }
  let left = box.right - width;
  if (left + width > window.innerWidth - margin) left = window.innerWidth - width - margin;
  if (left < margin) left = margin;
  pop.style.left = `${Math.round(left)}px`;
  pop.style.top = `${Math.round(top)}px`;
}

/* The panel is drawn again on every streamed word, which restarts its CSS
   animations. The laptop's animations take their delay from these clocks,
   so a redraw resumes them in phase and the slide-in plays only once. */
let workingSince = 0;
function syncWorkClock() {
  const now = performance.now();
  const working = !!state.run && !state.speaking;
  if (working && !workingSince) workingSince = now;
  if (!working) workingSince = 0;
  const style = document.documentElement.style;
  style.setProperty("--av-clock", `${-Math.round(now)}ms`);
  style.setProperty("--av-in", `${working ? -Math.round(now - workingSince) : 0}ms`);
}

/* Draw everything. */
export function render() {
  const draft = $("#dr");
  /* Read back only the field that belongs to the conversation now on
     screen. A field from the previous chat must not overwrite the draft
     that was just restored for this one. */
  if (draft && draft.dataset.conversation === (state.cur || "__new__")) {
    rememberDraft(draft.value, state.cur);
  }
  const panelDraft = $("#avm");
  if (panelDraft) state.avDraft = panelDraft.value;

  /* The field the person is typing in keeps the focus and the caret when
     the screen is drawn again. */
  const focused = document.activeElement;
  const focusedId = focused && focused.id ? focused.id : "";
  const caret = focused && typeof focused.selectionStart === "number" ? focused.selectionStart : 0;

  const root = $("#root");
  const dashboardScroll = state.view === "dash" && root.querySelector(".dashboard")?.scrollTop;
  document.documentElement.dataset.theme = currentTheme();

  /* The avatar's canvas is kept across draws. A new canvas would lose the
     WebGL context, and the face would blink on every change. */
  const oldCanvas = document.querySelector("#av");

  /* The profile gate comes first: the app behind it is not drawn until the
     person has signed in. */
  if (state.locked) {
    root.innerHTML = signInScreen(state.gateError);
    return;
  }
  if (state.needsSetup) {
    root.innerHTML = setupScreen(state.gateError);
    return;
  }

  root.innerHTML =
    view() +
    popovers() +
    modalHost() +
    alarmBox() +
    callStage() +
    (state.toast ? `<div class="tst">${escapeHtml(state.toast)}</div>` : "");

  const newCanvas = document.querySelector("#av");
  if (oldCanvas && newCanvas && oldCanvas !== newCanvas) {
    /* The kept canvas carries the visibility the previous draw gave it.
       The new draw decides whether the 3D hologram is the chosen avatar. */
    oldCanvas.hidden = newCanvas.hidden;
    newCanvas.replaceWith(oldCanvas);
  }

  /* Two switches change the shell itself, so they are set on the document
     for the stylesheet to pick up. */
  document.documentElement.classList.toggle("compact", !!state.t.compact);
  document.documentElement.classList.toggle("hidebar", !!state.t.hidebar);

  if (focusedId) {
    const next = document.getElementById(focusedId);
    if (next) {
      next.focus();
      if (typeof next.setSelectionRange === "function") next.setSelectionRange(caret, caret);
    }
  }

  /* The sidebar's width lives on the document, so it survives a redraw. */
  document.documentElement.style.setProperty("--sdw", `${state.sidebarWidth}px`);

  if (dashboardScroll) root.querySelector(".dashboard")?.scrollTo(0, dashboardScroll);
  placeComposerPopover();
  placeVoiceBrainPopover();

  ensureAvatar();
  syncWorkClock();

  /* The camera preview keeps its stream across a redraw, the same way the
     avatar keeps its canvas. A new element with no stream would be black. */
  const preview = document.querySelector("#cam-preview");
  if (preview && state.cameraStream && preview.srcObject !== state.cameraStream) {
    preview.srcObject = state.cameraStream;
  }
}

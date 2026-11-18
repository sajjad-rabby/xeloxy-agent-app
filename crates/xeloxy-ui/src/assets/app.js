/* ============================================================
   XELOXY interface engine

   The shell follows the OpenWork desktop structure: a sidebar with the
   workspace groups, a top bar, the transcript, the floating composer and
   the right panel that holds the avatar.

   Everything on screen comes from the app's own API. There is no sample
   data and nothing is stored in the browser.
   ============================================================ */

import { createNanoCubeAvatar, createFallbackAvatar } from "/assets/avatar/nanocube.js";

"use strict";

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));

function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

const state = {
  status: null,
  hal: null,
  providers: [],
  models: [],
  modelOptions: [],
  selectedModel: null,
  selectedEffort: null,
  routingMode: "auto_route",
  sessions: [],
  workspaces: [],
  session: null,
  voices: [],
  selection: null,
  listening: false,
  speaking: false,
  activity: [],
  usage: null,
  breakers: [],
  lastUsedModel: null,
  lastUsedEngine: null,
  view: "chat",
  engineChoice: "auto",
  activeProject: null,
  expandedWorkspaces: [],
  /* The models the person pinned, kept in the profile. */
  pinnedModels: [],
  approvals: [],
  mcp: { servers: [], permissions: [], networkPolicies: [] },
  profile: null,
  showAllSessions: false,
  running: false,
  abort: null,
  lastUserMessage: "",
  /* The draft of the open conversation, as it was last saved. */
  savedDraft: "",
  /* The steps of the run in flight, for the progress panel. */
  steps: [],
/* The camera, with the face. */
  capturing: false,
  captureSessionId: null,
  /* The open camera stream and the timer that reads its frames. */
  cameraStream: null,
  cameraTimer: null,
  /* The last frame the camera read, and the element that reads it. */
  cameraFrame: null,
  cameraVideo: null,
  /* Where the frames go, as the consent named it. */
  cameraDestination: null,
  /* True while the person may send frames. A revoked consent stops the
     frames from riding along with a message. */
  cameraConsentLive: false,
  /* True when the person took the frame off the next message. */
  cameraDetached: false,
  /* The message in flight: its id and the row the live fragments write into. */
  activeRun: null,
};

/* ------------------------------------------------------------
   Toasts
   ------------------------------------------------------------ */

function toast(message, isError = false) {
  const el = document.createElement("div");
  el.className = "toast" + (isError ? " error" : "");
  el.textContent = message;
  $("#toasts")?.appendChild(el);
  setTimeout(() => {
    el.style.opacity = "0";
    el.style.transition = "opacity .4s";
    setTimeout(() => el.remove(), 420);
  }, 3400);
}

/* ------------------------------------------------------------
   API helpers
   ------------------------------------------------------------ */

async function api(path, options) {
  const response = await fetch(path, options);
  const data = await response.json().catch(() => ({}));
  if (!response.ok && data.error) throw new Error(data.error);
  return data;
}

/* ------------------------------------------------------------
   The modal, used by the pickers
   ------------------------------------------------------------ */

const modal = {
  open(title, html) {
    $("#modal-title").textContent = title;
    $("#modal-body").innerHTML = html;
    $("#modal-backdrop").hidden = false;
  },
  close() {
    $("#modal-backdrop").hidden = true;
    $("#modal-body").innerHTML = "";
    /* A dialog that is closed without an answer counts as "no". */
    const onClose = modal.onClose;
    modal.onClose = null;
    onClose?.();
  },
  /* Set while a question is waiting for an answer. */
  onClose: null,
};

/* Ask the person in the app's own dialog, and wait for the answer.
   The promise settles once: a click answers it, and closing the dialog
   any other way answers "no". */
function askInModal(title, html, allowLabel) {
  return new Promise((resolve) => {
    const answer = (value) => {
      modal.onClose = null;
      resolve(value);
    };
    modal.onClose = () => answer(false);
    modal.open(
      title,
      `${html}
       <div style="display:flex;gap:8px;justify-content:flex-end;margin-top:14px">
         <button class="connect-btn" id="ask-no">Not now</button>
         <button class="connect-btn" id="ask-yes">${allowLabel}</button>
       </div>`,
    );
    $("#ask-no")?.addEventListener("click", () => {
      modal.onClose = null;
      modal.close();
      answer(false);
    });
    $("#ask-yes")?.addEventListener("click", () => {
      modal.onClose = null;
      modal.close();
      answer(true);
    });
  });
}

/* Ask for one value in the app's own dialog.
   The browser's own prompt cannot be styled and, on a machine where
   nobody is watching the window, it is never answered: the app waits
   for ever, and the whole interface waits with it. So the question is
   asked here, where it can be styled and where it can say what the
   value is for.

   It is its own layer, so a dialog that asked something else stays open
   behind it and the person does not lose their place. */
function askForText(title, note, placeholder, initial = "") {
  return new Promise((resolve) => {
    const backdrop = $("#value-backdrop");
    const body = $("#value-body");
    if (!backdrop || !body) {
      resolve(null);
      return;
    }
    const answer = (value) => {
      backdrop.hidden = true;
      body.innerHTML = "";
      resolve(value);
    };
    $("#value-title").textContent = title;
    body.innerHTML = `
      ${note ? `<p class="section-note">${escapeHtml(note)}</p>` : ""}
      <input id="value-input" type="text" placeholder="${escapeHtml(placeholder || "")}" value="${escapeHtml(initial)}" />
      <div style="display:flex;gap:8px;justify-content:flex-end;margin-top:14px">
        <button class="connect-btn" id="value-no">Not now</button>
        <button class="connect-btn" id="value-yes">Save</button>
      </div>`;
    backdrop.hidden = false;
    const field = $("#value-input");
    field?.focus();
    field?.setSelectionRange(field.value.length, field.value.length);
    field?.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        $("#value-yes")?.click();
      }
    });
    $("#value-no")?.addEventListener("click", () => answer(null));
    $("#value-yes")?.addEventListener("click", () => {
      answer((field?.value || "").trim() || null);
    });
  });
}

/* Ask for a workspace: a name and a folder.
   The folder is chosen with the operating system's own folder browser, so
   every drive on this machine is reachable and no path has to be typed.
   The promise settles once: the button answers it, and closing the dialog
   any other way answers "no". */
function askForWorkspace() {
  return new Promise((resolve) => {
    const backdrop = $("#value-backdrop");
    const body = $("#value-body");
    if (!backdrop || !body) {
      resolve(null);
      return;
    }
    let folder = "";
    const answer = (value) => {
      backdrop.hidden = true;
      body.innerHTML = "";
      resolve(value);
    };
    $("#value-title").textContent = "Add a workspace";
    body.innerHTML = `
      <p class="section-note">A workspace binds conversations to a folder on this machine.</p>
      <label class="field-label" for="workspace-name">Name</label>
      <input id="workspace-name" type="text" placeholder="e.g. Documents" />
      <label class="field-label" for="workspace-folder">Folder</label>
      <div class="folder-picker">
        <button class="connect-btn" id="workspace-choose" data-opens-native-picker>Choose a folder</button>
        <span class="folder-picker-path" id="workspace-folder">No folder chosen yet</span>
      </div>
      <div style="display:flex;gap:8px;justify-content:flex-end;margin-top:14px">
        <button class="connect-btn" id="value-no">Not now</button>
        <button class="connect-btn primary" id="value-yes" title="Choose a folder first." disabled>Add workspace</button>
      </div>`;
    backdrop.hidden = false;

    const nameField = $("#workspace-name");
    const folderField = $("#workspace-folder");
    const addButton = $("#value-yes");
    const chooseButton = $("#workspace-choose");

    const refresh = () => {
      addButton.disabled = !folder;
    };
    refresh();

    chooseButton?.addEventListener("click", async () => {
      chooseButton.disabled = true;
      folderField.textContent = "Waiting for the folder picker…";
      try {
        const result = await api("/api/workspace/pick-folder", { method: "POST" });
        if (result.cancelled) {
          folderField.textContent = folder || "No folder chosen yet";
        } else {
          folder = result.folder || "";
          folderField.textContent = folder;
          /* The name of the folder is a good name for the workspace, and
             the person can change it. */
          if (!nameField.value.trim()) {
            const parts = folder.replace(/[\\/]+$/, "").split(/[\\/]/);
            nameField.value = parts[parts.length - 1] || "";
          }
        }
      } catch (err) {
        folderField.textContent = err.message || "the folder could not be chosen.";
      }
      chooseButton.disabled = false;
      refresh();
    });

    $("#value-no")?.addEventListener("click", () => answer(null));
    addButton?.addEventListener("click", () => {
      const name = (nameField?.value || "").trim();
      if (!folder) return;
      answer({ name: name || projectName(folder), folder });
    });
  });
}

$("#value-close")?.addEventListener("click", () => {
  const backdrop = $("#value-backdrop");
  if (!backdrop || backdrop.hidden) return;
  backdrop.hidden = true;
  const body = $("#value-body");
  if (body) body.innerHTML = "";
});

$("#modal-close")?.addEventListener("click", () => modal.close());
$("#modal-backdrop")?.addEventListener("click", (event) => {
  if (event.target === $("#modal-backdrop")) modal.close();
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    modal.close();
    $("#status-details").hidden = true;
  }
});

/* ------------------------------------------------------------
   The status chip and the details behind it
   ------------------------------------------------------------ */

function engineName(s) {
  const engine = s?.engine || {};
  const choice = (s?.engine_choice || "").toLowerCase();
  if (choice === "opencode" || choice === "open_code") return "OpenCode";
  if (choice === "rig") return "Rig";
  const binary = engine.binary || "";
  if (binary) {
    const stem = binary.replace(/\\/g, "/").split("/").pop() || "";
    const name = stem.replace(/\.exe$/i, "");
    if (name) {
      if (name.toLowerCase() === "opencode") return "OpenCode";
      return name.charAt(0).toUpperCase() + name.slice(1);
    }
  }
  return "Engine";
}

async function refreshStatus() {
  try {
    state.status = await api("/api/status");
    renderStatus();
  } catch (err) {
    console.warn("status failed", err);
  }
}

function renderStatus() {
  const s = state.status;
  if (!s) return;
  const engine = s.engine || {};
  const app = s.app || {};
  const engineState = engine.state || "stopped";
  const online = engineState === "model_ready";
  const broken = engineState === "failed" || engineState === "stopped";

  const dot = $("#engine-dot");
  if (dot) {
    dot.classList.toggle("ok", online);
    dot.classList.toggle("warn", !online && !broken);
    dot.classList.toggle("bad", broken);
  }

  const label = $("#engine-pill-label");
  if (label) label.textContent = `${engineName(s)} · ${engine.label || app.label || ""}`;

  const pill = $("#engine-pill");
  if (pill) {
    const detail = engine.detail || engine.label || "";
    pill.title = detail
      ? `${engineName(s)} — ${engine.label || app.label}: ${detail}`
      : `${engineName(s)} — ${engine.label || app.label}`;
  }

  /* The chip under the avatar names the model that is in use. */
  const modelChip = $("#model-chip");
  if (modelChip) {
    const active = engine.active_model || "";
    const known = state.modelOptions.find((m) => m.id === active);
    const short = active.includes("/") ? active.split("/").slice(1).join("/") : active;
    modelChip.textContent =
      (known ? known.display_name : short) ||
      (s.providers_connected > 0 ? "Auto-routing" : "No provider connected");
    modelChip.title = active ? `The model in use: ${active}` : "No model is in use yet";
  }

  renderStatusDetails();
  renderStatusBar();
  renderEngineSelect();
}

function renderStatusDetails() {
  const body = $("#status-details-body");
  if (!body) return;
  const s = state.status;
  if (!s) return;
  const engine = s.engine || {};
  const chosen = state.selectedModel
    ? state.modelOptions.find((m) => m.id === state.selectedModel)?.display_name ||
      state.selectedModel
    : "Auto (the engine chooses)";
  const rows = [
    ["Engine", engineName(s), "status-engine"],
    ["State", engine.label || s.app?.label || "", "status-state"],
    ["Version", engine.server_version || "", "status-version"],
    ["Model chosen", chosen, "status-model-chosen"],
    ["Model used", state.lastUsedModel || "No reply yet", "status-model-used"],
    ["Transport", engine.prompt_transport || "", "status-transport"],
    ["Reason", engine.prompt_transport_reason || engine.detail || "", "status-reason"],
    ["Provider", `${s.providers_connected || 0} of ${s.providers_total || 0} connected`, "status-provider"],
    ["Profile", state.profile?.name || "this machine", "status-profile"],
    ["Voice", s.voice_mode || "off", "status-voice"],
    ["Memory", s.memory_enabled ? "on" : "off", "status-memory"],
    ["Python", s.python_enabled ? "on" : "off", "status-python"],
  ];
  body.innerHTML = rows
    .filter(([, value]) => value !== "" && value !== undefined)
    .map(
      ([key, value, id]) =>
        `<div class="mcp-detail-line"><strong>${escapeHtml(key)}</strong><span id="${escapeHtml(
          id,
        )}">${escapeHtml(value)}</span></div>`,
    )
    .join("");
}

function renderStatusBar() {
  const s = state.status;
  const provider = $("#status-provider");
  if (provider) {
    provider.textContent = s && s.providers_connected
      ? "Provider connected"
      : "No provider connected";
  }
}

$("#engine-pill")?.addEventListener("click", (event) => {
  event.stopPropagation();
  const panel = $("#status-details");
  if (panel) panel.hidden = !panel.hidden;
});
document.addEventListener("click", (event) => {
  const panel = $("#status-details");
  if (!panel || panel.hidden) return;
  if (panel.contains(event.target)) return;
  if (event.target.closest("#engine-pill")) return;
  panel.hidden = true;
});

/* ------------------------------------------------------------
   The views
   ------------------------------------------------------------ */

const VIEW_TITLES = {
  dashboard: "Dashboard",
  chat: "Sessions",
  new: "New session",
  projects: "Workspaces",
  board: "Board",
  automations: "Automations",
  library: "Library",
  activity: "Activity",
  mcp: "Tools & MCP",
  settings: "Settings",
};

function showView(view) {
  if (!VIEW_TITLES[view]) return;
  /* A draft belongs to the conversation it was typed in: leaving the chat
     keeps it with the conversation and empties the composer, and opening
     the conversation again puts it back. */
  if (state.view === "chat" && view !== "chat") {
    saveDraftNow();
    restoreDraft("");
  }
  state.view = view;
  /* A popover belongs to the screen it was opened on. */
  closeModelPopover();

  $$(".view").forEach((section) => {
    section.hidden = section.id !== `view-${view}`;
  });
  $$(".nav-item").forEach((item) => {
    const active = item.dataset.view === view;
    item.classList.toggle("active", active);
    if (active) item.setAttribute("aria-current", "page");
    else item.removeAttribute("aria-current");
  });

  const title = $("#topbar-title");
  if (title) title.textContent = VIEW_TITLES[view];
  showConversationHeader();

  /* The top bar carries the action of the screen, the way the OpenWork
     screens do: "New Automation", "Add to dashboard", and so on. */
  const action = $("#topbar-action");
  if (action) {
    const actions = {
      dashboard: ["+ Add to dashboard", null],
      automations: ["+ New Automation", null],
      projects: ["+ Add workspace", () => $("#add-workspace")?.click()],
      board: ["+ New card", () => $("#board-add-card")?.click()],
      library: ["+ Install a skill", null],
      mcp: ["+ Add server", () => $("#mcp-add-top")?.click()],
    }[view];
    if (actions) {
      action.textContent = actions[0];
      action.hidden = false;
      action.onclick = actions[1] || null;
    } else {
      action.hidden = true;
      action.onclick = null;
    }
  }

  if (view === "dashboard") openDashboard();
  if (view === "projects") openProjects();
  if (view === "board") openBoard();
  if (view === "automations") openAutomations();
  if (view === "library") openLibrary();
  if (view === "activity") openActivity();
  if (view === "mcp") openMcpManager();
  if (view === "settings") openSettings();
}

$$(".nav-item").forEach((item) => {
  item.addEventListener("click", () => showView(item.dataset.view));
});

/* ------------------------------------------------------------
   The sidebar
   ------------------------------------------------------------ */

function projectName(workspace) {
  if (!workspace) return "";
  const parts = String(workspace).replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || String(workspace);
}

/* The top bar says which project is open. When there is none, it says
   whose machine this is, which is the truth at that moment. */
function showActiveProject() {
  const topWorkspace = $("#topbar-workspace");
  if (!topWorkspace) return;
  const project = state.activeProject;
  if (project) {
    topWorkspace.textContent = projectName(project);
    topWorkspace.title = project;
  } else {
    topWorkspace.textContent = state.profile?.name || "This machine";
    topWorkspace.title = state.profile?.name || "This machine";
  }
}

/* The top bar of a conversation reads the conversation's name and the
   workspace it works in, the way the OpenWork header does. */
function showConversationHeader() {
  const title = $("#topbar-title");
  const workspace = $("#topbar-workspace");
  if (!title || !workspace) return;
  if (state.view !== "chat" || !state.session) {
    title.textContent = VIEW_TITLES[state.view] || "XELOXY";
    showActiveProject();
    return;
  }
  title.textContent = state.session.title || "Conversation";
  const folder = state.session.workspace || "";
  workspace.textContent = folder ? projectName(folder) : "No workspace";
  workspace.title = folder || "This conversation has no workspace yet";
}

function renderRail() {
  const projects = $("#rail-projects");
  if (projects) {
    projects.innerHTML = "";
    (state.workspaces || []).forEach((workspace) => {
      const expanded = (state.expandedWorkspaces || []).includes(workspace);
      const row = document.createElement("li");
      row.className = "sidebar-row workspace-row";

      const link = document.createElement("button");
      link.className = "session-link";
      const dot = document.createElement("span");
      dot.className = "session-dot project";
      const label = document.createElement("span");
      label.className = "label";
      label.textContent = projectName(workspace);
      label.title = workspace;
      link.append(dot, label);
      link.addEventListener("click", async (event) => {
        event.stopPropagation();
        state.activeProject = workspace;
        showActiveProject();
        /* The project is remembered, so the app opens where it was left.
           The save is awaited, so the screen that opens next reads the
           project that was just chosen and not the one before it. */
        await saveSettings({ last_project: workspace });
        showView("projects");
      });
      row.appendChild(link);

      /* Expand / collapse the sessions that belong to this workspace. */
      const arrow = document.createElement("button");
      arrow.className = "icon-btn tiny workspace-arrow";
      arrow.textContent = expanded ? "▾" : "▸";
      arrow.title = expanded ? `Collapse ${projectName(workspace)}` : `Expand ${projectName(workspace)}`;
      arrow.setAttribute("aria-label", arrow.title);
      arrow.setAttribute("aria-expanded", expanded ? "true" : "false");
      arrow.addEventListener("click", (event) => {
        event.stopPropagation();
        toggleWorkspace(workspace);
      });
      row.appendChild(arrow);

      /* A conversation belongs to the workspace it was made in, so the
         workspace carries the button that starts one. */
      const add = document.createElement("button");
      add.className = "session-more workspace-add";
      add.textContent = "+";
      add.title = `New session in ${projectName(workspace)}`;
      add.setAttribute("aria-label", `New session in ${projectName(workspace)}`);
      add.addEventListener("click", (event) => {
        event.stopPropagation();
        openNewSession(workspace);
      });
      row.appendChild(add);

      const more = document.createElement("button");
      more.className = "session-more workspace-more";
      more.textContent = "⋯";
      more.title = `Actions for ${projectName(workspace)}`;
      more.setAttribute("aria-label", `Actions for ${projectName(workspace)}`);
      more.addEventListener("click", (event) => {
        event.stopPropagation();
        openWorkspaceMenu(more, workspace);
      });
      row.appendChild(more);
      projects.appendChild(row);

      /* When expanded, list the sessions that belong to this workspace. */
      if (expanded) {
        const sessions = (state.sessions || []).filter(
          (session) => session.workspace === workspace && !session.pinned,
        );
        for (const session of sessions) {
          const sessionRow = document.createElement("li");
          sessionRow.className = "sidebar-row workspace-session";
          const sessionLink = document.createElement("button");
          sessionLink.className = "session-link";
          sessionLink.style.paddingLeft = "34px";
          if (state.session && state.session.id === session.id) sessionLink.classList.add("active");
          const sessionLabel = document.createElement("span");
          sessionLabel.className = "label";
          sessionLabel.textContent = session.title || "Conversation";
          sessionLabel.title = session.title || "";
          sessionLink.appendChild(sessionLabel);
          sessionLink.addEventListener("click", () => openSession(session.id));
          sessionRow.appendChild(sessionLink);

          const sessionMore = document.createElement("button");
          sessionMore.className = "session-more";
          sessionMore.textContent = "⋯";
          sessionMore.title = "Rename, pin or delete this conversation";
          sessionMore.setAttribute("aria-label", `Actions for ${session.title || "conversation"}`);
          sessionMore.addEventListener("click", (event) => {
            event.stopPropagation();
            openSessionMenu(sessionMore, session);
          });
          sessionRow.appendChild(sessionMore);
          projects.appendChild(sessionRow);
        }
        /* A workspace with nothing in it says so, rather than looking
           broken. */
        if (!sessions.length) {
          const empty = document.createElement("li");
          empty.className = "workspace-empty";
          empty.textContent = "No chats yet";
          projects.appendChild(empty);
        }
      }
    });
  }

  const pinned = $("#rail-pinned");
  const pinnedGroup = $("#rail-pinned-group");
  if (pinned && pinnedGroup) {
    pinned.innerHTML = "";
    const list = (state.sessions || []).filter((session) => session.pinned);
    pinnedGroup.hidden = list.length === 0;
    for (const session of list) {
      const row = document.createElement("li");
      row.className = "sidebar-row";
      const link = document.createElement("button");
      link.className = "session-link";
      const dot = document.createElement("span");
      dot.className = "session-dot pinned";
      const label = document.createElement("span");
      label.className = "label";
      label.textContent = session.title || "Conversation";
      link.append(dot, label);
      link.addEventListener("click", () => openSession(session.id));
      row.appendChild(link);

      const more = document.createElement("button");
      more.className = "session-more";
      more.textContent = "⋯";
      more.title = "Rename, unpin or delete this conversation";
      more.setAttribute("aria-label", `Actions for ${session.title || "conversation"}`);
      more.addEventListener("click", (event) => {
        event.stopPropagation();
        openSessionMenu(more, session);
      });
      row.appendChild(more);
      pinned.appendChild(row);
    }
  }

  const workspaceName = $("#brand-workspace");
  if (workspaceName) {
    workspaceName.textContent = state.profile?.name || "XELOXY";
    workspaceName.title = state.profile?.name || "This machine";
  }
  showActiveProject();
}

/** Expand or collapse a workspace's sessions in the rail.
 *
 * The state is kept in the profile, so the tree comes back the way it was
 * left when the app opens again.
 */
async function toggleWorkspace(workspace) {
  const expanded = state.expandedWorkspaces || [];
  const index = expanded.indexOf(workspace);
  if (index >= 0) {
    expanded.splice(index, 1);
  } else {
    expanded.push(workspace);
  }
  state.expandedWorkspaces = expanded;
  renderRail();
  try {
    await saveSettings({ expanded_workspaces: expanded });
  } catch (err) {
    console.warn("the rail state could not be saved", err);
  }
}

/* ------------------------------------------------------------
   A conversation's menu: rename, pin, delete
   ------------------------------------------------------------ */

let sessionMenu = null;

function closeSessionMenu() {
  if (sessionMenu) {
    sessionMenu.remove();
    sessionMenu = null;
  }
}

/** Open the row menu beside its button, kept inside the window. */
function openSessionMenu(anchor, session) {
  closeSessionMenu();
  const menu = document.createElement("div");
  menu.className = "session-menu";
  menu.setAttribute("role", "menu");

  const addItem = (text, action, danger) => {
    const item = document.createElement("button");
    item.type = "button";
    item.className = "session-menu-item";
    if (danger) item.classList.add("danger");
    item.setAttribute("role", "menuitem");
    item.textContent = text;
    item.addEventListener("click", (event) => {
      event.stopPropagation();
      closeSessionMenu();
      action();
    });
    menu.appendChild(item);
  };

  addItem(session.pinned ? "Unpin" : "Pin to top", () => setSessionPinned(session, !session.pinned));
  addItem("Rename", () => renameSession(session));
  const divider = document.createElement("div");
  divider.className = "session-menu-divider";
  menu.appendChild(divider);
  addItem("Delete", () => confirmDeleteSession(session), true);

  document.body.appendChild(menu);
  const rect = anchor.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(rect.left, window.innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(rect.bottom + 4, window.innerHeight - menu.offsetHeight - 8))}px`;
  sessionMenu = menu;
  menu.querySelector(".session-menu-item")?.focus();
}

document.addEventListener("pointerdown", (event) => {
  if (!sessionMenu) return;
  if (sessionMenu.contains(event.target) || event.target.closest(".session-more")) return;
  closeSessionMenu();
});

/** Open the workspace menu beside its button, kept inside the window. */
function openWorkspaceMenu(anchor, folder) {
  closeSessionMenu();
  const menu = document.createElement("div");
  menu.className = "session-menu";
  menu.setAttribute("role", "menu");

  const addItem = (text, action, danger) => {
    const item = document.createElement("button");
    item.type = "button";
    item.className = "session-menu-item";
    if (danger) item.classList.add("danger");
    item.setAttribute("role", "menuitem");
    item.textContent = text;
    item.addEventListener("click", (event) => {
      event.stopPropagation();
      closeSessionMenu();
      action();
    });
    menu.appendChild(item);
  };

  addItem("Rename", () => renameWorkspace(folder));
  addItem("Open files", () => revealWorkspace(folder));
  addItem("Remove from list", () => removeWorkspace(folder), true);

  document.body.appendChild(menu);
  const rect = anchor.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(rect.left, window.innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(rect.bottom + 4, window.innerHeight - menu.offsetHeight - 8))}px`;
  sessionMenu = menu;
  menu.querySelector(".session-menu-item")?.focus();
}

/** The workspace entry in the settings, for a folder on this machine. */
function workspaceEntry(folder) {
  const wanted = String(folder || "").toLowerCase();
  return (state.settings?.workspaces || []).find(
    (item) => String(item.folder || "").toLowerCase() === wanted,
  );
}

/** Rename a workspace in the app's own dialog. */
async function renameWorkspace(folder) {
  const entry = workspaceEntry(folder);
  const name = await askForText(
    "Rename the workspace",
    "The conversations bound to it keep their history.",
    entry?.name || projectName(folder),
    entry?.name || projectName(folder),
  );
  if (!name) return;
  try {
    await api("/api/settings/workspaces/rename", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: entry?.id, name }),
    });
    await refreshSettings();
    await refreshSessions();
  } catch (err) {
    toast(err.message || "the workspace could not be renamed.", true);
  }
}

/** Open a workspace folder in the file manager. */
async function revealWorkspace(folder) {
  try {
    const result = await api("/api/workspace/reveal", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ folder }),
    });
    if (result.error) throw new Error(result.error);
  } catch (err) {
    toast(err.message || "the folder could not be opened.", true);
  }
}

/** Remove a workspace. Its conversations are kept. */
async function removeWorkspace(folder) {
  const entry = workspaceEntry(folder);
  if (!entry) {
    toast("that workspace is not bound in the settings.", true);
    return;
  }
  if (!confirm(`Remove the workspace "${entry.name || projectName(folder)}"? Its conversations are kept.`)) return;
  try {
    await api("/api/settings/workspaces/remove", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: entry.id }),
    });
    await refreshSettings();
    await refreshSessions();
  } catch (err) {
    toast(err.message || "the workspace could not be removed.", true);
  }
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") closeSessionMenu();
});

/** Rename a conversation in the app's own dialog. */
function renameSession(session) {
  modal.open(
    "Rename conversation",
    `<label class="section-note" for="rename-session-input">Name</label>
     <input id="rename-session-input" type="text" maxlength="120" value="${escapeHtml(session.title || "")}" style="margin:6px 0 14px" />
     <div style="display:flex;gap:8px;justify-content:flex-end">
       <button class="connect-btn" id="rename-cancel">Cancel</button>
       <button class="connect-btn primary" id="rename-save">Save</button>
     </div>`,
  );
  const field = $("#rename-session-input");
  field?.focus();
  field?.select();

  const save = async () => {
    const title = field.value.trim();
    if (!title) {
      toast("a conversation needs a name", true);
      field.focus();
      return;
    }
    try {
      await api(`/api/sessions/${encodeURIComponent(session.id)}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ title }),
      });
      modal.close();
      await refreshSessions();
      if (state.session && state.session.id === session.id) state.session.title = title;
    } catch (err) {
      toast(err.message || "the conversation could not be renamed", true);
    }
  };

  $("#rename-save")?.addEventListener("click", save);
  $("#rename-cancel")?.addEventListener("click", () => modal.close());
  field?.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      save();
    }
  });
}

/** Pin a conversation to the top, or let it fall back into recency order. */
async function setSessionPinned(session, pinned) {
  try {
    await api(`/api/sessions/${encodeURIComponent(session.id)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ pinned }),
    });
    await refreshSessions();
  } catch (err) {
    toast(err.message || "the conversation could not be pinned", true);
  }
}

/** Delete a conversation, after the person confirms in the app. */
function confirmDeleteSession(session) {
  modal.open(
    "Delete conversation",
    `<p class="section-note">Delete "${escapeHtml(session.title || "conversation")}"? Its transcript is removed from this machine and cannot be recovered.</p>
     <div style="display:flex;gap:8px;justify-content:flex-end;margin-top:14px">
       <button class="connect-btn" id="delete-cancel">Cancel</button>
       <button class="connect-btn danger" id="delete-confirm">Delete</button>
     </div>`,
  );
  $("#delete-cancel")?.addEventListener("click", () => modal.close());
  $("#delete-confirm")?.addEventListener("click", async () => {
    try {
      await api(`/api/sessions/${encodeURIComponent(session.id)}`, { method: "DELETE" });
      modal.close();
      await refreshSessions();
      if (state.session && state.session.id === session.id) {
        state.session = null;
        clearChatLog();
        restoreDraft("");
      }
    } catch (err) {
      toast(err.message || "the conversation could not be deleted", true);
    }
  });
}

$("#rail-show-more")?.addEventListener("click", () => {
  state.showAllSessions = !state.showAllSessions;
  renderRail();
});

$("#rail-collapse")?.addEventListener("click", () => {
  const app = $("#app");
  app.classList.toggle("rail-collapsed");
});

$("#rail-new-chat")?.addEventListener("click", async () => {
  await refreshSessions();
  openNewSession();
});

/* The group header's button adds a workspace. The folder is chosen with
   the operating system's own browser, so every drive is reachable. */
$("#rail-add-project")?.addEventListener("click", async () => {
  await addWorkspace();
});

/** Add a workspace and put it in the rail. */
async function addWorkspace() {
  const chosen = await askForWorkspace();
  if (!chosen) return;
  try {
    const result = await api("/api/settings/workspaces", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name: chosen.name, folder: chosen.folder }),
    });
    toast(result.message || "The workspace was added.");
    await refreshSettings();
    await refreshSessions();
  } catch (err) {
    toast(err.message || "the workspace could not be added", true);
  }
}

$("#session-search-btn")?.addEventListener("click", () => openSessionSearch());
$("#activity-btn")?.addEventListener("click", () => toggleTasks());
$("#history-back")?.addEventListener("click", () => history.back());
$("#history-forward")?.addEventListener("click", () => history.forward());

/* ------------------------------------------------------------
   The tasks drawer
   ------------------------------------------------------------ */

function toggleTasks(force) {
  const drawer = $("#tasks-drawer");
  if (!drawer) return;
  const open = force === undefined ? drawer.hidden : force;
  drawer.hidden = !open;
  $("#tasks-btn")?.classList.toggle("active", open);
  if (open) renderTasks();
}

$("#tasks-close")?.addEventListener("click", () => toggleTasks(false));

function renderTasks() {
  const body = $("#tasks-body");
  if (!body) return;
  const pending = state.approvals || [];
  const activity = state.activity || [];
  const parts = [];

  if (pending.length) {
    parts.push(`<h3 style="font-weight:600;margin-bottom:8px">Waiting for you</h3>`);
    for (const item of pending) {
      /* A request left over from a previous run cannot be answered, so
         it is named as such rather than offered as a question. */
      if (item.state === "abandoned") {
        parts.push(`<div class="panel" style="margin-bottom:8px">
          <strong>${escapeHtml(item.summary || item.capability)}</strong>
          <div class="section-note" style="margin:4px 0 8px">${escapeHtml(item.detail || "")} · left over from a previous run. The work it belonged to is no longer running.</div>
          <button class="connect-btn" data-approval-dismiss="${escapeHtml(item.id)}">Put it away</button>
        </div>`);
        continue;
      }
      parts.push(`<div class="panel" style="margin-bottom:8px">
        <strong>${escapeHtml(item.summary || item.capability)}</strong>
        <div class="section-note" style="margin:4px 0 8px">${escapeHtml(item.detail || "")}</div>
        <button class="connect-btn primary" data-approval-answer="once" data-approval-id="${escapeHtml(item.id)}">Allow once</button>
      </div>`);
    }
  }

  parts.push(`<h3 style="font-weight:600;margin:12px 0 8px">Activity</h3>`);
  if (!activity.length) {
    parts.push(`<p class="section-note">Nothing has happened yet.</p>`);
  } else {
    for (const entry of activity.slice(0, 40)) {
      parts.push(
        `<div class="mcp-detail-line" style="margin-bottom:4px"><span>${entry}</span></div>`,
      );
    }
  }
  body.innerHTML = parts.join("");

  $$("[data-approval-answer]", body).forEach((button) => {
    button.addEventListener("click", async () => {
      try {
        await api(`/api/approvals/${encodeURIComponent(button.dataset.approvalId)}`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ answer: button.dataset.approvalAnswer }),
        });
        await refreshApprovals();
        renderTasks();
      } catch (err) {
        toast(err.message || "the answer did not reach the gate", true);
      }
    });
  });

  $$("[data-approval-dismiss]", body).forEach((button) => {
    button.addEventListener("click", async () => {
      try {
        await api(`/api/approvals/${encodeURIComponent(button.dataset.approvalDismiss)}/dismiss`, {
          method: "POST",
        });
        await refreshApprovals();
        renderTasks();
      } catch (err) {
        toast(err.message || "the request could not be put away", true);
      }
    });
  });
}

/* ------------------------------------------------------------
   The conversations
   ------------------------------------------------------------ */

async function refreshSessions() {
  try {
    const data = await api("/api/sessions");
    const sessions = data.sessions || [];
    /* The screen is redrawn only when the list really changed, so the
       poll does not redraw the screen under the person's hands. */
    if (JSON.stringify(sessions) !== JSON.stringify(state.sessions)) {
      state.sessions = sessions;
      state.workspaces = data.workspaces || [];
      renderRail();
      redrawCurrentView();
    }
  } catch (err) {
    console.warn("sessions failed", err);
  }
}

async function openSession(id) {
  try {
    await saveDraftNow();
    const data = await api(`/api/sessions/${encodeURIComponent(id)}`);
    const session = data.session;
    if (!session) return;
    state.session = session;
    clearChatLog();
    /* The Retry button offers the last thing the person said. A
       conversation opened from history has one, and without it the button
       would be on the screen doing nothing at all. The old value is
       cleared first, so a conversation with no message of its own does
       not inherit the last one from the conversation before it. */
    let lastUser = "";
    state.lastUserMessage = "";
    for (const message of session.messages || []) {
      const role = message.role === "user" ? "user" : "agent";
      if (role === "user") {
        lastUser = message.content;
        state.lastUserMessage = lastUser;
      }
      appendMessage(role, message.content);
    }
    restoreDraft(session.draft);
    renderRail();
    renderWorkspaceSelect();
    showView("chat");
    showConversationHeader();
  } catch (err) {
    toast(err.message || "that conversation could not be opened", true);
  }
}

function clearChatLog() {
  const log = $("#chat-log");
  if (!log) return;
  log.innerHTML = "";
  const col = document.createElement("div");
  col.className = "message-col";
  col.id = "message-col";
  log.appendChild(col);
}

function messageColumn() {
  let col = $("#message-col");
  if (!col) {
    clearChatLog();
    col = $("#message-col");
  }
  return col;
}

/* One line in the transcript. The text is inserted as text, never as
   markup, so a reply cannot inject anything into the page. */
function appendMessage(role, text) {
  const col = messageColumn();
  if (!col) return;
  const row = document.createElement("div");
  row.className = role === "user" ? "msg-user" : "msg-agent";

  if (role === "user") {
    const bubble = document.createElement("div");
    bubble.className = "bubble";
    bubble.textContent = text;
    row.appendChild(bubble);
  } else {
    const body = document.createElement("div");
    body.className = "text";
    body.textContent = text;
    row.appendChild(body);
  }

  const actions = document.createElement("div");
  actions.className = "msg-actions";
  const copy = document.createElement("button");
  copy.className = "msg-action";
  copy.textContent = "Copy";
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(text);
      toast("Copied.");
    } catch {
      toast("The clipboard is not available.", true);
    }
  });
  actions.appendChild(copy);

  if (role === "agent") {
    /* The Retry button offers the last thing the person said. Without
       one there is nothing to retry, so the button is not put on the
       screen: a button that does nothing is a small lie. */
    if (state.lastUserMessage) {
      const retry = document.createElement("button");
      retry.className = "msg-action";
      retry.textContent = "Retry";
      retry.addEventListener("click", () => {
        if (state.lastUserMessage) sendChatMessage(state.lastUserMessage);
      });
      actions.appendChild(retry);
    }
  }

  row.appendChild(actions);
  col.appendChild(row);
  const log = $("#chat-log");
  if (log) log.scrollTop = log.scrollHeight;
  return row;
}

/* A tool step, the way the OpenWork transcript shows it: a left rail with
   the verb and the file. */
function appendStep(verb, target) {
  const col = messageColumn();
  if (!col) return;
  const step = document.createElement("div");
  step.className = "step";
  const v = document.createElement("span");
  v.className = "verb";
  v.textContent = verb;
  step.appendChild(v);
  if (target) {
    const path = document.createElement("span");
    path.className = "path";
    path.textContent = target;
    step.appendChild(path);
  }
  col.appendChild(step);
  const log = $("#chat-log");
  if (log) log.scrollTop = log.scrollHeight;
}

/* The progress panel above the composer. It counts the steps of the run in
   flight and lists them when it is opened. */
function renderProgress() {
  const panel = $("#progress-panel");
  if (!panel) return;
  const steps = state.steps || [];
  panel.hidden = steps.length === 0;
  const label = $("#progress-label");
  if (label) label.textContent = `Progress · ${steps.length}`;
  const body = $("#progress-body");
  if (body) {
    body.innerHTML = steps
      .map((step) => `<div class="mcp-detail-line"><span>${escapeHtml(step)}</span></div>`)
      .join("");
  }
}

$("#progress-toggle")?.addEventListener("click", () => {
  const body = $("#progress-body");
  if (body) body.hidden = !body.hidden;
});

/* The live events. The app publishes what really happened: the avatar
   state, the engine state and the status lines. */
function connectEvents() {
  if (!window.EventSource) return;
  const source = new EventSource("/api/events");
  source.onmessage = (event) => {
    let payload;
    try {
      payload = JSON.parse(event.data);
    } catch {
      return;
    }
    const type = payload.type || payload.event;
    if (type === "avatar_state") {
      const name = payload.state || "idle";
      const chip = $("#task-chip");
      if (chip) chip.textContent = name === "idle" ? "Idle" : name;
      avatar.three?.setState?.(name);
      if (name === "awaiting_approval" || name === "executing") {
        state.steps = state.steps || [];
        if (!state.steps.includes(name)) state.steps.push(name);
        renderProgress();
      }
    }
    if (type === "status" && payload.message) {
      state.activity = state.activity || [];
      state.activity.unshift(payload.message);
      state.activity = state.activity.slice(0, 60);
      if (state.steps && state.steps.length < 40) {
        state.steps.push(payload.message);
        renderProgress();
      }
    }
    if (type === "chat_delta" && state.activeRun && payload.run_id === state.activeRun.id) {
      state.activeRun.text += payload.text || "";
      state.activeRun.body.style.color = "";
      state.activeRun.body.textContent = state.activeRun.text;
      const log = $("#chat-log");
      if (log) log.scrollTop = log.scrollHeight;
    }
    if (type === "engine_state") {
      refreshStatus();
    }
  };
  source.onerror = () => {
    /* The stream closes when the app restarts; the next poll picks up. */
  };
}

/* ------------------------------------------------------------
   The composer
   ------------------------------------------------------------ */

const input = $("#chat-input");

input?.addEventListener("input", () => {
  input.style.height = "auto";
  input.style.height = `${Math.min(input.scrollHeight, 220)}px`;
  refreshSendButton();
  scheduleDraftSave();
});

/* The Run task button is only a button when there is a task to run.
   While the composer is empty it is disabled, and it says why, so it is
   never a control that looks ready and does nothing. */
function refreshSendButton() {
  const button = $("#chat-send");
  if (!button || state.running) return;
  const hasTask = Boolean((input?.value || "").trim());
  button.disabled = !hasTask;
  button.title = hasTask ? "Run task" : "Type something to run";
}

/* ------------------------------------------------------------
   Drafts
   A draft belongs to the conversation it was typed in, so
   switching away and back finds it again. It is saved a moment
   after typing stops, and it never touches the recency stamp.
   ------------------------------------------------------------ */

let draftTimer = null;

/** Save what is in the composer against the open conversation. */
async function saveDraftNow(text) {
  if (!input) return;
  const value = text ?? input.value;
  const id = state.session?.id;
  if (!id) {
    // A conversation that does not exist yet has nowhere to keep a draft.
    // The text stays in the composer until the first message makes one.
    return;
  }
  if (state.savedDraft === value) return;
  state.savedDraft = value;
  try {
    await api(`/api/sessions/${encodeURIComponent(id)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ draft: value }),
    });
  } catch {
    /* A draft is not worth an error on screen. It stays in memory. */
  }
}

/** Save a moment after typing stops, so a keystroke is not a request. */
function scheduleDraftSave() {
  if (draftTimer) clearTimeout(draftTimer);
  draftTimer = setTimeout(() => {
    draftTimer = null;
    saveDraftNow();
  }, 1200);
}

/** Put a saved draft back in the composer, sized to fit it. */
function restoreDraft(text) {
  if (!input) return;
  input.value = text || "";
  state.savedDraft = input.value;
  input.style.height = "auto";
  input.style.height = `${Math.min(input.scrollHeight, 220)}px`;
  refreshSendButton();
}

input?.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    sendChatMessage();
  }
});

$("#chat-form")?.addEventListener("submit", (event) => {
  event.preventDefault();
  if (state.running) {
    stopChat();
    return;
  }
  sendChatMessage();
});

$("#chat-mic-btn")?.addEventListener("click", () => toggleListening());

$("#chat-file")?.addEventListener("change", async (event) => {
  const file = event.target.files?.[0];
  event.target.value = "";
  if (!file) return;
  if (file.size > 256 * 1024) {
    toast(`${file.name} is ${Math.round(file.size / 1024)} KB. The limit for one file is 256 KB.`, true);
    return;
  }
  let text;
  try {
    text = await file.text();
  } catch {
    toast(`${file.name} could not be read as text.`, true);
    return;
  }
  const block = `File: ${file.name}\n${text}`;
  input.value = input.value ? `${input.value}\n\n${block}` : block;
  input.focus();
});

async function sendChatMessage(text) {
  const prompt = (text ?? input?.value ?? "").trim();
  if (!prompt || state.running) return;
  state.lastUserMessage = prompt;
  if (input) input.value = "";
  setRunning(true);
  appendMessage("user", prompt);
  await ensureSession(prompt);
  saveSessionMessage("user", prompt);
  // What was typed is now in the transcript, so the draft is gone.
  if (draftTimer) {
    clearTimeout(draftTimer);
    draftTimer = null;
  }
  saveDraftNow("");

  const runId = `run-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  const pending = document.createElement("div");
  pending.className = "msg-agent";
  const pendingText = document.createElement("div");
  pendingText.className = "text";
  pendingText.style.color = "var(--dls-muted)";
  pendingText.textContent = "Thinking…";
  pending.appendChild(pendingText);
  messageColumn()?.appendChild(pending);
  /* The live fragments write into this row; the finished reply replaces it. */
  state.activeRun = { id: runId, body: pendingText, text: "" };
  const log = $("#chat-log");
  if (log) log.scrollTop = log.scrollHeight;

  const abort = new AbortController();
  state.abort = abort;

  try {
    const body = { message: prompt, run_id: runId };
    if (state.session?.id) body.conversation = state.session.id;
    if (state.selectedModel) body.model = state.selectedModel;
    if (state.selectedEffort) body.effort = state.selectedEffort;
    /* The camera is the agent's eyes: while it is on, the frame it read
       last rides along with the message, so a model that can see looks at
       the picture and reads the words in the same turn. The frame only
       travels while the consent stands and the person has not taken it
       off. */
    if (state.capturing && state.cameraFrame && state.cameraConsentLive && !state.cameraDetached) {
      body.image = state.cameraFrame;
    }
    const data = await api("/api/chat", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      signal: abort.signal,
    });
    pending.remove();
    /* The server answers {ok, reply: {reply, model, engine, ...}}. The text
       is inside that object; reading it as the object renders "[object
       Object]" and loses the model that answered. */
    const result = data.reply && typeof data.reply === "object" ? data.reply : data;
    const reply = typeof result.reply === "string" ? result.reply : "(no reply)";
    /* When the frame could not be sent, the reason is shown, so nobody
       is told the agent looked when it did not. */
    if (result.note) toast(result.note);
    state.lastUsedModel = result.model || null;
    state.lastUsedEngine = result.engine || null;
    appendMessage("agent", reply);
    saveSessionMessage("assistant", reply);
    await refreshStatus();
    /* When the person asked for spoken replies, the face reads the answer
       and the mouth follows the sound. */
    if (state.settings?.speak_replies) speakText(reply);
  } catch (err) {
    pending.remove();
    if (err.name === "AbortError") {
      appendMessage("agent", "Stopped.");
    } else {
      appendMessage("agent", `The request failed: ${err.message}`);
      toast(err.message, true);
    }
  } finally {
    state.abort = null;
    state.activeRun = null;
    setRunning(false);
  }
}

function stopChat() {
  if (state.abort) {
    state.abort.abort();
    toast("Stopping…");
  }
}

function setRunning(running) {
  state.running = running;
  const button = $("#chat-send");
  if (!button) return;
  button.classList.toggle("busy", running);
  button.title = running ? "Stop" : "Run task";
  button.setAttribute("aria-label", running ? "Stop" : "Run task");
  button.innerHTML = running
    ? `<svg viewBox="0 0 24 24" width="12" height="12" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>`
    : `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5M5 12l7-7 7 7"/></svg>`;
  /* While the run is going the button is Stop, and it is always ready.
     When the run is over it goes back to being Run task, and it is only
     ready when there is something to run. */
  if (!running) refreshSendButton();
}

/* A new conversation takes its name from the first thing the person says,
   so the rail reads like a list of what they were working on. */
function sessionTitleFrom(text) {
  const line = String(text ?? "").replace(/\s+/g, " ").trim();
  if (!line) return "New session";
  return line.length > 60 ? `${line.slice(0, 57).trimEnd()}…` : line;
}

async function ensureSession(title) {
  if (state.session) return state.session;
  try {
    const data = await api("/api/sessions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title: sessionTitleFrom(title),
        workspace: currentWorkspace(),
      }),
    });
    state.session = data.session || data;
    await refreshSessions();
    return state.session;
  } catch (err) {
    console.warn("the conversation could not be created", err);
    return null;
  }
}

async function saveSessionMessage(role, content) {
  const session = state.session;
  if (!session) return;
  try {
    await api(`/api/sessions/${encodeURIComponent(session.id)}/messages`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ role, content }),
    });
  } catch (err) {
    console.warn("the message was not saved", err);
  }
}

/* ------------------------------------------------------------
   The engine, model and effort pickers
   ------------------------------------------------------------ */

/** The workspace the conversation in front of the person works in. */
function currentWorkspace() {
  return state.session?.workspace || "";
}

/** Show the workspace the conversation works in, or that it has none. */
function renderWorkspaceSelect() {
  const label = $("#chat-workspace-label");
  if (!label) return;
  const folder = currentWorkspace();
  label.textContent = folder ? projectName(folder) : "No workspace";
  const button = $("#chat-workspace");
  if (button) {
    button.title = folder
      ? `The folder this conversation works in: ${folder}`
      : "Choose the folder this conversation works in";
  }
}

/** Choose the folder a conversation works in. */
$("#chat-workspace")?.addEventListener("click", () => {
  /* The chip in a conversation is read-only: the conversation belongs to
     the workspace it was made in. Moving it is done from the menu. */
  toast("This conversation works in its workspace. Use the conversation menu to move it.");
});

/** Move a conversation to another workspace. */
/* The engine is a small chip beside the model. The reason for the routing
   sits in the tooltip, so the chip stays short. */
function renderEngineSelect() {
  const label = $("#chat-engine-label");
  if (!label) return;
  const choice = state.status?.engine_choice || state.engineChoice || "auto";
  state.engineChoice = choice === "open_code" ? "opencode" : String(choice).toLowerCase();
  label.textContent =
    state.engineChoice === "rig" ? "Rig" : state.engineChoice === "opencode" ? "OpenCode" : "Auto";
  const button = $("#chat-engine");
  if (button) button.title = engineReason(state.engineChoice);
}

/** Why the engine is what it is. */
function engineReason(choice) {
  if (choice === "rig") {
    return "Rig runs in this process and applies the effort level. Experimental.";
  }
  if (choice === "opencode") {
    return "OpenCode runs as the supervised sidecar. It has the tools.";
  }
  return "Auto picks by what the task needs: OpenCode for tasks that use tools, Rig when an effort level must be applied.";
}

$("#chat-engine")?.addEventListener("click", () => {
  const choice = state.engineChoice;
  modal.open(
    "Engine",
    `<p class="section-note" style="margin-bottom:12px">The engine that runs this task. Rig runs in this process; OpenCode runs as the supervised sidecar.</p>
     <div class="grid-cards">
       <button class="card-tile" data-engine-choice="auto" style="text-align:left">
         <strong>Auto${choice === "auto" ? " ✓" : ""}</strong>
         <span>${escapeHtml(engineReason("auto"))}</span>
       </button>
       <button class="card-tile" data-engine-choice="opencode" style="text-align:left">
         <strong>OpenCode${choice === "opencode" ? " ✓" : ""}</strong>
         <span>${escapeHtml(engineReason("opencode"))}</span>
       </button>
       <button class="card-tile" data-engine-choice="rig" style="text-align:left">
         <strong>Rig${choice === "rig" ? " ✓" : ""}</strong>
         <span>${escapeHtml(engineReason("rig"))}</span>
       </button>
     </div>`,
  );
  $$("[data-engine-choice]", $("#modal-body")).forEach((button) => {
    button.addEventListener("click", async () => {
      const engine = button.dataset.engineChoice;
      try {
        await api("/api/engine/select", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ engine }),
        });
        state.engineChoice = engine;
        await refreshStatus();
        modal.close();
      } catch (err) {
        toast(err.message || "the engine could not be changed", true);
      }
    });
  });
});

$("#chat-model")?.addEventListener("click", () => openModelPicker($("#chat-model")));

/* Connect a provider: a centred modal with a filter and a Connect action
   for each provider. The key goes to the operating system's credential
   store and is never shown again. */
function openProviderDirectory(filter = "") {
  const providers = state.providers || [];
  const needle = filter.trim().toLowerCase();
  const rows = providers
    .filter((provider) => {
      if (!needle) return true;
      const d = provider.definition;
      return `${d.name} ${d.id} ${(d.tags || []).join(" ")}`
        .toLowerCase()
        .includes(needle);
    })
    .map((provider) => {
      const d = provider.definition;
      const action = provider.connected
        ? `<span class="v-badge local">Connected</span>`
        : `<button class="connect-btn" data-connect-provider="${escapeHtml(d.id)}">Connect</button>`;
      return `<div class="card-tile">
          <strong>${escapeHtml(d.name)}</strong>
          <span>${escapeHtml(d.base_url)}</span>
          ${
            provider.masked_key
              ? `<span class="section-note">key ${escapeHtml(provider.masked_key)}</span>`
              : ""
          }
          ${action}
        </div>`;
    })
    .join("");

  modal.open(
    "Connect a provider",
    `<p class="section-note" style="margin-bottom:12px">The key is stored in the operating system's credential store. It is never written to a file the app owns, and it is never shown again.</p>
     <input id="provider-filter" type="text" placeholder="Search by name" style="margin-bottom:12px" />
     <div class="grid-cards" id="provider-list">${
       rows || `<p class="section-note">Nothing matches.</p>`
     }</div>`,
  );

  const field = $("#provider-filter");
  const list = $("#provider-list");
  field?.addEventListener("input", () => {
    const value = field.value;
    openProviderDirectory(value);
    const again = $("#provider-filter");
    if (again) {
      again.focus();
      again.setSelectionRange(again.value.length, again.value.length);
    }
  });

  $$("[data-connect-provider]", list).forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.connectProvider;
      const provider = providers.find((p) => p.definition.id === id);
      const key = await askForText(
        `Connect ${provider?.definition.name || id}`,
        "The key is stored in the credential store on this machine.",
        "Paste the key",
      );
      if (!key) return;
      button.disabled = true;
      try {
        await api("/api/providers/connect", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, key }),
        });
        toast(`${provider?.definition.name || id} is connected.`);
        await refreshProviders();
        await refreshModels();
        modal.close();
        if (state.view === "settings") await renderSettingsTab();
      } catch (err) {
        toast(err.message || "the provider could not be connected.", true);
        button.disabled = false;
      }
    });
  });
}

/* ------------------------------------------------------------
   The model picker: a popover beside the chip
   ------------------------------------------------------------ */

let modelPopover = null;

/** Close the model popover. */
function closeModelPopover() {
  if (modelPopover) {
    modelPopover.remove();
    modelPopover = null;
  }
}

/** Put a popover beside its button, inside the window. */
function placePopover(pop, anchor) {
  const rect = anchor.getBoundingClientRect();
  const width = pop.offsetWidth;
  const height = pop.offsetHeight;
  let left = rect.left;
  if (left + width > window.innerWidth - 8) left = window.innerWidth - width - 8;
  if (left < 8) left = 8;
  let top = rect.bottom + 6;
  if (top + height > window.innerHeight - 8) {
    top = Math.max(8, rect.top - height - 6);
  }
  pop.style.left = `${left}px`;
  pop.style.top = `${top}px`;
}

/** The models, with the ones that are the same model shown once.
 *
 * A model that two providers both serve is one model to the person, so it
 * is listed once and the providers that carry it are named together.
 */
function visibleModels() {
  const seen = new Map();
  for (const model of state.modelOptions || []) {
    const key = String(model.model || model.display_name || model.id).toLowerCase();
    const existing = seen.get(key);
    if (existing) {
      const provider = model.provider_name || model.provider_id || "";
      if (provider && !existing.providers.includes(provider)) {
        existing.providers.push(provider);
      }
      continue;
    }
    seen.set(key, {
      ...model,
      providers: [model.provider_name || model.provider_id || ""].filter(Boolean),
    });
  }
  return [...seen.values()];
}

/** The two letters a model is marked with. */
function modelMark(model) {
  const name = String(model.display_name || model.model || "?");
  const words = name.split(/[\s._-]+/).filter(Boolean);
  if (words.length >= 2) {
    return (words[0][0] + words[1][0]).toUpperCase();
  }
  return name.slice(0, 2).toUpperCase();
}

/** One row of the model list. */
function modelRow(model, selected) {
  const providers = model.providers.length ? model.providers.join(" · ") : model.provider_id || "";
  const tags = [];
  if (model.local) tags.push("local");
  if (model.effort_levels?.length) tags.push("effort");
  const pinned = (state.pinnedModels || []).includes(model.id);
  return `<div class="model-row${selected ? " selected" : ""}" data-model-id="${escapeHtml(model.id)}" role="option" aria-selected="${selected ? "true" : "false"}" tabindex="-1">
    <span class="model-mark" aria-hidden="true">${escapeHtml(modelMark(model))}</span>
    <span class="model-text">
      <span class="model-name">${escapeHtml(model.display_name || model.model)}</span>
      <span class="model-sub">${escapeHtml(providers)}</span>
    </span>
    ${tags.length ? `<span class="model-tags">${tags.map((tag) => `<span class="model-tag">${escapeHtml(tag)}</span>`).join("")}</span>` : ""}
    <button class="model-pin${pinned ? " pinned" : ""}" data-pin-model="${escapeHtml(model.id)}" title="${pinned ? "Unpin this model" : "Pin this model"}" aria-label="${pinned ? "Unpin this model" : "Pin this model"}">
      <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l-1 6 3 3v2H7v-2l3-3-1-6z"/><path d="M12 15v5"/></svg>
    </button>
  </div>`;
}

/** Open the model picker beside the chip it was opened from. */
function openModelPicker(anchor) {
  closeModelPopover();
  const models = visibleModels();
  const pinned = models.filter((model) => (state.pinnedModels || []).includes(model.id));
  const rest = models.filter((model) => !(state.pinnedModels || []).includes(model.id));

  /* The models are grouped by the provider that serves them, so a long
     list can be read at a glance. */
  const groups = new Map();
  for (const model of rest) {
    const key = model.provider_name || model.provider_id || "Other";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(model);
  }

  const groupHtml = [...groups.entries()]
    .map(
      ([provider, list]) => `<div class="model-group">
        <div class="model-group-head">${escapeHtml(provider)}</div>
        ${list.map((model) => modelRow(model, model.id === state.selectedModel)).join("")}
      </div>`,
    )
    .join("");

  const pop = document.createElement("div");
  pop.className = "popover model-popover";
  pop.setAttribute("role", "dialog");
  pop.setAttribute("aria-label", "Choose a model");
  pop.innerHTML = `
    <div class="popover-search">
      <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M16 16l4 4"/></svg>
      <input type="text" id="model-search" placeholder="Search models..." autocomplete="off" />
    </div>
    <div class="popover-list" id="model-list">
      ${pinned.length ? `<div class="model-group"><div class="model-group-head">Pinned</div>${pinned.map((model) => modelRow(model, model.id === state.selectedModel)).join("")}</div>` : ""}
      ${groupHtml || `<p class="popover-empty">No model is available yet. Connect a provider and its models appear here.</p>`}
    </div>
    <div class="popover-foot">
      <button class="popover-foot-row" id="model-effort">
        <span>Effort</span>
        <span class="popover-foot-value" id="model-effort-value">${escapeHtml(state.selectedEffort || "Default")}</span>
        <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M9 6l6 6-6 6"/></svg>
      </button>
      <div class="popover-foot-links">
        <button id="model-connect-provider">Connect more providers</button>
        <button id="model-all-models">All models</button>
      </div>
    </div>`;
  document.body.appendChild(pop);
  placePopover(pop, anchor);
  modelPopover = pop;

  const search = $("#model-search");
  search?.focus();

  const filter = () => {
    const needle = (search?.value || "").trim().toLowerCase();
    $$(".model-row", pop).forEach((row) => {
      const text = row.textContent.toLowerCase();
      row.hidden = needle.length > 0 && !text.includes(needle);
    });
    $$(".model-group", pop).forEach((group) => {
      const any = $$(".model-row", group).some((row) => !row.hidden);
      group.hidden = !any;
    });
  };
  search?.addEventListener("input", filter);

  $$("[data-model-id]", pop).forEach((row) => {
    row.addEventListener("click", async (event) => {
      if (event.target.closest("[data-pin-model]")) return;
      closeModelPopover();
      /* The effort is carried over and re-checked against the new model,
         so a level the new model does not take is reset with a notice
         rather than dropped in silence. */
      await selectModel(row.dataset.modelId || null, null, true);
    });
  });

  $$("[data-pin-model]", pop).forEach((button) => {
    button.addEventListener("click", async (event) => {
      event.stopPropagation();
      await togglePinnedModel(button.dataset.pinModel);
      openModelPicker(anchor);
    });
  });

  $("#model-effort")?.addEventListener("click", () => openEffortMenu(anchor));
  $("#model-connect-provider")?.addEventListener("click", () => {
    closeModelPopover();
    openProviderDirectory();
  });
  $("#model-all-models")?.addEventListener("click", () => {
    closeModelPopover();
    showView("settings");
  });
}

/** Pin a model, or let it fall back. The pins are kept in the profile. */
async function togglePinnedModel(modelId) {
  const pinned = state.pinnedModels || [];
  const index = pinned.indexOf(modelId);
  if (index >= 0) pinned.splice(index, 1);
  else pinned.push(modelId);
  state.pinnedModels = pinned;
  try {
    await saveSettings({ pinned_models: pinned });
  } catch (err) {
    console.warn("the pinned models could not be saved", err);
  }
}

/** The effort levels, as a submenu of the model picker. */
function openEffortMenu(anchor) {
  closeModelPopover();
  const model = state.modelOptions.find((m) => m.id === state.selectedModel);
  const levels = (model && model.effort_levels) || [];
  const name = model ? model.display_name || model.model : "the model";

  const pop = document.createElement("div");
  pop.className = "popover effort-popover";
  pop.setAttribute("role", "dialog");
  pop.setAttribute("aria-label", "Reasoning effort");
  pop.innerHTML = `
    <div class="popover-head">
      <button class="popover-back" id="effort-back" title="Back to the models" aria-label="Back to the models">
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 6l-6 6 6 6"/></svg>
      </button>
      <span class="popover-head-text">
        <strong>Effort</strong>
        <span>${escapeHtml(name)}</span>
      </span>
    </div>
    <p class="popover-note">${escapeHtml(effortNote(model))}</p>
    <div class="popover-list effort-list">
      <button class="effort-row${!state.selectedEffort ? " selected" : ""}" data-effort="" role="option" aria-selected="${!state.selectedEffort}">
        <span>Default</span>
        ${!state.selectedEffort ? '<span class="effort-check">✓</span>' : ""}
      </button>
      ${levels
        .map(
          (level) => `<button class="effort-row${state.selectedEffort === level ? " selected" : ""}" data-effort="${escapeHtml(level)}" role="option" aria-selected="${state.selectedEffort === level}">
            <span>${escapeHtml(level.charAt(0).toUpperCase() + level.slice(1))}</span>
            ${state.selectedEffort === level ? '<span class="effort-check">✓</span>' : ""}
          </button>`,
        )
        .join("")}
    </div>`;
  document.body.appendChild(pop);
  placePopover(pop, anchor);
  modelPopover = pop;

  $("#effort-back")?.addEventListener("click", () => openModelPicker(anchor));
  $$("[data-effort]", pop).forEach((row) => {
    row.addEventListener("click", async () => {
      closeModelPopover();
      await selectModel(state.selectedModel, row.dataset.effort || null);
    });
  });
}

/** One line about where the levels come from. */
function effortNote(model) {
  if (!model) return "Choose a model first.";
  if (!model.effort_levels?.length) {
    return "This model does not report any levels.";
  }
  if (model.effort_source?.url) {
    return `The levels ${model.display_name || model.model} documents. Read ${model.effort_source.read_on}.`;
  }
  return "The levels this model reports.";
}

document.addEventListener("pointerdown", (event) => {
  if (!modelPopover) return;
  if (modelPopover.contains(event.target)) return;
  if (event.target.closest("#chat-model, #new-model")) return;
  closeModelPopover();
});

document.addEventListener("keydown", (event) => {
  if (!modelPopover) return;
  if (event.key === "Escape") {
    closeModelPopover();
    return;
  }
  /* The list is walked with the arrow keys, and the row under the cursor
     is chosen with Enter. */
  const rows = $$(".model-row:not([hidden]), .effort-row, .setup-choice", modelPopover);
  if (!rows.length) return;
  const current = rows.indexOf(modelPopover.querySelector(".row-cursor"));
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const step = event.key === "ArrowDown" ? 1 : -1;
    const next = current < 0 ? (step > 0 ? 0 : rows.length - 1) : (current + step + rows.length) % rows.length;
    rows.forEach((row) => row.classList.remove("row-cursor"));
    rows[next].classList.add("row-cursor");
    rows[next].scrollIntoView({ block: "nearest" });
    return;
  }
  if (event.key === "Enter" && current >= 0) {
    event.preventDefault();
    rows[current].click();
  }
});

async function selectModel(modelId, effort, keepEffort = false) {
  try {
    const data = await api("/api/models/select", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        model: modelId,
        effort: effort === undefined ? state.selectedEffort : effort || null,
        keep_effort: keepEffort,
      }),
    });
    state.selectedModel = data.selected || null;
    state.selectedEffort = data.effort || null;
    renderModelSelect();
    renderNewSessionSelects();
    /* The effort belongs to the model, so a model change can reset it.
       The answer says what happened, and the notice is shown rather than
       swallowed. */
    if (data.notice) toast(data.notice);
  } catch (err) {
    toast(err.message || "the model could not be changed", true);
  }
}

function renderModelSelect() {
  const label = $("#chat-model-label");
  if (!label) return;
  const model = state.modelOptions.find((m) => m.id === state.selectedModel);
  const name = model ? model.display_name : "Auto";
  const effort = state.selectedEffort ? ` · ${state.selectedEffort}` : "";
  label.textContent = `${name}${effort}`;
}

/* The effort lives in the model picker, so the composer carries one chip
   for the model and one for the engine. */
function renderEffortSelect() {
  const value = $("#model-effort-value");
  if (value) value.textContent = state.selectedEffort || "Default";
}

/* ------------------------------------------------------------
   The providers and the models
   ------------------------------------------------------------ */

async function refreshProviders() {
  try {
    const data = await api("/api/providers");
    state.providers = data.providers || [];
    redrawCurrentView();
  } catch (err) {
    console.warn("providers failed", err);
  }
}

async function refreshModels() {
  try {
    const data = await api("/api/models");
    state.models = data.models || [];
    state.modelOptions = data.models || [];
    state.selectedModel = data.selected || null;
    state.selectedEffort = data.effort || null;
    state.routingMode = data.routing_mode || state.routingMode;
    renderModelSelect();
    renderEffortSelect();
    redrawCurrentView();
  } catch (err) {
    console.warn("models failed", err);
  }
}

/* ------------------------------------------------------------
   The screens
   ------------------------------------------------------------ */

/* A screen that is filled from data has to be redrawn when the data
   arrives. Otherwise it shows what was there when it was opened: the
   dashboard says there are no conversations on a machine that has
   conversations, until the person goes to another screen and comes
   back.

   The settings screens read the same data they ask for, so the redraw
   is guarded: a screen that is being drawn does not draw itself
   again. */
let drawingSettings = false;

async function redrawCurrentView() {
  if (state.view === "dashboard") {
    openDashboard();
    return;
  }
  if (state.view === "mcp") {
    await openMcpManager();
    return;
  }
  if (state.view === "settings") {
    if (drawingSettings) return;
    drawingSettings = true;
    try {
      await renderSettingsTab();
    } finally {
      drawingSettings = false;
    }
  }
}

function screenHtml(id, inner) {
  const section = $(`#view-${id}`);
  if (!section) return;
  section.innerHTML = `<div class="screen"><div class="screen-inner">${inner}</div></div>`;
}

/* The settings are a set of screens, the way the OpenWork settings are:
   a grouped navigation on the left and a hub of cards that opens them. */
const SETTINGS_GROUPS = [
  {
    label: "Workspace",
    items: [
      ["providers", "Preferences", "Default model, providers and reasoning."],
      ["permissions", "Permissions", "Authorised folders and standing grants."],
      ["library", "Library", "The skills this machine holds."],
      ["advanced", "Advanced", "Runtime, hardware and outbound connections."],
    ],
  },
  {
    label: "Global",
    items: [
      ["engines", "Engines", "The two engines, and their updates."],
      ["local-models", "Ollama", "The local models and their fit."],
      ["appearance", "Appearance", "Theme, accent and display."],
      ["voice", "Voice & avatar", "The voice and the face."],
    ],
  },
];

let settingsTab = "hub";

function settingsNav() {
  return SETTINGS_GROUPS.map(
    (group) => `<div class="settings-group">
      <span class="settings-group-label">${escapeHtml(group.label)}</span>
      ${group.items
        .map(
          ([id, label]) =>
            `<button class="settings-tab ${id === settingsTab ? "active" : ""}" data-settings-tab="${id}"${
              id === settingsTab ? ' aria-current="page"' : ""
            }>${escapeHtml(label)}</button>`,
        )
        .join("")}
    </div>`,
  ).join("");
}

function openSettings() {
  const section = $("#view-settings");
  if (!section) return;
  section.innerHTML = `<div class="screen"><div class="screen-inner settings-layout">
      <div>
        <div class="settings-brand">
          <button class="settings-back" id="settings-back">← Back to app</button>
          <span class="settings-title">Settings</span>
        </div>
        ${settingsNav()}
      </div>
      <div id="settings-body" class="settings-body"></div>
    </div></div>`;

  $$("[data-settings-tab]").forEach((button) => {
    button.addEventListener("click", () => {
      settingsTab = button.dataset.settingsTab;
      openSettings();
    });
  });
  $("#settings-back")?.addEventListener("click", () => {
    settingsTab = "hub";
    showView("dashboard");
  });

  renderSettingsTab();
}

async function renderSettingsTab() {
  const body = $("#settings-body");
  if (!body) return;

  if (settingsTab === "hub") {
    body.innerHTML = `
      <h2 style="font-size:18px;font-weight:600">Settings</h2>
      <p class="section-note" style="margin-bottom:20px">Overview of all settings</p>
      ${SETTINGS_GROUPS.map(
        (group) => `<div class="settings-hub-group">
          <span class="settings-hub-label">${escapeHtml(group.label)}</span>
          <div class="settings-hub-cards">
            ${group.items
              .map(
                ([id, title, detail]) => `<button class="settings-hub-card" data-settings-tab="${id}">
                  <span class="settings-hub-title">${escapeHtml(title)}</span>
                  <span class="settings-hub-detail">${escapeHtml(detail)}</span>
                  <span class="settings-hub-chev">›</span>
                </button>`,
              )
              .join("")}
          </div>
        </div>`,
      ).join("")}`;
    $$("[data-settings-tab]", body).forEach((button) => {
      button.addEventListener("click", () => {
        settingsTab = button.dataset.settingsTab;
        openSettings();
      });
    });
    return;
  }

  body.innerHTML = `<p class="section-note">Loading…</p>`;
  if (settingsTab === "providers") await settingsProviders(body);
  if (settingsTab === "local-models") await settingsLocalModels(body);
  if (settingsTab === "engines") await settingsEngines(body);
  if (settingsTab === "permissions") await settingsPermissions(body);
  if (settingsTab === "voice") await settingsVoice(body);
  if (settingsTab === "appearance") await settingsAppearance(body);
  if (settingsTab === "advanced") await settingsAdvanced(body);
  if (settingsTab === "library") await settingsLibrary(body);
}

/* Providers and models */
async function settingsProviders(body) {
  await refreshProviders();
  await refreshModels();
  const rows = state.providers.length
    ? state.providers
        .map((provider) => {
          const d = provider.definition;
          return `<div class="card-tile">
            <strong>${escapeHtml(d.name)}</strong>
            <span>${escapeHtml(d.base_url)}</span>
            <span>${provider.connected ? "Connected" : "Not connected"}</span>
          </div>`;
        })
        .join("")
    : `<p class="section-note">No providers are known.</p>`;

  const models = state.modelOptions.length
    ? state.modelOptions
        .slice(0, 12)
        .map(
          (model) => `<div class="card-tile">
            <strong>${escapeHtml(model.display_name || model.model)}</strong>
            <span>${escapeHtml(model.provider_name || model.provider_id || "")}</span>
            <span>${model.local ? "local" : "remote"}${
              model.effort_levels?.length ? " · effort levels" : ""
            }</span>
          </div>`,
        )
        .join("")
    : `<p class="section-note">No models are available yet.</p>`;

  body.innerHTML = `
    <div class="panel"><h3>Providers</h3>
      <div class="grid-cards">${rows}</div>
      <p class="section-note" style="margin-top:10px">${
        state.providers.filter((p) => p.connected).length
      } of ${state.providers.length} providers connected.</p>
      <div class="engine-update-actions" style="margin-top:12px">
        <button class="connect-btn" id="providers-connect">Connect a provider</button>
      </div>
    </div>
    <div class="panel"><h3>Default model</h3>
      <div class="grid-cards">${models}</div>
      <p class="section-note" style="margin-top:10px">The composer changes the model for one conversation at a time.</p>
    </div>`;

  $("#providers-connect")?.addEventListener("click", () => openProviderDirectory());
}

/* Local models */
async function settingsLocalModels(body) {
  const hal = await api("/api/hal").catch(() => null);
  const vram = hal?.profile?.vram_total_mb || hal?.vram_total_mb || 0;
  const models = state.modelOptions.filter((model) => model.local);

  const rows = models.length
    ? models
        .map((model) => {
          const size = model.size_mb || null;
          const sizeText = size ? `${Math.round(size / 1024)} GB` : "size not reported";
          const fits = size && vram ? size <= vram : null;
          const embeddingOnly = /embed/i.test(model.display_name || model.model || "");
          const tags = [];
          if (embeddingOnly) tags.push("not for chat");
          if (fits === false) tags.push("too large for this machine");
          if (state.selectedModel === model.id) tags.push("In use");
          return `<div class="card-tile">
            <strong>${escapeHtml(model.display_name || model.model)}</strong>
            <span>${escapeHtml(sizeText)} · estimated fit ${
              fits === null ? "unknown" : fits ? "fits" : "does not fit"
            }</span>
            ${tags.length ? `<span>${escapeHtml(tags.join(" · "))}</span>` : ""}
          </div>`;
        })
        .join("")
    : `<p class="section-note">No local model is known. Connect a local runtime to find the ones it holds.</p>`;

  body.innerHTML = `
    <div class="panel">
      <div class="engine-update-row"><div><h3>Ollama</h3><p class="section-note">The local runtime, on this machine.</p></div>
        <button class="connect-btn" id="local-refresh">Refresh</button>
      </div>
      <p class="section-note" id="local-status" style="margin-top:8px">Checking…</p>
    </div>
    <div class="panel"><h3>Installed models</h3>
      <div class="grid-cards">${rows}</div>
      <p class="section-note" style="margin-top:10px">The fit is an estimate from the memory this machine has, not a promise from the runtime.</p>
    </div>`;

  $("#local-refresh")?.addEventListener("click", async () => {
    const status = $("#local-status");
    if (status) status.textContent = "Looking…";
    try {
      await api("/api/providers/discover", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({}),
      });
      await refreshModels();
      await renderSettingsTab();
      toast("The local runtime was asked again.");
    } catch (err) {
      if (status) status.textContent = err.message;
    }
  });

  try {
    const data = await api("/api/providers");
    const local = (data.providers || []).filter((p) => p.definition.local);
    const status = $("#local-status");
    if (status) {
      status.textContent = local.length
        ? `${local.length} local provider${local.length === 1 ? "" : "s"} known: ${local
            .map((p) => p.definition.name)
            .join(", ")}.`
        : "No local provider is known yet.";
    }
  } catch (err) {
    const status = $("#local-status");
    if (status) status.textContent = "The local runtime could not be reached.";
  }
}

/* Engines, with the update cards */
async function settingsEngines(body) {
  const data = await api("/api/engines");
  const engines = data.engines || [];
  const update = data.update || {};

  const cards = engines
    .map((engine) => {
      const isOpenCode = engine.id === "opencode";
      return `<div class="panel engine-card">
        <div class="engine-card-head">
          <div>
            <strong>${escapeHtml(engine.name)}</strong>
            <p class="section-note">${escapeHtml(engine.source)}</p>
          </div>
          <span class="v-badge ${
            engine.status === "Running" || engine.status === "Ready" ? "local" : ""
          }">${escapeHtml(engine.status)}</span>
        </div>
        <div class="mcp-detail-line"><strong>Current version</strong><span>${escapeHtml(
          engine.version || "not known",
        )}</span></div>
        <div class="mcp-detail-line"><strong>Connects to</strong><span>${escapeHtml(
          engine.connects_to,
        )}</span></div>
        <div class="mcp-detail-line"><strong>Updates</strong><span>${escapeHtml(
          engine.update_note,
        )}</span></div>
        ${
          isOpenCode
            ? `<div class="mcp-detail-line"><strong>Latest version</strong><span>${escapeHtml(
                update.available_version || "Not checked",
              )}</span></div>
               <div class="engine-update-actions">
                 <button class="connect-btn" id="engine-check" disabled title="${
                   update.may_check
                     ? "The updater is not built yet."
                     : "The update mode is Off, so nothing is asked for."
                 }">Check now</button>
                 <button class="connect-btn" id="engine-install" disabled title="The updater is not built yet.">Install update</button>
               </div>
               <div class="engine-update-row" style="margin-top:12px">
                 <span class="section-note">Update mode</span>
                 <select id="engine-update-mode" class="mcp-input" style="width:auto">
                   <option value="off"${update.mode === "off" ? " selected" : ""}>Off</option>
                   <option value="notify"${update.mode === "notify" ? " selected" : ""}>Notify me</option>
                   <option value="install_when_idle"${
                     update.mode === "install_when_idle" ? " selected" : ""
                   }>Install when idle</option>
                 </select>
               </div>
               <div class="engine-update-row">
                 <span class="section-note">Last checked</span>
                 <span class="section-note">${escapeHtml(update.last_checked || "Never")}</span>
               </div>
               <p class="section-note">${escapeHtml(update.note || "")}</p>
               <div class="engine-versions">
                 <span class="section-note">Earlier versions</span>
                 ${
                   (update.previous_versions || []).length
                     ? update.previous_versions
                         .map(
                           (version) =>
                             `<div class="engine-version-row"><span>${escapeHtml(
                               version.version || "",
                             )}</span><button class="connect-btn" disabled>Roll back</button></div>`,
                         )
                         .join("")
                     : `<p class="section-note">None are kept yet.</p>`
                 }
               </div>`
            : `<div class="mcp-detail-line"><strong>Roll back</strong><span>Only when the installer keeps the previous app version.</span></div>`
        }
      </div>`;
    })
    .join("");

  body.innerHTML = `
    <div class="panel">
      <h3>Engines</h3>
      <p class="section-note">Two engines, one conversation. The engine that answered is shown on every task, and in the status details. There is no silent fallback.</p>
    </div>
    ${cards}`;

  $("#engine-update-mode")?.addEventListener("change", async (event) => {
    try {
      const result = await api("/api/engines/update-mode", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ mode: event.target.value }),
      });
      toast(`Updates are now ${result.mode_label}.`);
      await renderSettingsTab();
    } catch (err) {
      toast(err.message || "the update mode could not be changed.", true);
    }
  });
}

/* Permissions */
async function settingsPermissions(body) {
  await refreshSettings();
  const settings = state.settings || {};
  const folders = state.workspaces || [];

  body.innerHTML = `
    <div class="panel">
      <h3>Authorised folders</h3>
      ${
        folders.length
          ? `<div class="grid-cards">${folders
              .map(
                (folder) => `<div class="card-tile">
                  <strong>${escapeHtml(projectName(folder))}</strong>
                  <span class="v-badge local">Project root</span>
                  <span class="section-note">${escapeHtml(folder)}</span>
                </div>`,
              )
              .join("")}</div>`
          : `<p class="section-note">No folder is authorised yet. A conversation can be bound to one from the Workspaces screen.</p>`
      }
    </div>
    <div class="panel">
      <h3>Always allowed for this project</h3>
      <div id="settings-grants"><p class="section-note">Loading grants…</p></div>
    </div>
    <div class="panel">
      <h3>Default for new tool requests</h3>
      <select id="request-policy" class="mcp-input" style="max-width:320px">
        ${(state.requestPolicies || [])
          .map(
            (policy) =>
              `<option value="${escapeHtml(policy.id)}"${
                settings.default_request_policy === policy.id ? " selected" : ""
              }>${escapeHtml(policy.label)}</option>`,
          )
          .join("")}
      </select>
      <p class="section-note" style="margin-top:10px">The shell and the network stay off until a request is allowed. A standing grant can be revoked at any time above.</p>
    </div>`;

  $("#request-policy")?.addEventListener("change", async (event) => {
    await saveSettings({ default_request_policy: event.target.value });
    toast("The default for new requests was changed.");
  });

  try {
    const grants = await api("/api/approvals/grants");
    const list = grants.grants || [];
    const target = $("#settings-grants");
    if (target) {
      target.innerHTML = list.length
        ? list
            .map(
              (grant) => `<div class="card-tile" style="margin-bottom:6px">
                <strong>${escapeHtml(grant.capability || grant.action || "grant")}</strong>
                <button class="connect-btn danger" data-revoke="${escapeHtml(
                  grant.capability || grant.action || "",
                )}">Revoke</button>
              </div>`,
            )
            .join("")
        : `<p class="section-note">No standing grants. Every action asks first.</p>`;
      $$("[data-revoke]", target).forEach((button) => {
        button.addEventListener("click", async () => {
          try {
            const result = await api("/api/approvals/revoke", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ capability: button.dataset.revoke }),
            });
            await renderSettingsTab();
            /* The sidecar remembers an "always" answer itself, so the
               answer says whether that memory was cleared too. */
            const sidecar = result.sidecar || {};
            if (sidecar.state === "could_not_clear") {
              toast(
                `The grant was withdrawn here, but the OpenCode sidecar could not be reached, so it may still remember it: ${sidecar.reason || "no reason given"}`,
                true,
              );
            } else if (sidecar.state === "cleared") {
              toast(
                `The grant was withdrawn, and the sidecar's own memory of it was cleared (${sidecar.count} saved permission${sidecar.count === 1 ? "" : "s"}).`,
              );
            } else {
              toast("The grant was revoked.");
            }
          } catch (err) {
            toast(err.message || "the grant could not be revoked.", true);
          }
        });
      });
    }
  } catch (err) {
    console.warn("grants failed", err);
  }
}

/* Voice and avatar */
async function settingsVoice(body) {
  let voices = [];
  let selection = null;
  try {
    const data = await api("/api/voices");
    voices = data.voices || [];
    selection = data.selection || null;
  } catch (err) {
    console.warn("voices failed", err);
  }
  await refreshProviders();
  const settings = state.settings || {};

  /* The voice providers that are not connected yet. A cloud voice needs a
     key, and the key is the only thing that is missing. */
  const voiceProviders = [
    "elevenlabs",
    "openai",
    "minimax",
    "nvidia-nim",
    "groq",
    "deepgram",
    "cartesia",
  ];
  const missing = state.providers.filter(
    (provider) =>
      voiceProviders.includes(provider.definition.id) && !provider.connected,
  );

  const voiceRows = voices.length
    ? voices
        .map(
          (voice) => `<div class="card-tile">
            <strong>${escapeHtml(voice.display_name || voice.id)}</strong>
            <span>${escapeHtml(voice.engine || "")} · ${escapeHtml(voice.language || "")}</span>
            <span>${voice.local ? "on this machine" : "a cloud provider"} · ${
              voice.available ? "ready" : "not available"
            }</span>
          </div>`,
        )
        .join("")
    : `<p class="section-note">No voice was found yet. A local engine, or a provider with a key, is needed.</p>`;

  body.innerHTML = `
    <div class="panel">
      <h3>Voice</h3>
      <select id="voice-select" class="mcp-input" style="max-width:320px">
        <option value="">The system voice</option>
        ${voices
          .map(
            (voice) =>
              `<option value="${escapeHtml(voice.id)}"${
                settings.voice_id === voice.id ? " selected" : ""
              }>${escapeHtml(voice.display_name || voice.id)}${
                voice.local ? "" : " (cloud)"
              }</option>`,
          )
          .join("")}
      </select>
      <div class="engine-update-actions" style="margin-top:12px">
        <button class="connect-btn" id="voice-speak">Try the voice</button>
      </div>
      ${
        selection?.rationale
          ? `<p class="section-note" style="margin-top:10px">${escapeHtml(
              selection.rationale,
            )}</p>`
          : ""
      }
      <p class="section-note" style="margin-top:10px">The voice is spoken on this machine. The face follows the sound, and the mouth is driven by the level of the voice rather than by a recorded mouth shape.</p>
    </div>
    ${
      missing.length
        ? `<div class="panel">
            <h3>Cloud voice providers</h3>
            <p class="section-note">A cloud voice needs a key for its provider. The key goes to the operating system's credential store, never to a file the app owns.</p>
            <div class="grid-cards" style="margin-top:10px">
              ${missing
                .map(
                  (provider) => `<div class="card-tile">
                    <strong>${escapeHtml(provider.definition.name)}</strong>
                    <span>${escapeHtml(provider.definition.base_url)}</span>
                    <button class="connect-btn" data-voice-provider="${escapeHtml(
                      provider.definition.id,
                    )}">Connect</button>
                  </div>`,
                )
                .join("")}
            </div>
          </div>`
        : ""
    }
    <div class="panel">
      <h3>Available voices</h3>
      <div class="grid-cards">${voiceRows}</div>
    </div>
    <div class="panel">
      <h3>Avatar</h3>
      <label class="mcp-check">
        <input type="checkbox" id="avatar-enabled" ${settings.avatar_enabled !== false ? "checked" : ""} />
        <span>Show the avatar</span>
      </label>
      <label class="mcp-check" style="margin-top:8px">
        <input type="checkbox" id="speak-replies" ${settings.speak_replies ? "checked" : ""} />
        <span>Speak the replies out loud</span>
      </label>
      <p class="section-note" style="margin-top:10px">The nano-cube face is the app's own. It needs WebGL; without it the panel says so instead of putting another face on screen.</p>
      <p class="section-note">When the face speaks, the mouth is driven by the viseme frames of the voice engine, on the audio clock, so the lips are in step with the sound.</p>
    </div>
    <div class="panel">
      <h3>Camera</h3>
      <label class="mcp-check">
        <input type="checkbox" id="keep-frames-on-device" ${settings.keep_frames_on_device ? "checked" : ""} />
        <span>Keep camera frames on this device</span>
      </label>
      <p class="section-note" style="margin-top:10px">With this on, only a model that runs on this machine may see a camera frame. A frame that would leave the machine is not sent, and the reply says so rather than pretending the agent looked.</p>
      <p class="section-note">With this off, the frame goes to the provider the consent named, which is shown when the camera is turned on.</p>
    </div>`;

  $("#voice-select")?.addEventListener("change", async (event) => {
    await saveSettings({ voice_id: event.target.value || null });
    toast("The voice was changed.");
  });
  $("#speak-replies")?.addEventListener("change", async (event) => {
    await saveSettings({ speak_replies: event.target.checked });
    toast(event.target.checked ? "The replies will be spoken." : "The replies will stay silent.");
  });
  $("#avatar-enabled")?.addEventListener("change", async (event) => {
    await saveSettings({ avatar_enabled: event.target.checked });
    $("#app")?.classList.toggle("avatar-hidden", !event.target.checked);
  });
  $("#keep-frames-on-device")?.addEventListener("change", async (event) => {
    await saveSettings({ keep_frames_on_device: event.target.checked });
    toast(
      event.target.checked
        ? "Camera frames will stay on this machine."
        : "Camera frames may go to the provider the consent names.",
    );
  });
  $("#voice-speak")?.addEventListener("click", async () => {
    await speakText("This is how XELOXY speaks. The mouth follows the sound.");
  });

  $$("[data-voice-provider]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.voiceProvider;
      const key = await askForText(
        `Connect ${id}`,
        "The API key is stored in the vault on this machine.",
        "Paste the key",
      );
      if (!key) return;
      button.disabled = true;
      try {
        await api("/api/providers/connect", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, key }),
        });
        toast(`${id} is connected.`);
        await renderSettingsTab();
      } catch (err) {
        toast(err.message || "the provider could not be connected.", true);
        button.disabled = false;
      }
    });
  });
}

/* Appearance */
async function settingsAppearance(body) {
  const settings = state.settings || {};
  body.innerHTML = `
    <div class="panel">
      <h3>Theme</h3>
      <select id="theme-select" class="mcp-input" style="max-width:320px">
        <option value="system"${settings.theme === "system" ? " selected" : ""}>Follow the system</option>
        <option value="light"${settings.theme === "light" ? " selected" : ""}>Light</option>
        <option value="dark"${settings.theme === "dark" ? " selected" : ""}>Dark</option>
      </select>
    </div>
    <div class="panel">
      <h3>Accent</h3>
      <div class="grid-cards">
        <button class="card-tile" data-accent="teal" style="text-align:left">
          <strong>Teal</strong>
          <span>The accent this app has always used.</span>
        </button>
      </div>
    </div>`;

  $("#theme-select")?.addEventListener("change", async (event) => {
    await saveSettings({ theme: event.target.value });
    applyTheme(event.target.value);
    toast("The theme was changed.");
  });
  $$("[data-accent]").forEach((button) => {
    button.addEventListener("click", async () => {
      await saveSettings({ accent: button.dataset.accent });
      toast("The accent was changed.");
    });
  });
}

function applyTheme(theme) {
  const resolved =
    theme === "system"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
        ? "dark"
        : "light"
      : theme;
  document.documentElement.dataset.theme = resolved;
}

/* Advanced */
async function settingsAdvanced(body) {
  const status = state.status || {};
  const hal = await api("/api/hal").catch(() => null);
  body.innerHTML = `
    <div class="panel">
      <h3>This installation</h3>
      <div class="mcp-detail-line"><strong>Version</strong><span>${escapeHtml(
        status.version || "not known",
      )}</span></div>
      <div class="mcp-detail-line"><strong>Engine</strong><span>${escapeHtml(
        status.engine_choice || "auto",
      )}</span></div>
      <div class="mcp-detail-line"><strong>Update mode</strong><span>${escapeHtml(
        status.engine_update_mode || "off",
      )}</span></div>
      <div class="mcp-detail-line"><strong>Memory</strong><span>${
        status.memory_enabled ? "on" : "off"
      }</span></div>
      <div class="mcp-detail-line"><strong>Python</strong><span>${
        status.python_enabled ? "on" : "off"
      }</span></div>
    </div>
    <div class="panel">
      <h3>Hardware</h3>
      <p class="section-note">${
        hal?.profile?.gpu_name || hal?.gpu_name || "No adapter was reported."
      }</p>
    </div>
    <div class="panel">
      <h3>Outbound connections</h3>
      <div id="outbound-list"><p class="section-note">Loading…</p></div>
    </div>`;

  const list = $("#outbound-list");
  if (!list) return;
  const rows = [];
  const engine = status.engine || {};
  if (engine.base_url) rows.push(["OpenCode sidecar", engine.base_url]);
  for (const provider of state.providers || []) {
    if (provider.definition.base_url) {
      rows.push([provider.definition.name, provider.definition.base_url]);
    }
  }
  for (const server of state.mcp.servers || []) {
    rows.push([
      `MCP: ${server.name}`,
      server.url || server.command?.command || "a local process",
    ]);
  }
  list.innerHTML = rows.length
    ? rows
        .map(
          ([name, where]) =>
            `<div class="mcp-detail-line"><strong>${escapeHtml(name)}</strong><span>${escapeHtml(
              where,
            )}</span></div>`,
        )
        .join("")
    : `<p class="section-note">Nothing reaches out of this machine yet.</p>`;
}

/* The settings the app reads at start */
async function refreshSettings() {
  try {
    const data = await api("/api/settings");
    state.settings = data.settings || {};
    state.requestPolicies = data.policies || [];
    applyTheme(state.settings.theme || "dark");
    document
      .querySelector("#app")
      ?.classList.toggle("avatar-hidden", state.settings.avatar_enabled === false);
    /* The stage comes back the way it was left. */
    document
      .querySelector("#app")
      ?.classList.toggle("avatar-collapsed", state.settings.stage_collapsed === true);
    /* The project that was open last is the one that opens now. */
    state.activeProject = state.settings.last_project || null;
    /* The rail comes back the way it was left. */
    state.expandedWorkspaces = state.settings.expanded_workspaces || [];
    /* The pinned models come back too. */
    state.pinnedModels = state.settings.pinned_models || [];
    showActiveProject();
  } catch (err) {
    console.warn("settings failed", err);
  }
}

async function saveSettings(body) {
  try {
    const data = await api("/api/settings", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    state.settings = data.settings || state.settings;
    return true;
  } catch (err) {
    toast(err.message || "the settings could not be saved.", true);
    return false;
  }
}

/* The dashboard */
function openDashboard() {
  const board = state.board || { columns: [], cards: [] };
  const recent = state.sessions.slice(0, 6);
  const tiles = [
    `<div class="card-tile"><strong>${state.sessions.length}</strong><span>Conversations on this machine</span></div>`,
    `<div class="card-tile"><strong>${board.cards.length}</strong><span>Cards on the board</span></div>`,
    `<div class="card-tile"><strong>${(state.approvals || []).length}</strong><span>Requests waiting for you</span></div>`,
    `<div class="card-tile"><strong>${state.status?.providers_connected || 0}</strong><span>Providers connected</span></div>`,
  ].join("");

  const sessions = recent.length
    ? recent
        .map(
          (session) =>
            `<button class="card-tile" data-session-open="${escapeHtml(session.id)}" style="text-align:left">
              <strong>${escapeHtml(session.title || "Conversation")}</strong>
              <span>${escapeHtml(projectName(session.workspace) || "This machine")} · ${session.message_count || 0} messages</span>
            </button>`,
        )
        .join("")
    : `<p class="section-note">No conversations yet.</p>`;

  screenHtml(
    "dashboard",
    `<div class="screen-head">
       <div><h2>Dashboard</h2><p class="section-note">What is on this machine right now.</p></div>
     </div>
     <div class="grid-cards" style="margin-bottom:16px">${tiles}</div>
     <div class="panel"><h3>Recent conversations</h3><div class="grid-cards">${sessions}</div></div>`,
  );

  $$("[data-session-open]").forEach((button) => {
    button.addEventListener("click", () => openSession(button.dataset.sessionOpen));
  });
}

/* The library, inside the settings */
async function settingsLibrary(body) {
  let skills = [];
  try {
    const data = await api("/api/skills");
    skills = data.skills || data.items || [];
  } catch (err) {
    console.warn("skills failed", err);
  }
  const rows = skills.length
    ? skills
        .map(
          (skill) => `<div class="card-tile">
            <strong>${escapeHtml(skill.name || skill.id || "")}</strong>
            <span>${escapeHtml(skill.description || "")}</span>
            ${skill.path ? `<span class="section-note">${escapeHtml(skill.path)}</span>` : ""}
          </div>`,
        )
        .join("")
    : `<p class="section-note">No skill is installed yet. A skill is a folder with a SKILL.md in it, and it is read from this machine only.</p>`;

  body.innerHTML = `
    <h2 style="font-size:18px;font-weight:600">Library</h2>
    <p class="section-note" style="margin-bottom:16px">The skills this machine holds. A skill cannot grant itself a permission: every tool call still goes through the approval gate.</p>
    <div class="grid-cards">${rows}</div>`;
}

/* The library: the skills the machine holds */
async function openLibrary() {
  const section = $("#view-library");
  if (!section) return;
  section.innerHTML = `<div class="screen"><div class="screen-inner"><p class="section-note">Loading…</p></div></div>`;
  const body = $("#view-library .screen-inner");
  let skills = [];
  try {
    const data = await api("/api/skills");
    skills = data.skills || data.items || [];
  } catch (err) {
    console.warn("skills failed", err);
  }
  const rows = skills.length
    ? skills
        .map(
          (skill) => `<div class="card-tile">
            <strong>${escapeHtml(skill.name || skill.id || "")}</strong>
            <span>${escapeHtml(skill.description || "")}</span>
            ${skill.path ? `<span class="section-note">${escapeHtml(skill.path)}</span>` : ""}
          </div>`,
        )
        .join("")
    : `<div class="empty-card">
        <span class="empty-card-icon">◫</span>
        <h3>No skill is installed yet</h3>
        <p class="section-note">A skill is a folder with a SKILL.md in it. It is read from this machine only, and it cannot grant itself a permission.</p>
      </div>`;

  body.innerHTML = `
    <div class="screen-head">
       <div><h2>Library</h2><p class="section-note">The skills this machine holds. Everything here runs locally.</p></div>
     </div>
     ${
       skills.length
         ? `<div class="grid-cards">${rows}</div>`
         : rows
     }`;
}

/* The composer's add menu. Only the entries that do something are here. */
function openAddMenu() {
  modal.open(
    "Add to the conversation",
    `<div class="grid-cards">
       <button class="card-tile" data-add="file" style="text-align:left">
         <strong>Attach a file</strong>
         <span>Read a file from this machine and put its text in the composer.</span>
       </button>
       <button class="card-tile" data-add="skills" style="text-align:left">
         <strong>Skills</strong>
         <span>Use one of the skills this machine holds.</span>
       </button>
       <button class="card-tile" data-add="connectors" style="text-align:left">
         <strong>Connectors</strong>
         <span>Reach the workspace connectors that are connected.</span>
       </button>
     </div>`,
  );

  $$("[data-add]").forEach((button) => {
    button.addEventListener("click", async () => {
      const kind = button.dataset.add;
      if (kind === "file") {
        modal.close();
        $("#chat-file")?.click();
        return;
      }
      if (kind === "skills") {
        let skills = [];
        try {
          const data = await api("/api/skills");
          skills = data.skills || [];
        } catch (err) {
          toast(err.message || "the skills could not be read.", true);
          return;
        }
        modal.open(
          "Skills",
          skills.length
            ? `<div class="grid-cards">${skills
                .map(
                  (skill) =>
                    `<button class="card-tile" data-skill="${escapeHtml(
                      skill.name || skill.id || "",
                    )}" style="text-align:left">
                      <strong>${escapeHtml(skill.name || skill.id || "")}</strong>
                      <span>${escapeHtml(skill.description || "")}</span>
                    </button>`,
                )
                .join("")}</div>`
            : `<p class="section-note">No skill is installed yet. A skill is a folder with a SKILL.md in it.</p>`,
        );
        $$("[data-skill]").forEach((skillButton) => {
          skillButton.addEventListener("click", () => {
            const name = skillButton.dataset.skill;
            const text = `Use the ${name} skill for this task.`;
            if (input) {
              input.value = input.value ? `${input.value}\n${text}` : text;
              input.focus();
              refreshSendButton();
            }
            modal.close();
          });
        });
        return;
      }
      if (kind === "connectors") {
        let connectors = [];
        try {
          const data = await api("/api/connectors");
          connectors = data.connectors || [];
        } catch (err) {
          toast(err.message || "the connectors could not be read.", true);
          return;
        }
        modal.open(
          "Connectors",
          connectors.length
            ? `<div class="grid-cards">${connectors
                .map(
                  (connector) =>
                    `<div class="card-tile"><strong>${escapeHtml(
                      connector.name || connector.id || "",
                    )}</strong><span>${escapeHtml(connector.detail || "")}</span></div>`,
                )
                .join("")}</div>`
            : `<p class="section-note">No connector is connected.</p>`,
        );
      }
    });
  });
}

$("#chat-attach")?.addEventListener("click", () => openAddMenu());

/* The activity: what happened in this session */
function openActivity() {
  const pending = state.approvals || [];
  const activity = state.activity || [];
  screenHtml(
    "activity",
    `<div class="screen-head">
       <div><h2>Activity</h2><p class="section-note">What happened since the app was started. The full history is in the session store on this machine.</p></div>
     </div>
     <div class="panel"><h3>Waiting for you</h3>${
       pending.length
         ? pending
             .map(
               (item) =>
                 `<div class="card-tile" style="margin-bottom:6px"><strong>${escapeHtml(
                   item.summary || item.capability,
                 )}</strong><span>${escapeHtml(item.detail || "")}</span></div>`,
             )
             .join("")
         : `<p class="section-note">Nothing is waiting.</p>`
     }</div>
     <div class="panel"><h3>This session</h3>${
       activity.length
         ? activity
             .map((entry) => `<div class="mcp-detail-line"><span>${escapeHtml(entry)}</span></div>`)
             .join("")
         : `<p class="section-note">Nothing has happened yet.</p>`
     }</div>`,
  );
}

/* The automations: the tasks the machine can run */
async function openAutomations() {
  await refreshBoard();
  const columns = state.board.columns || [];
  const cards = state.board.cards || [];
  screenHtml(
    "automations",
    `<div class="screen-head">
       <div><h2>Automations</h2><p class="section-note">The tasks this machine can run, and the ones that are waiting. A task that needs a person says so.</p></div>
     </div>
     <div class="panel"><h3>Waiting for you</h3>${
       (state.approvals || []).length
         ? state.approvals
             .map(
               (item) =>
                 `<div class="card-tile" style="margin-bottom:6px"><strong>${escapeHtml(
                   item.summary || item.capability,
                 )}</strong><span>${escapeHtml(item.detail || "")}</span></div>`,
             )
             .join("")
         : `<p class="section-note">Nothing is waiting.</p>`
     }</div>
     <div class="panel"><h3>On the board</h3>${
       columns.length
         ? columns
             .map((column) => {
               const items = cards.filter((card) => card.column === column.id);
               return `<div class="mcp-detail-line"><strong>${escapeHtml(
                 column.name,
               )}</strong><span>${items.length} card${items.length === 1 ? "" : "s"}</span></div>`;
             })
             .join("")
         : `<p class="section-note">The board has no columns yet.</p>`
     }</div>`,
  );
}

/* The workspaces: the folders conversations can be bound to */
async function openProjects() {
  await refreshSessions();
  await refreshSettings();
  const registry = state.settings?.workspaces || [];
  const known = new Set(registry.map((entry) => entry.folder));
  /* The project that was open last says so, so the screen and the top
     bar agree about where the person is. */
  const openMark = (folder) =>
    folder === state.activeProject ? `<span class="chip">Open</span>` : "";
  const folders = [
    ...registry.map(
      (entry) =>
        `<div class="card-tile">
          <strong>${escapeHtml(entry.name)}</strong>
          <span>${escapeHtml(entry.folder)}</span>
          <span>${state.sessions.filter((s) => s.workspace === entry.folder).length} conversations</span>
          ${openMark(entry.folder)}
          <div class="engine-update-actions">
            <button class="connect-btn primary" data-workspace-open="${escapeHtml(entry.folder)}">Open</button>
            <button class="connect-btn" data-workspace-rename="${escapeHtml(entry.id)}">Rename</button>
            <button class="connect-btn danger" data-workspace-remove="${escapeHtml(entry.id)}">Remove</button>
          </div>
        </div>`,
    ),
    ...(state.workspaces || [])
      .filter((folder) => !known.has(folder))
      .map(
        (folder) => `<div class="card-tile">
          <strong>${escapeHtml(projectName(folder))}</strong>
          <span>${escapeHtml(folder)}</span>
          <span>${state.sessions.filter((s) => s.workspace === folder).length} conversations</span>
          ${openMark(folder)}
        </div>`,
      ),
  ];

  screenHtml(
    "projects",
    `<div class="screen-head">
       <div><h2>Workspaces</h2><p class="section-note">The folders conversations can be bound to on this machine.</p></div>
       <button class="connect-btn primary" id="add-workspace">Add workspace</button>
     </div>
     ${
       folders.length
         ? `<div class="grid-cards">${folders.join("")}</div>`
         : `<p class="section-note">No folder is bound yet. A conversation can be started without one, and the folder it works in is chosen in the composer.</p>`
     }`,
  );

  $("#add-workspace")?.addEventListener("click", async () => {
    /* The folder is picked with the folder browser the operating system
       has, so every drive on this machine is reachable. The name is asked
       in the app's own dialog, because the browser's own prompt cannot be
       styled and, on a machine where nobody is watching the window, it is
       never answered. */
    await addWorkspace();
    await openProjects();
  });

  $$("[data-workspace-open]").forEach((button) => {
    button.addEventListener("click", () => openWorkspaceExplorer(button.dataset.workspaceOpen));
  });

  $$("[data-workspace-rename]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.workspaceRename;
      const entry = registry.find((item) => item.id === id);
      const name = await askForText(
        "Rename the workspace",
        "The conversations bound to it keep their history.",
        entry?.name || "",
        entry?.name || "",
      );
      if (!name) return;
      try {
        await api("/api/settings/workspaces/rename", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, name }),
        });
        await refreshSettings();
        await openProjects();
      } catch (err) {
        toast(err.message || "the workspace could not be renamed.", true);
      }
    });
  });

  $$("[data-workspace-remove]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.workspaceRemove;
      const entry = registry.find((item) => item.id === id);
      if (!confirm(`Remove the workspace "${entry?.name || ""}"? Its conversations are kept.`)) return;
      try {
        await api("/api/settings/workspaces/remove", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id }),
        });
        await refreshSettings();
        await openProjects();
      } catch (err) {
        toast(err.message || "the workspace could not be removed.", true);
      }
    });
  });
}

/* The file explorer: the folders a workspace holds, and the files in them.
   The tree comes from the workspace service, which only walks folders the
   person bound, and the viewer only opens files inside that folder. */
async function openWorkspaceExplorer(folder) {
  screenHtml(
    "projects",
    `<div class="screen-head">
       <div><h2>${escapeHtml(projectName(folder))}</h2><p class="section-note">${escapeHtml(folder)}</p></div>
       <button class="connect-btn" id="workspace-back">All workspaces</button>
     </div>
     <div class="workspace-explorer">
       <aside class="file-tree" id="file-tree"><p class="section-note">Reading the folder…</p></aside>
       <section class="file-viewer" id="file-viewer"><p class="section-note">Choose a file to read it.</p></section>
     </div>`,
  );
  $("#workspace-back")?.addEventListener("click", openProjects);

  let result;
  try {
    result = await api(`/api/workspace/tree?folder=${encodeURIComponent(folder)}`);
  } catch (err) {
    $("#file-tree").innerHTML = `<p class="section-note">${escapeHtml(err.message || "the folder could not be read.")}</p>`;
    return;
  }
  if (result.error) {
    $("#file-tree").innerHTML = `<p class="section-note">${escapeHtml(result.error)}</p>`;
    return;
  }
  const tree = $("#file-tree");
  tree.innerHTML = result.tree?.children?.length
    ? treeHtml(result.tree, 0)
    : `<p class="section-note">This folder is empty.</p>`;
  Array.from(tree.querySelectorAll("[data-file-path]")).forEach((button) => {
    button.addEventListener("click", () => openWorkspaceFile(folder, button.dataset.filePath));
  });
}

/* One level of the tree. The top level is open; the levels under it are
   closed, so a large folder does not arrive as a wall of names. */
function treeHtml(node, depth) {
  const children = node.children || [];
  if (!children.length) return "";
  return `<ul class="tree-list">${children.map((child) => treeEntry(child, depth)).join("")}</ul>`;
}

function treeEntry(node, depth) {
  if (node.kind === "Directory") {
    return `<li class="tree-dir"><details${depth === 0 ? " open" : ""}><summary>${escapeHtml(node.name)}</summary>${treeHtml(node, depth + 1)}</details></li>`;
  }
  return `<li class="tree-file"><button class="tree-file-btn" data-file-path="${escapeHtml(node.path)}">${escapeHtml(node.name)}</button></li>`;
}

/* One file, read from the workspace. */
async function openWorkspaceFile(folder, path) {
  const viewer = $("#file-viewer");
  if (!viewer) return;
  viewer.innerHTML = `<p class="section-note">Reading ${escapeHtml(path)}…</p>`;
  let result;
  try {
    result = await api(
      `/api/workspace/file?folder=${encodeURIComponent(folder)}&path=${encodeURIComponent(path)}`,
    );
  } catch (err) {
    viewer.innerHTML = `<p class="section-note">${escapeHtml(err.message || "the file could not be read.")}</p>`;
    return;
  }
  if (result.error) {
    viewer.innerHTML = `<p class="section-note">${escapeHtml(result.error)}</p>`;
    return;
  }
  if (result.is_binary) {
    viewer.innerHTML = `<div class="file-head"><strong>${escapeHtml(result.path)}</strong><span>${formatBytes(result.size)}</span></div><p class="section-note">This file holds binary data, so there is nothing to read here.</p>`;
    return;
  }
  viewer.innerHTML = `<div class="file-head"><strong>${escapeHtml(result.path)}</strong><span>${formatBytes(result.size)}${result.truncated ? " · showing the first part" : ""}</span></div><pre class="file-body">${escapeHtml(result.content)}</pre>`;
}

/* A size a person can read at a glance. */
function formatBytes(bytes) {
  const value = Number(bytes) || 0;
  if (value < 1024) return `${value} B`;
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${(value / (1024 * 1024)).toFixed(1)} MB`;
}

/* The board */
async function openBoard() {
  await refreshBoard();
  const columns = state.board.columns || [];
  const cards = state.board.cards || [];
  const body = columns.length
    ? `<div class="board-columns">${columns.map(boardColumn).join("")}</div>`
    : `<p class="section-note">The board has no columns yet.</p>`;
  screenHtml(
    "board",
    `<div class="screen-head">
       <div><h2>Board</h2><p class="section-note">Cards are stored on this machine and survive a restart.</p></div>
       <button class="connect-btn primary" id="board-add-card">New card</button>
     </div>
     ${body}`,
  );
  wireBoard();
  $("#board-add-card")?.addEventListener("click", openNewBoardCard);
}

function openNewBoardCard() {
  const columns = state.board.columns || [];
  modal.open(
    "New card",
    `<div class="board-detail">
      <div class="board-detail-section">
        <h4>Title</h4>
        <input type="text" placeholder="What needs doing" data-new-card-title />
      </div>
      <div class="board-detail-section">
        <h4>Description</h4>
        <textarea rows="4" placeholder="The details" data-new-card-body></textarea>
      </div>
      <div class="board-detail-section">
        <h4>Column</h4>
        <select data-new-card-column>
          ${columns
            .map(
              (column) =>
                `<option value="${escapeHtml(column.id)}">${escapeHtml(
                  column.title || column.id,
                )}</option>`,
            )
            .join("")}
        </select>
      </div>
      <div class="board-detail-section">
        <button class="connect-btn primary" data-new-card-save>Add card</button>
      </div>
    </div>`,
  );

  $("[data-new-card-save]")?.addEventListener("click", async () => {
    const title = ($("[data-new-card-title]")?.value || "").trim();
    if (!title) {
      toast("Give the card a title.", true);
      return;
    }
    try {
      await api("/api/board/cards", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          title,
          body: $("[data-new-card-body]")?.value || "",
          column: $("[data-new-card-column]")?.value || "",
        }),
      });
      modal.close();
      toast("The card was added.");
      await openBoard();
    } catch (err) {
      toast(err.message || "The card could not be added.", true);
    }
  });
}

function boardColumn(column) {
  const cards = (state.board.cards || []).filter((card) => card.column === column.id);
  const title = column.title || column.name || column.id;
  return `<div class="panel"><h3>${escapeHtml(title)}${
    column.finished ? ` <span class="v-badge local">Finished</span>` : ""
  }</h3>${
    cards.length
      ? cards.map(boardCardTile).join("")
      : `<p class="section-note">Nothing here yet.</p>`
  }</div>`;
}

function boardCardTile(card) {
  const blocking = card.blocking || [];
  const task = card.task;
  const badges = [];
  if (blocking.length) {
    badges.push(
      `<span class="v-badge warn">Waits for ${escapeHtml(blocking.join(", "))}</span>`,
    );
  }
  if (card.comment_count) {
    badges.push(
      `<span class="v-badge">${card.comment_count} comment${
        card.comment_count === 1 ? "" : "s"
      }</span>`,
    );
  }
  if (task) {
    badges.push(`<span class="v-badge">Task: ${escapeHtml(task.state || "linked")}</span>`);
  }
  if (card.priority_label) {
    badges.push(`<span class="v-badge">${escapeHtml(card.priority_label)}</span>`);
  }
  return `<button class="card-tile board-card" data-board-card="${escapeHtml(card.id)}">
      <strong>${escapeHtml(card.title)}</strong>
      <span>${escapeHtml(card.body || "")}</span>
      ${
        badges.length
          ? `<span class="board-card-meta">${badges.join(" ")}</span>`
          : ""
      }
    </button>`;
}

function wireBoard() {
  document.querySelectorAll("[data-board-card]").forEach((button) => {
    button.addEventListener("click", () => openBoardCard(button.dataset.boardCard));
  });
}

async function openBoardCard(cardId) {
  let detail;
  try {
    detail = await api(`/api/board/cards/${encodeURIComponent(cardId)}`);
  } catch (err) {
    toast(err.message || "The card could not be opened.", true);
    return;
  }

  const card = detail.card || {};
  const columns = state.board.columns || [];
  const dependencies = detail.dependencies || [];
  const comments = detail.comments || [];
  const events = detail.events || [];
  const task = card.task;

  const dependencyRows = dependencies.length
    ? dependencies
        .map(
          (dependency) => `<label class="board-dep">
            <input type="checkbox" data-board-dep="${escapeHtml(dependency.id)}" checked />
            <span>${escapeHtml(dependency.title)}</span>
            ${
              dependency.finished
                ? `<span class="v-badge local">Finished</span>`
                : `<span class="v-badge warn">Open</span>`
            }
          </label>`,
        )
        .join("")
    : `<p class="section-note">This card waits for nothing.</p>`;

  const commentRows = comments.length
    ? comments
        .map(
          (comment) => `<div class="board-comment">
            <div class="board-comment-meta">${escapeHtml(comment.author || "Someone")}</div>
            <div>${escapeHtml(comment.body)}</div>
          </div>`,
        )
        .join("")
    : `<p class="section-note">No comments yet.</p>`;

  const historyRows = events.length
    ? events
        .slice()
        .reverse()
        .slice(0, 8)
        .map(
          (event) => `<div class="board-comment-meta">${escapeHtml(
            event.action,
          )}${event.to_column ? ` → ${escapeHtml(event.to_column)}` : ""}</div>`,
        )
        .join("")
    : `<p class="section-note">Nothing has happened to this card yet.</p>`;

  modal.open(
    card.title || "Card",
    `<div class="board-detail">
      <div class="board-detail-section">
        <div>${escapeHtml(card.body || "This card has no description.")}</div>
        ${
          card.blocking && card.blocking.length
            ? `<p class="section-note">This card still waits for ${escapeHtml(
                card.blocking.join(", "),
              )}.</p>`
            : ""
        }
      </div>
      <div class="board-detail-section">
        <h4>Column</h4>
        <select data-board-column>
          ${columns
            .map(
              (column) =>
                `<option value="${escapeHtml(column.id)}" ${
                  column.id === card.column ? "selected" : ""
                }>${escapeHtml(column.title || column.id)}</option>`,
            )
            .join("")}
        </select>
      </div>
      <div class="board-detail-section">
        <h4>Waits for</h4>
        ${dependencyRows}
      </div>
      <div class="board-detail-section">
        <h4>Task</h4>
        ${
          task
            ? `<div class="board-comment-meta">${escapeHtml(task.title || task.id)}</div>
               <div>State: ${escapeHtml(task.state || "unknown")}${
                 task.model ? ` · Model: ${escapeHtml(task.model)}` : ""
               }</div>`
            : `<p class="section-note">This card is not linked to a task.</p>`
        }
      </div>
      <div class="board-detail-section">
        <h4>Comments</h4>
        ${commentRows}
        <div class="board-comment-row">
          <input type="text" placeholder="Write a comment" data-board-comment-input />
          <button class="connect-btn primary" data-board-comment-send>Post</button>
        </div>
      </div>
      <div class="board-detail-section">
        <h4>History</h4>
        ${historyRows}
      </div>
    </div>`,
  );

  const columnSelect = $("[data-board-column]");
  columnSelect?.addEventListener("change", async () => {
    try {
      await api("/api/board/cards/update", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: card.id, column: columnSelect.value }),
      });
      toast("The card was moved.");
      modal.close();
      await openBoard();
    } catch (err) {
      toast(err.message || "The card could not be moved.", true);
    }
  });

  document.querySelectorAll("[data-board-dep]").forEach((box) => {
    box.addEventListener("change", async () => {
      const wanted = [];
      document.querySelectorAll("[data-board-dep]").forEach((other) => {
        if (other.checked) wanted.push(other.dataset.boardDep);
      });
      try {
        await api("/api/board/dependencies", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ card_id: card.id, depends_on: wanted }),
        });
        toast("The dependencies were saved.");
        await openBoardCard(card.id);
      } catch (err) {
        toast(err.message || "The dependencies could not be saved.", true);
      }
    });
  });

  const commentInput = $("[data-board-comment-input]");
  const sendButton = $("[data-board-comment-send]");
  const sendComment = async () => {
    const body = (commentInput?.value || "").trim();
    if (!body) {
      toast("Write something before posting the comment.", true);
      return;
    }
    try {
      await api("/api/board/comments", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ card_id: card.id, body }),
      });
      await openBoardCard(card.id);
      await openBoard();
    } catch (err) {
      toast(err.message || "The comment could not be posted.", true);
    }
  };
  sendButton?.addEventListener("click", sendComment);
  commentInput?.addEventListener("keydown", (event) => {
    if (event.key === "Enter") sendComment();
  });
}

async function refreshBoard() {
  try {
    const data = await api("/api/board");
    state.board = { columns: data.columns || [], cards: data.cards || [] };
  } catch (err) {
    console.warn("board failed", err);
  }
}
/* ------------------------------------------------------------
   The local profile
   ------------------------------------------------------------ */

let gateMode = "setup";

async function refreshProfile() {
  try {
    const data = await api("/api/profile");
    state.profile = data.profile || data;
  } catch (err) {
    console.warn("profile failed", err);
  }
  const name = $("#profile-name");
  const status = $("#profile-status");
  const initials = $("#profile-initials");
  if (name) name.textContent = state.profile?.name || "Local profile";
  if (status) status.textContent = state.profile?.name ? "Local profile" : "Set up a local profile";
  if (initials) {
    const text = state.profile?.name || "Local";
    initials.textContent = text
      .split(/\s+/)
      .map((part) => part.charAt(0))
      .join("")
      .slice(0, 2)
      .toUpperCase();
  }
}

/* The gate asks for the name and, when one is set, the password. There is
   no cloud sign-in and no sign-in code. */
function showGate(mode) {
  gateMode = mode;
  const gate = $("#gate");
  if (!gate) return;
  const setupFields = $("#gate-setup-fields");
  const signinFields = $("#gate-signin-fields");
  const title = $("#gate-title");
  const note = $("#gate-note");
  const error = $("#gate-error");

  if (mode === "setup") {
    setupFields.hidden = false;
    signinFields.hidden = true;
    title.textContent = "Your local profile";
    note.textContent = "This profile stays on this machine. Nothing is sent anywhere.";
  } else {
    setupFields.hidden = true;
    signinFields.hidden = false;
    title.textContent = "Sign in";
    note.textContent = "This profile is locked with a local password.";
  }
  if (error) error.textContent = "";
  gate.hidden = false;
  setTimeout(() => {
    (mode === "setup" ? $("#gate-name") : $("#gate-signin-password"))?.focus();
  }, 50);
}

async function checkProfile() {
  await refreshProfile();
  const profile = state.profile || {};
  if (!profile.configured) {
    showGate("setup");
    return;
  }
  if (profile.has_password) {
    showGate("signin");
    return;
  }
  $("#gate").hidden = true;
}

$("#gate-submit")?.addEventListener("click", async () => {
  const button = $("#gate-submit");
  const error = $("#gate-error");
  button.disabled = true;
  if (error) error.textContent = "";
  try {
    if (gateMode === "setup") {
      const name = $("#gate-name")?.value.trim() || "";
      const password = $("#gate-password")?.value || "";
      if (!name) {
        if (error) error.textContent = "Give the profile a name.";
        return;
      }
      const data = await api("/api/profile", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name, password }),
      });
      state.profile = data.profile;
      toast(data.message || `Welcome, ${name}.`);
    } else {
      const data = await api("/api/profile/signin", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ password: $("#gate-signin-password")?.value || "" }),
      });
      if (!data.ok) {
        if (error) error.textContent = data.error || "That password is not right.";
        return;
      }
    }
    $("#gate").hidden = true;
    await refreshProfile();
    renderRail();
  } catch (err) {
    if (error) error.textContent = err.message || "The profile could not be opened.";
  } finally {
    button.disabled = false;
  }
});

$("#gate-signin-password")?.addEventListener("keydown", (event) => {
  if (event.key === "Enter") $("#gate-submit")?.click();
});
$("#gate-name")?.addEventListener("keydown", (event) => {
  if (event.key === "Enter") $("#gate-password")?.focus();
});

$("#profile-button")?.addEventListener("click", () => showView("settings"));
$("#profile-more")?.addEventListener("click", () => showView("settings"));

/* ------------------------------------------------------------
   The session search
   ------------------------------------------------------------ */

function openSessionSearch() {
  modal.open(
    "Search sessions",
    `<input id="session-search-input" class="modal-search" type="text" placeholder="Search conversations…" />
     <div id="session-search-results" style="margin-top:12px"></div>`,
  );
  const field = $("#session-search-input");
  const results = $("#session-search-results");
  const draw = () => {
    const needle = field.value.trim().toLowerCase();
    const list = state.sessions.filter(
      (session) =>
        !needle ||
        (session.title || "").toLowerCase().includes(needle) ||
        (session.workspace || "").toLowerCase().includes(needle),
    );
    results.innerHTML = list.length
      ? list
          .map(
            (session) =>
              `<button class="card-tile" data-search-session="${escapeHtml(session.id)}" style="text-align:left;margin-bottom:6px">
                <strong>${escapeHtml(session.title || "Conversation")}</strong>
                <span>${escapeHtml(projectName(session.workspace) || "This machine")}</span>
              </button>`,
          )
          .join("")
      : `<p class="section-note">Nothing matches.</p>`;
    $$("[data-search-session]", results).forEach((button) => {
      button.addEventListener("click", () => {
        modal.close();
        openSession(button.dataset.searchSession);
      });
    });
  };
  field?.addEventListener("input", draw);
  draw();
  field?.focus();
}

/* ------------------------------------------------------------
   The command palette
   Ctrl+K opens it. It searches the screens that work, the
   conversations on this machine and the actions the app has.
   ------------------------------------------------------------ */

/** What the palette can do, gathered fresh each time it opens. */
function paletteEntries() {
  const entries = [];

  /* The screens come from the rail itself, so the palette can only offer
     a screen that the rail already offers. */
  for (const item of $$(".nav-item")) {
    entries.push({
      group: "Screens",
      title: item.dataset.title || item.textContent.trim(),
      hint: "Go to",
      run: () => showView(item.dataset.view),
    });
  }

  for (const session of state.sessions) {
    entries.push({
      group: "Conversations",
      title: session.title || "Conversation",
      hint: projectName(session.workspace) || "This machine",
      run: () => openSession(session.id),
    });
  }

  entries.push(
    {
      group: "Actions",
      title: "New session",
      hint: "Ctrl+N",
      run: () => openNewSession(),
    },
    {
      group: "Actions",
      title: "Search conversations",
      hint: "Ctrl+Shift+F",
      run: () => openSessionSearch(),
    },
    {
      group: "Actions",
      title: "Settings",
      hint: "",
      run: () => showView("settings"),
    },
    {
      group: "Actions",
      title: "Show or hide the avatar panel",
      hint: "",
      run: () => $("#avatar-panel-toggle")?.click(),
    },
  );

  return entries;
}

function openCommandPalette() {
  modal.open(
    "Quick actions",
    `<input id="palette-input" class="palette-input" type="text" placeholder="Search actions and settings…" />
     <div id="palette-results" style="margin-top:12px"></div>`,
  );
  const field = $("#palette-input");
  const results = $("#palette-results");
  let entries = [];
  let selected = 0;

  const run = (index) => {
    const entry = entries[index];
    if (!entry) return;
    modal.close();
    entry.run();
  };

  const draw = () => {
    const needle = field.value.trim().toLowerCase();
    entries = paletteEntries().filter(
      (entry) =>
        !needle ||
        entry.title.toLowerCase().includes(needle) ||
        entry.hint.toLowerCase().includes(needle),
    );
    if (!entries.length) {
      results.innerHTML = `<p class="section-note">Nothing matches.</p>`;
      return;
    }
    let html = "";
    let group = "";
    entries.forEach((entry, index) => {
      if (entry.group !== group) {
        group = entry.group;
        html += `<div class="palette-group">${escapeHtml(group)}</div>`;
      }
      html += `<button class="palette-row${index === selected ? " active" : ""}" data-palette-index="${index}">
        <span class="palette-title">${escapeHtml(entry.title)}</span>
        <span class="palette-hint">${escapeHtml(entry.hint)}</span>
      </button>`;
    });
    results.innerHTML = html;
    $$("[data-palette-index]", results).forEach((button) => {
      button.addEventListener("click", () => run(Number(button.dataset.paletteIndex)));
    });
  };

  const move = (step) => {
    if (!entries.length) return;
    selected = (selected + step + entries.length) % entries.length;
    draw();
    results.querySelector(".palette-row.active")?.scrollIntoView({ block: "nearest" });
  };

  field?.addEventListener("input", () => {
    selected = 0;
    draw();
  });
  field?.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      move(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      move(-1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      run(selected);
    }
  });

  draw();
  field?.focus();
}

/* The shortcuts the spec asks for. They do nothing while the profile
   gate is up, because the gate is the only thing that can be used then. */
document.addEventListener("keydown", (event) => {
  if (!(event.ctrlKey || event.metaKey)) return;
  if (!$("#gate")?.hidden) return;
  const key = event.key.toLowerCase();
  if (key === "k") {
    event.preventDefault();
    openCommandPalette();
  } else if (key === "n") {
    event.preventDefault();
    openNewSession();
  } else if (key === "f" && event.shiftKey) {
    event.preventDefault();
    openSessionSearch();
  }
});

/* ------------------------------------------------------------
   A new conversation
   ------------------------------------------------------------ */

/** The workspace a new conversation starts in. */
function defaultWorkspace() {
  const folders = state.workspaces || [];
  if (!folders.length) return "";
  const last = state.settings?.last_project;
  if (last && folders.some((folder) => folder === last)) return last;
  return folders[0];
}

/* The choices made on the new-session screen, before anything is sent. */
state.newSession = { workspace: "", model: null, effort: null };

/** Open the new-session screen.
 *
 * Nothing is created here. The conversation is made when the person writes
 * something and sends it, so a thought that was never sent leaves no empty
 * row in the rail.
 */
function openNewSession(folder) {
  state.newSession.workspace = folder === undefined ? defaultWorkspace() : folder;
  state.newSession.model = state.selectedModel || null;
  state.newSession.effort = state.selectedEffort || null;
  const input = $("#new-input");
  if (input) input.value = "";
  renderNewSessionSelects();
  showView("new");
  input?.focus();
}

/** Show the choices on the new-session screen. */
function renderNewSessionSelects() {
  const chip = $("#new-setup-label");
  if (chip) {
    const model = state.modelOptions.find((m) => m.id === state.newSession.model);
    const name = model ? model.display_name : "Choose a model";
    const effort = state.newSession.effort ? ` · ${state.newSession.effort}` : "";
    chip.textContent = `${name}${effort}`;
  }
  const workspace = $("#new-workspace-label");
  if (workspace) {
    const folder = state.newSession.workspace;
    workspace.textContent = folder ? projectName(folder) : "No workspace";
    const button = $("#new-workspace");
    if (button) {
      button.title = folder
        ? `The folder this conversation will work in: ${folder}`
        : "Choose the folder this conversation will work in";
    }
  }
  renderSuggestions();
}

/** The things a person can start with. */
const SUGGESTIONS = [
  ["Summarise a file", "Summarise the file I point you at and say what matters in it."],
  ["Review this workspace", "Look through this workspace and tell me what needs attention."],
  ["Draft a plan", "Draft a plan for the work I describe, with the steps in order."],
  ["Automate a task", "Work out how to automate this task and show me the steps."],
];

/** Show the starting points under the composer. */
function renderSuggestions() {
  const body = $("#new-suggestions");
  if (!body) return;
  body.innerHTML = SUGGESTIONS.map(
    ([title, prompt]) =>
      `<button class="suggestion" type="button" data-suggestion="${escapeHtml(prompt)}">${escapeHtml(title)}</button>`,
  ).join("");
  $$("[data-suggestion]", body).forEach((button) => {
    button.addEventListener("click", () => {
      const input = $("#new-input");
      if (!input) return;
      input.value = button.dataset.suggestion || "";
      input.focus();
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  });
}

/** The one menu of the new-session screen.
 *
 * Everything that decides how the conversation runs is in one place: the
 * model, the effort, the engine and the workspace. The person clicks once
 * and sees the whole choice.
 */
function openSetupMenu(anchor) {
  closeModelPopover();
  const models = visibleModels();
  const pinned = models.filter((model) => (state.pinnedModels || []).includes(model.id));
  const rest = models.filter((model) => !(state.pinnedModels || []).includes(model.id));
  const groups = new Map();
  for (const model of rest) {
    const key = model.provider_name || model.provider_id || "Other";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(model);
  }

  const chosen = state.modelOptions.find((m) => m.id === state.newSession.model);
  const levels = (chosen && chosen.effort_levels) || [];

  const pop = document.createElement("div");
  pop.className = "popover setup-popover";
  pop.setAttribute("role", "dialog");
  pop.setAttribute("aria-label", "How this conversation runs");
  pop.innerHTML = `
    <div class="popover-search">
      <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M16 16l4 4"/></svg>
      <input type="text" id="setup-search" placeholder="Search models..." autocomplete="off" />
    </div>
    <div class="popover-list" id="setup-list">
      ${pinned.length ? `<div class="model-group"><div class="model-group-head">Pinned</div>${pinned.map((model) => modelRow(model, model.id === state.newSession.model)).join("")}</div>` : ""}
      ${[...groups.entries()]
        .map(
          ([provider, list]) => `<div class="model-group">
            <div class="model-group-head">${escapeHtml(provider)}</div>
            ${list.map((model) => modelRow(model, model.id === state.newSession.model)).join("")}
          </div>`,
        )
        .join("") || `<p class="popover-empty">No model is available yet. Connect a provider and its models appear here.</p>`}
    </div>
    <div class="setup-section">
      <div class="setup-section-head">Effort</div>
      ${
        levels.length
          ? `<div class="setup-choices">${["", ...levels]
              .map(
                (level) => `<button class="setup-choice${(state.newSession.effort || "") === level ? " selected" : ""}" data-setup-effort="${escapeHtml(level)}">
                  <span>${escapeHtml(level ? level.charAt(0).toUpperCase() + level.slice(1) : "Default")}</span>
                  ${(state.newSession.effort || "") === level ? '<span class="effort-check">✓</span>' : ""}
                </button>`,
              )
              .join("")}</div>`
          : `<p class="popover-note">${escapeHtml(effortNote(chosen))}</p>`
      }
    </div>
    <div class="setup-section">
      <div class="setup-section-head">Engine</div>
      <div class="setup-choices">
        ${[
          ["auto", "Auto", "The router picks by what the task needs."],
          ["opencode", "OpenCode", "The supervised sidecar. It has the tools."],
          ["rig", "Rig", "The in-process agent. It applies the effort level."],
        ]
          .map(
            ([id, label, note]) => `<button class="setup-choice${(state.engineChoice || "auto") === id ? " selected" : ""}" data-setup-engine="${id}" title="${escapeHtml(note)}">
              <span>${escapeHtml(label)}</span>
              ${(state.engineChoice || "auto") === id ? '<span class="effort-check">✓</span>' : ""}
            </button>`,
          )
          .join("")}
      </div>
    </div>
    <div class="popover-foot-links">
      <button id="setup-connect-provider">Connect more providers</button>
    </div>`;
  document.body.appendChild(pop);
  placePopover(pop, anchor);
  modelPopover = pop;

  const search = $("#setup-search");
  search?.focus();
  search?.addEventListener("input", () => {
    const needle = (search.value || "").trim().toLowerCase();
    $$(".model-row", pop).forEach((row) => {
      row.hidden = needle.length > 0 && !row.textContent.toLowerCase().includes(needle);
    });
    $$(".model-group", pop).forEach((group) => {
      group.hidden = !$$(".model-row", group).some((row) => !row.hidden);
    });
  });

  $$("[data-model-id]", pop).forEach((row) => {
    row.addEventListener("click", async (event) => {
      if (event.target.closest("[data-pin-model]")) return;
      state.newSession.model = row.dataset.modelId || null;
      /* A model that does not take the level that was chosen has the
         level reset, rather than keeping a level that does nothing. */
      const model = state.modelOptions.find((m) => m.id === state.newSession.model);
      if (model && !model.effort_levels?.includes(state.newSession.effort)) {
        state.newSession.effort = null;
      }
      renderNewSessionSelects();
      openSetupMenu(anchor);
    });
  });

  $$("[data-pin-model]", pop).forEach((button) => {
    button.addEventListener("click", async (event) => {
      event.stopPropagation();
      await togglePinnedModel(button.dataset.pinModel);
      openSetupMenu(anchor);
    });
  });

  $$("[data-setup-effort]", pop).forEach((button) => {
    button.addEventListener("click", () => {
      state.newSession.effort = button.dataset.setupEffort || null;
      renderNewSessionSelects();
      openSetupMenu(anchor);
    });
  });

  $$("[data-setup-engine]", pop).forEach((button) => {
    button.addEventListener("click", async () => {
      const engine = button.dataset.setupEngine;
      try {
        await api("/api/engine/select", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ engine }),
        });
        state.engineChoice = engine;
        renderEngineSelect();
        renderNewSessionSelects();
        openSetupMenu(anchor);
      } catch (err) {
        toast(err.message || "the engine could not be changed", true);
      }
    });
  });

  $$("[data-setup-workspace]", pop).forEach((button) => {
    button.addEventListener("click", () => {
      state.newSession.workspace = button.dataset.setupWorkspace || "";
      renderNewSessionSelects();
      openSetupMenu(anchor);
    });
  });

  $("#setup-connect-provider")?.addEventListener("click", () => {
    closeModelPopover();
    openProviderDirectory();
  });
}

/** The folder a new conversation will work in.
 *
 * The workspace sits beside the model choice, not inside it, so the
 * person can see at a glance which folder the conversation belongs to.
 */
function openNewWorkspaceMenu(anchor) {
  closeModelPopover();
  const folders = state.workspaces || [];
  const pop = document.createElement("div");
  pop.className = "popover workspace-popover";
  pop.setAttribute("role", "dialog");
  pop.setAttribute("aria-label", "Choose a workspace");
  pop.innerHTML = `
    <div class="popover-head">
      <span class="popover-head-text"><strong>Workspace</strong><span>The folder this conversation works in</span></span>
    </div>
    <div class="popover-list">
      ${
        folders.length
          ? folders
              .map(
                (folder) => `<button class="setup-choice${state.newSession.workspace === folder ? " selected" : ""}" data-setup-workspace="${escapeHtml(folder)}">
                  <span>${escapeHtml(projectName(folder))}</span>
                  ${state.newSession.workspace === folder ? '<span class="effort-check">✓</span>' : ""}
                </button>`,
              )
              .join("")
          : `<p class="popover-empty">No workspace is bound yet. Add one on the Workspaces screen and it appears here.</p>`
      }
    </div>
    <div class="popover-foot-links">
      <button id="setup-add-workspace">Add a workspace</button>
    </div>`;
  document.body.appendChild(pop);
  placePopover(pop, anchor);
  modelPopover = pop;

  $$("[data-setup-workspace]", pop).forEach((button) => {
    button.addEventListener("click", () => {
      state.newSession.workspace = button.dataset.setupWorkspace || "";
      renderNewSessionSelects();
      closeModelPopover();
    });
  });

  $("#setup-add-workspace")?.addEventListener("click", () => {
    closeModelPopover();
    showView("projects");
  });
}

$("#new-setup")?.addEventListener("click", () => openSetupMenu($("#new-setup")));
$("#new-workspace")?.addEventListener("click", () => openNewWorkspaceMenu($("#new-workspace")));

$("#new-form")?.addEventListener("submit", async (event) => {
  event.preventDefault();
  const input = $("#new-input");
  const prompt = (input?.value || "").trim();
  if (!prompt) {
    input?.focus();
    return;
  }
  await startFromNewSession(prompt);
});

$("#new-attach")?.addEventListener("click", () => $("#new-file")?.click());
$("#new-file")?.addEventListener("change", async (event) => {
  const file = event.target.files?.[0];
  event.target.value = "";
  if (!file) return;
  if (file.size > 256 * 1024) {
    toast(`${file.name} is ${Math.round(file.size / 1024)} KB. The limit for one file is 256 KB.`, true);
    return;
  }
  let text;
  try {
    text = await file.text();
  } catch {
    toast(`${file.name} could not be read as text.`, true);
    return;
  }
  const input = $("#new-input");
  const block = `File: ${file.name}\n${text}`;
  if (input) {
    input.value = input.value ? `${input.value}\n\n${block}` : block;
    input.focus();
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }
});

/** Make the conversation and send what was written.
 *
 * The conversation is made here, with the workspace, the model and the
 * effort that were chosen on the screen, and it goes under that workspace
 * in the rail.
 */
async function startFromNewSession(prompt) {
  try {
    /* The conversation being left keeps what was typed in it. */
    await saveDraftNow();
    const data = await api("/api/sessions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title: sessionTitleFrom(prompt),
        workspace: state.newSession.workspace,
        model: state.newSession.model || state.selectedModel || null,
        effort: state.newSession.effort || state.selectedEffort || null,
        engine: state.engineChoice || "auto",
      }),
    });
    state.session = data.session || data;
    clearChatLog();
    restoreDraft("");
    await refreshSessions();
    renderWorkspaceSelect();
    showView("chat");
    await sendChatMessage(prompt);
  } catch (err) {
    toast(err.message || "the conversation could not be started", true);
  }
}

/* ------------------------------------------------------------
   The approvals
   ------------------------------------------------------------ */

async function refreshApprovals() {
  let pending = [];
  try {
    const data = await api("/api/approvals");
    pending = data.pending || [];
  } catch (err) {
    console.warn("the pending requests could not be read", err);
    return;
  }
  state.approvals = pending;

  const badge = $("#tasks-badge");
  if (badge) {
    badge.textContent = String(pending.length);
    badge.hidden = pending.length === 0;
  }

  const log = $("#chat-log");
  if (!log) return;
  const shown = new Set(pending.map((item) => item.id));
  $$(".approval-card", log).forEach((card) => {
    if (!shown.has(card.dataset.approval)) card.remove();
  });
  for (const item of pending) {
    if (log.querySelector(`.approval-card[data-approval="${CSS.escape(item.id)}"]`)) continue;
    const card = document.createElement("div");
    card.className = "approval-card";
    card.dataset.approval = item.id;

    const title = document.createElement("strong");
    title.className = "approval-title";
    title.textContent = item.summary || item.capability || "A request needs your answer";
    const detail = document.createElement("div");
    detail.className = "approval-detail";
    detail.textContent = item.detail || `${item.capability}${item.project ? ` · ${item.project}` : ""}`;
    const actions = document.createElement("div");
    actions.className = "approval-actions";

    /* A request that was left over from a previous run cannot be
       answered: the work it belonged to is gone. It is shown as such,
       with a way to put it away. */
    if (item.state === "abandoned") {
      card.classList.add("approval-card-abandoned");
      detail.textContent = `${detail.textContent} · left over from a previous run. The work it belonged to is no longer running, so there is nothing to answer.`;
      const dismiss = document.createElement("button");
      dismiss.className = "connect-btn";
      dismiss.textContent = "Put it away";
      dismiss.addEventListener("click", async () => {
        dismiss.disabled = true;
        try {
          await api(`/api/approvals/${encodeURIComponent(item.id)}/dismiss`, {
            method: "POST",
          });
          card.remove();
          await refreshApprovals();
        } catch (err) {
          dismiss.disabled = false;
          toast(err.message || "the request could not be put away", true);
        }
      });
      actions.appendChild(dismiss);
      card.append(title, detail, actions);
      messageColumn()?.appendChild(card);
      log.scrollTop = log.scrollHeight;
      continue;
    }

    for (const [answer, label, kind] of [
      ["once", "Allow once", "primary"],
      ["always", "Always for this project", ""],
      ["reject", "Deny", "danger"],
    ]) {
      const button = document.createElement("button");
      button.className = kind ? `connect-btn ${kind}` : "connect-btn";
      button.textContent = label;
      button.addEventListener("click", async () => {
        button.disabled = true;
        try {
          await api(`/api/approvals/${encodeURIComponent(item.id)}`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ answer }),
          });
          card.remove();
          await refreshApprovals();
        } catch (err) {
          button.disabled = false;
          toast(err.message || "the answer did not reach the gate", true);
        }
      });
      actions.appendChild(button);
    }

    card.append(title, detail, actions);
    messageColumn()?.appendChild(card);
    log.scrollTop = log.scrollHeight;
  }
}

/* ------------------------------------------------------------
   The avatar
   ------------------------------------------------------------ */

const avatar = { three: null, state: "idle", budget: null, started: false };

function showAvatarUnavailable(reason) {
  const notice = $("#avatar-unavailable");
  const detail = $("#avatar-unavailable-reason");
  if (detail) detail.textContent = reason || "";
  if (notice) notice.hidden = false;
  const canvas = $("#avatar-webgl");
  if (canvas) canvas.hidden = true;
}

/* The face is built only when its panel is on screen. A WebGL context
   created inside a hidden panel is dropped by the browser. */
function ensureAvatar() {
  if (avatar.started) return;
  const stage = $("#stage-body");
  if (!stage || !stage.getBoundingClientRect().height) return;
  avatar.started = true;
  const canvas = $("#avatar-webgl");
  if (!canvas) return;
  avatar.three = createNanoCubeAvatar({
    canvas,
    container: canvas.parentElement,
    cubeBudget: avatar.budget,
    onLost: (reason) => {
      avatar.three = createFallbackAvatar(reason || "the GPU context was lost");
      showAvatarUnavailable(reason || "the GPU context was lost");
    },
  });
  if (avatar.three.mode === "webgl") {
    canvas.hidden = false;
  } else {
    showAvatarUnavailable(avatar.three.error);
  }
}

/* What to say when the hardware cannot be opened.

 The browser's own words are short and technical: "NotReadableError:
 Device in use". The person is told what happened and what it means, and
 the app keeps its own voice. */
function hardwareRefusal(error, what) {
const name = error?.name || "";
if (name === "NotAllowedError") {
  return `The ${what} was not allowed.`;
}
if (name === "NotFoundError") {
  return `There is no ${what} on this machine.`;
}
if (name === "NotReadableError") {
  return `The ${what} is in use by another application.`;
}
if (name === "OverconstrainedError") {
  return `That ${what} could not be opened.`;
}
return `The ${what} could not be opened.`;
}

/* The camera, with the face.

   The webcam is the avatar's eyes: the person looks through the camera and
   the face sees it. The capture never leaves the machine unless the person
   sends it somewhere.

   The person is asked in the app's own dialog, and the camera is only
   opened after they said yes. The backend owns the record of that consent:
   the session starts in `awaiting-permission` and only runs once it is
   granted.

   The webview is the only part of the application that can open a camera,
   so it reports the cameras it can see to the backend before a session
   starts, and it sends the frames it reads from the camera back to the
   backend, so the session counts what it really captured. */
/* Where a camera frame would go if one were sent now.
   The backend knows the model that would take it and the provider behind
   that model, so the consent can name both. */
async function cameraDestination() {
  try {
    const destination = await api("/api/vision/destination");
    return destination || {};
  } catch (err) {
    return {};
  }
}

/* The wording of the consent.
   The person is told the provider by name and whether the frames stay on
   this machine, because that is the question the consent is about. */
function cameraConsentText(destination) {
  const where = destination.available
    ? destination.local
      ? `Frames stay on this machine: <strong>${escapeHtml(destination.provider || "the local model")}</strong> runs here.`
      : `Frames are sent to <strong>${escapeHtml(destination.provider || "a provider")}</strong>, outside this machine.`
    : `No connected model can see images right now, so frames would stay on this machine.`;

  return (
    `<p class="section-note">The camera is the face's eyes: the face looks through it.</p>` +
    `<p class="section-note">${where}</p>` +
    `<p class="section-note">You can stop sending frames at any time, and the camera is off when you close the app.</p>`
  );
}

/* The note under the face, saying what the camera is doing and where the
   frames go. */
function cameraIndicatorText(destination) {
  if (!destination || !destination.available) {
    return "The camera is on. The face is looking. No model can see the frames.";
  }
  if (destination.local) {
    return `The camera is on. The face is looking. Frames stay on this machine (${destination.provider}).`;
  }
  return `The camera is on. The face is looking. Frames go to ${destination.provider}.`;
}

async function toggleCamera() {
  const button = $("#avatar-camera-btn");
  const indicator = $("#camera-indicator");
  if (state.capturing) {
    await stopCamera();
    return;
  }

  /* The consent has to name where the frames go, so the destination is
     asked for before the question is put. */
  const destination = await cameraDestination();
  const allowed = await askInModal(
    "Allow the camera?",
    cameraConsentText(destination),
    "Allow the camera",
  );
  if (!allowed) {
    toast("The camera is off.");
    return;
  }

  let stream = null;
  try {
    /* The shell only lets the webview open the camera while this gate is
       open, and the webview asks for the hardware before the capture
       session exists. The person has already agreed in the dialog above,
       so the gate is opened before the camera is asked for. */
    await setCameraConsent(true);
    stream = await navigator.mediaDevices.getUserMedia({ video: true });
    const track = stream.getVideoTracks()[0];
    const settings = track?.getSettings?.() || {};

    /* The backend is told which cameras exist, so a capture that names a
       camera it has not heard of is refused. A camera that has not been
       opened yet has no id of its own, and an empty id cannot be named,
       so those are left out. */
    const seen = await navigator.mediaDevices.enumerateDevices();
    const cameras = seen
      .filter((device) => device.kind === "videoinput" && device.deviceId)
      .map((device) => ({ id: device.deviceId, label: device.label || "The camera" }));
    if (cameras.length === 0) {
      cameras.push({
        id: settings.deviceId || "camera",
        label: track?.label || "The camera",
      });
    }
    await api("/api/vision/devices", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ devices: cameras }),
    });

    /* The capture names the camera the backend was told about.
       The track carries its own device id, and that id is not always one
       of the enumerated cameras: a stream that did not come from a camera
       has an id of its own. Sending it would name a camera the backend
       has not heard of, and the capture would be refused. */
    const deviceId =
      cameras.find((camera) => camera.id === settings.deviceId)?.id || cameras[0].id;

    const started = await api("/api/vision/capture", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        action: "start",
        source: "camera",
        mode: "snapshot",
        device_id: deviceId,
      }),
    });
    const session = started.session || {};
    const sessionId = session.id || null;
    state.captureSessionId = sessionId;

    if (session.state === "awaiting-permission") {
      /* The person already said yes in the dialog above, so the backend is
         told the consent it is waiting for. The destination goes with it,
         so the session's record says where the frames go. */
      const granted = await api("/api/vision/capture", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "grant",
          session_id: sessionId,
          provider_id: destination.available ? destination.provider_id : null,
          provider: destination.available ? destination.provider : null,
          local: destination.available ? Boolean(destination.local) : true,
        }),
      });
      const after = granted.session || {};
      if (after.state !== "active") {
        state.captureSessionId = null;
        stopCameraStream(stream);
        await setCameraConsent(false);
        toast("The camera did not start.", true);
        return;
      }
    } else if (session.state !== "active") {
      state.captureSessionId = null;
      stopCameraStream(stream);
      await setCameraConsent(false);
      toast("The camera is not available.", true);
      return;
    }

    state.capturing = true;
    state.cameraStream = stream;
    state.cameraDestination = destination;
    state.cameraConsentLive = true;
    state.cameraDetached = false;
    button?.classList.add("active");
    if (indicator) {
      indicator.hidden = false;
      const text = $("#camera-indicator-text");
      if (text) text.textContent = cameraIndicatorText(destination);
    }
    toast("The camera is on.");
    startCameraFrames(stream, sessionId);
  } catch (err) {
    state.captureSessionId = null;
    stopCameraStream(stream);
    /* The camera did not open, so the shell stops letting the webview
       open it. */
    await setCameraConsent(false);
    toast(hardwareRefusal(err, "camera"), true);
  }
}

/* Release the camera. The light on the camera goes out with the track. */
function stopCameraStream(stream) {
  const tracks = stream?.getTracks?.() || [];
  for (const track of tracks) {
    try {
      track.stop();
    } catch (err) {
      /* The track is already gone, which is the state we wanted. */
    }
  }
}

/* Read frames from the camera and send them to the backend, so the session
   counts what it really captured. One frame a second is enough to prove the
   camera is live and to keep the count honest. */
function startCameraFrames(stream, sessionId) {
  const video = document.createElement("video");
  video.srcObject = stream;
  video.muted = true;
  video.play().catch(() => {});
  state.cameraVideo = video;

  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d");

  const timer = setInterval(async () => {
    if (!state.capturing || !sessionId) {
      clearInterval(timer);
      return;
    }
    const image = readCameraFrame(video, canvas, context);
    if (!image) return;
    /* The frame the chat path sends is the one the camera read last. */
    state.cameraFrame = image;
    showCameraAttachment();
    try {
      await api("/api/vision/frame", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ session_id: sessionId, image }),
      });
    } catch (err) {
      /* A frame that cannot be sent is not worth interrupting the session
         for; the next one may go through. */
    }
  }, 1000);

  state.cameraTimer = timer;
}

/* The current picture of the camera, as base64 JPEG.
   An empty string means the camera has not produced a frame yet. */
function readCameraFrame(video, canvas, context) {
  if (!video || !video.videoWidth || !video.videoHeight) return "";
  canvas.width = video.videoWidth;
  canvas.height = video.videoHeight;
  context.drawImage(video, 0, 0);
  try {
    return canvas.toDataURL("image/jpeg", 0.7).split(",")[1] || "";
  } catch (err) {
    return "";
  }
}

/* Turn the camera off and end the session on the backend. */
async function stopCamera() {
  if (state.cameraTimer) {
    clearInterval(state.cameraTimer);
    state.cameraTimer = null;
  }
  stopCameraStream(state.cameraStream);
  state.cameraStream = null;
  state.cameraFrame = null;
  state.cameraVideo = null;
  state.cameraDestination = null;
  state.cameraConsentLive = false;
  state.cameraDetached = false;
  hideCameraAttachment();

  try {
    /* Every session is ended, not only the one this page remembers: a
       session left over from a reloaded page would keep the camera lit
       with no way to turn it off. */
    await api("/api/vision/capture", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ action: "stop-all" }),
    });
  } catch (err) {
    toast(err.message || "the capture could not be stopped.", true);
  }
  /* The camera is closed, so the shell stops letting the webview open
     it. */
  await setCameraConsent(false);
  state.capturing = false;
  state.captureSessionId = null;
  $("#avatar-camera-btn")?.classList.remove("active");
  const indicator = $("#camera-indicator");
  if (indicator) indicator.hidden = true;
  toast("The camera is off.");
}

/* The frame that rides along with the next message, shown above the
   composer so the person can see it and take it off. */
function showCameraAttachment() {
  const wrap = $("#composer-attachments");
  if (!wrap) return;
  const text = $("#camera-attachment-text");
  if (text) {
    const destination = state.cameraDestination;
    if (destination?.available && !destination.local) {
      text.textContent = `Camera frame attached, goes to ${destination.provider}`;
    } else {
      text.textContent = "Camera frame attached, stays on this machine";
    }
  }
  wrap.hidden = false;
}

function hideCameraAttachment() {
  const wrap = $("#composer-attachments");
  if (wrap) wrap.hidden = true;
}

/* Take the frame off the next message without turning the camera off.
   The camera keeps running; the picture just does not travel. */
function detachCameraFrame() {
  state.cameraDetached = true;
  hideCameraAttachment();
  toast("The camera frame will not be sent with the next message.");
}

/* Withdraw the consent for this session.
   The camera keeps running, but no frame may be sent from it again. */
async function revokeCameraConsent() {
  const sessionId = state.captureSessionId;
  state.cameraConsentLive = false;
  state.cameraDetached = true;
  hideCameraAttachment();

  if (sessionId) {
    try {
      await api("/api/vision/capture", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "revoke", session_id: sessionId }),
      });
    } catch (err) {
      toast(err.message || "The consent could not be withdrawn.", true);
      return;
    }
  }

  /* The consent is gone, so the shell stops letting the webview open the
     camera. The camera keeps running for now, but nothing new may be
     opened behind the app's back. */
  await setCameraConsent(false);

  const text = $("#camera-indicator-text");
  if (text) text.textContent = "The camera is on. Frames are not being sent.";
  toast("Camera frames are no longer sent.");
}

$("#avatar-camera-btn")?.addEventListener("click", () => toggleCamera());
$("#camera-revoke")?.addEventListener("click", () => revokeCameraConsent());
$("#camera-detach")?.addEventListener("click", () => detachCameraFrame());

/* The camera is released when the page goes away, so the light on the
   camera does not stay on after the window is closed. */
window.addEventListener("pagehide", () => {
  stopCameraStream(state.cameraStream);
  state.cameraStream = null;
  if (state.cameraTimer) {
    clearInterval(state.cameraTimer);
    state.cameraTimer = null;
  }
});

$("#avatar-panel-toggle")?.addEventListener("click", () => {
  const app = $("#app");
  app.classList.toggle("avatar-collapsed");
  if (!app.classList.contains("avatar-collapsed")) {
    requestAnimationFrame(ensureAvatar);
    window.dispatchEvent(new Event("resize"));
  }
  /* The stage is part of the room, so it comes back the way it was left. */
  saveSettings({ stage_collapsed: app.classList.contains("avatar-collapsed") });
});
$("#avatar-panel-close")?.addEventListener("click", () => {
  const app = $("#app");
  app?.classList.add("avatar-collapsed");
  saveSettings({ stage_collapsed: true });
});

/* ------------------------------------------------------------
   The voice
   ------------------------------------------------------------ */

const voice = {
  ctx: null,
  playing: false,
  frames: [],
  startAt: 0,
  durationMs: 0,
  recorder: null,
  stream: null,
};

/* The audio comes back as 16 bit PCM, and the lip-sync frames come with it.
   The mouth is driven from those frames, on the audio clock, so the lips
   are in step with the sound instead of guessing at it. */
function decodePcm(base64) {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  const view = new DataView(bytes.buffer);
  const samples = new Float32Array(Math.floor(bytes.length / 2));
  for (let i = 0; i < samples.length; i += 1) {
    samples[i] = view.getInt16(i * 2, true) / 32768;
  }
  return samples;
}

function audioContext() {
  if (!voice.ctx) {
    const Ctor = window.AudioContext || window.webkitAudioContext;
    voice.ctx = new Ctor();
  }
  if (voice.ctx.state === "suspended") voice.ctx.resume();
  return voice.ctx;
}

/* Speak a line, and move the mouth with it. */
async function speakText(text) {
  if (!text || !text.trim()) return;
  let data;
  try {
    data = await api("/api/voice/speak", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        text,
        voice_id: state.settings?.voice_id || null,
      }),
    });
  } catch (err) {
    toast(err.message || "the voice could not speak.", true);
    return;
  }

  const audio = data.audio || {};
  const frames = data.frames || [];
  const samples = decodePcm(audio.pcm_base64 || "");

  const ctx = audioContext();
  const channels = audio.channels || 1;
  const buffer = ctx.createBuffer(channels, samples.length, audio.sample_rate || 22050);
  for (let channel = 0; channel < channels; channel += 1) {
    buffer.copyToChannel(samples, channel);
  }
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  source.connect(ctx.destination);

  voice.playing = true;
  voice.frames = frames;
  voice.startAt = ctx.currentTime;
  voice.durationMs = audio.duration_ms || 0;
  state.speaking = true;
  avatar.three?.setState?.("speaking");

  source.onended = () => {
    voice.playing = false;
    voice.frames = [];
    state.speaking = false;
    avatar.three?.setMouth?.(0, "rest");
    avatar.three?.setState?.("idle");
    const stage = $("#stage-body");
    if (stage) {
      stage.dataset.mouth = "0";
      stage.dataset.viseme = "rest";
    }
  };
  source.start();

  /* The mouth follows the frames on the audio clock. Each frame says how
     open the mouth is at that moment, and which shape it takes. */
  const drive = () => {
    if (!voice.playing) return;
    const elapsed = (ctx.currentTime - voice.startAt) * 1000;
    let frame = null;
    for (let i = voice.frames.length - 1; i >= 0; i -= 1) {
      if (voice.frames[i].time_ms <= elapsed) {
        frame = voice.frames[i];
        break;
      }
    }
    if (frame) {
      avatar.three?.setMouth?.(frame.openness, frame.viseme);
      /* The panel carries the mouth value, so the lip sync can be seen and
         checked without guessing. */
      const stage = $("#stage-body");
      if (stage) {
        stage.dataset.mouth = String(frame.openness);
        stage.dataset.viseme = String(frame.viseme);
      }
    }
    requestAnimationFrame(drive);
  };
  requestAnimationFrame(drive);
}

/* Tell the backend what the person agreed to about the camera.
   The desktop shell asks that backend before it lets the webview open the
   camera, so the gate is opened before the hardware is asked for. */
async function setCameraConsent(allowed) {
  try {
    await api("/api/hardware/camera", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ allowed }),
    });
  } catch (err) {
    /* The gate stays as it was; the hardware request will be refused and
       the person is told the camera did not open. */
  }
}

/* Tell the backend what the person agreed to about the microphone.
   The desktop shell asks that backend before it lets the webview open the
   microphone, so the gate is opened before the hardware is asked for. */
async function setMicrophoneConsent(allowed) {
  try {
    await api("/api/hardware/microphone", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ allowed }),
    });
  } catch (err) {
    /* The gate stays as it was; the hardware request will be refused and
       the person is told the microphone did not open. */
  }
}

async function toggleListening() {
  const button = $("#chat-mic-btn");
  if (state.listening) {
    stopListening();
    return;
  }
  const allowed = await askInModal(
    "Allow the microphone?",
    '<p class="section-note">The microphone is only heard while the app is listening. Nothing is recorded unless you press Listen.</p>',
    "Allow the microphone",
  );
  if (!allowed) {
    toast("The microphone is off.");
    await setMicrophoneConsent(false);
    return;
  }
  try {
    /* The shell only lets the webview open the microphone while this gate
       is open, so the consent is recorded before the hardware is asked
       for. */
    await setMicrophoneConsent(true);
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    voice.stream = stream;
    voice.recorder = new MediaRecorder(stream);
    const chunks = [];
    voice.recorder.ondataavailable = (event) => chunks.push(event.data);
    voice.recorder.onstop = async () => {
      const blob = new Blob(chunks, { type: "audio/webm" });
      const text = await transcribe(blob);
      if (text && input) {
        input.value = `${input.value}${input.value ? " " : ""}${text}`;
        input.focus();
        refreshSendButton();
      }
    };
    voice.recorder.start();
    state.listening = true;
    button?.classList.add("active");
    button?.setAttribute("aria-pressed", "true");
    toast("Listening.");
  } catch (err) {
    toast(hardwareRefusal(err, "microphone"), true);
  }
}

function stopListening() {
  try {
    voice.recorder?.stop();
    voice.stream?.getTracks().forEach((track) => track.stop());
  } catch (err) {
    console.warn("the microphone did not close cleanly", err);
  }
  state.listening = false;
  $("#chat-mic-btn")?.classList.remove("active");
  /* The microphone is closed, so the shell stops letting the webview open
     it. */
  setMicrophoneConsent(false);
}

async function transcribe(blob) {
  const form = new FormData();
  form.append("audio", blob, "clip.webm");
  try {
    const data = await api("/api/voice/transcribe", { method: "POST", body: form });
    return data.text || "";
  } catch (err) {
    toast(err.message || "the audio could not be transcribed.", true);
    return "";
  }
}

/* ------------------------------------------------------------
   The tools
   ------------------------------------------------------------ */

async function refreshMcpServers() {
  try {
    const data = await api("/api/mcp/servers");
    const servers = data.servers || [];
    /* The screen is redrawn only when the list really changed, so the
       poll does not redraw the screen under the person's hands. */
    if (JSON.stringify(servers) !== JSON.stringify(state.mcp.servers)) {
      state.mcp.servers = servers;
      redrawCurrentView();
    }
  } catch (err) {
    console.warn("mcp failed", err);
    state.mcp.servers = [];
  }
}

async function refreshMcpPermissions() {
  try {
    const data = await api("/api/mcp/permissions");
    state.mcp.permissions = data.permissions || [];
    state.mcp.networkPolicies = data.network_policies || [];
  } catch (err) {
    state.mcp.permissions = [];
    state.mcp.networkPolicies = [];
  }
}

async function openMcpManager() {
  await refreshMcpServers();
  await refreshMcpPermissions();

  const rows = state.mcp.servers.length
    ? state.mcp.servers.map(mcpServerRow).join("")
    : "";
  const table = state.mcp.servers.length
    ? `<table class="mcp-table">
        <thead><tr><th class="col-name">Name</th><th class="col-type">Type</th><th class="col-status">Status</th><th class="col-action"><span class="sr-only">Action</span></th></tr></thead>
        <tbody>${rows}</tbody>
      </table>`
    : `<div class="panel"><p class="section-note">No MCP servers are configured yet. Add one with the panel on the right. Every new server starts with no shell, no file writes and no network grants.</p></div>`;

  $("#view-mcp").innerHTML = `<div class="mcp-layout">
      <div class="mcp-main">
        <div class="mcp-head">
          <div><h2>Tools &amp; MCP</h2><p class="section-note">Only servers reported by the supervisor appear here.</p></div>
          <button class="connect-btn primary" id="mcp-add-top">Add server</button>
        </div>
        ${table}
      </div>
      <aside class="mcp-sheet" id="mcp-sheet" aria-label="Add MCP server">${mcpSheetHtml()}</aside>
    </div>`;

  wireMcpSheet();
}

function mcpServerRow(server) {
  const stateName = server.state || "idle";
  const detail = server.state_detail || server.problem || "";
  const reason = server.state_reason || "";
  const typeLabel = server.transport === "stdio" ? "Local process" : "Remote (URL)";

  let statusText;
  if (stateName === "connected") statusText = "Connected";
  else if (stateName === "starting") statusText = "Starting";
  else if (stateName === "needs_sign_in") statusText = "Needs sign-in";
  else if (stateName === "failed") statusText = "Could not reach the server";
  else statusText = "Not started";

  const dotClass =
    { connected: "ok", starting: "warn", needs_sign_in: "warn", failed: "bad" }[stateName] ||
    "idle";

  let actions;
  if (stateName === "connected") {
    actions = `<button class="connect-btn" data-mcp-toggle="${escapeHtml(server.id)}">Disable</button>
      <button class="connect-btn" data-mcp-details="${escapeHtml(server.id)}">Details</button>`;
  } else if (stateName === "needs_sign_in") {
    actions = `<button class="connect-btn primary" data-mcp-signin="${escapeHtml(server.id)}">Sign in</button>
      <button class="connect-btn" data-mcp-details="${escapeHtml(server.id)}">Details</button>`;
  } else if (stateName === "failed") {
    actions = `<button class="connect-btn" data-mcp-retry="${escapeHtml(server.id)}">Retry</button>
      <button class="connect-btn" data-mcp-details="${escapeHtml(server.id)}">Details</button>`;
  } else if (stateName === "starting") {
    actions = `<span class="section-note">Starting</span>`;
  } else {
    actions = `<button class="connect-btn" data-mcp-toggle="${escapeHtml(server.id)}">${
      server.enabled ? "Start" : "Enable"
    }</button>`;
  }

  const needsAddress = reason === "this address is on a private network";
  const networkLine =
    server.transport === "stdio"
      ? "No network access"
      : server.allowed_host
        ? `Only ${escapeHtml(server.allowed_host)}`
        : "No network access";
  const privateLabel = server.private_network_allowed
    ? `<span class="v-badge warn">Private network allowed</span>`
    : "";

  const permissionBoxes = (state.mcp.permissions || [])
    .map(
      (p) => `<label class="mcp-check">
        <input type="checkbox" data-mcp-permission-for="${escapeHtml(server.id)}"
          value="${escapeHtml(p.id)}" ${(server.permissions || []).includes(p.id) ? "checked" : ""} />
        <span>${escapeHtml(p.label)}</span>
      </label>`,
    )
    .join("");

  return `<tr data-mcp-row="${escapeHtml(server.id)}">
      <td class="mcp-name" title="${escapeHtml(server.name)}"><span>${escapeHtml(server.name)}</span></td>
      <td class="mcp-type" title="${escapeHtml(typeLabel)}"><span>${escapeHtml(typeLabel)}</span></td>
      <td class="mcp-status"><span class="status-dot ${dotClass}"></span><span class="mcp-status-text">${escapeHtml(statusText)}</span></td>
      <td class="mcp-action">${actions}</td>
    </tr>
    <tr class="mcp-detail" data-mcp-detail-for="${escapeHtml(server.id)}" hidden>
      <td colspan="4">
        <div class="mcp-detail-body">
          <div class="mcp-detail-line"><strong>Status</strong><span>${escapeHtml(statusText)}</span></div>
          <div class="mcp-detail-line"><strong>Reason</strong><span>${escapeHtml(detail || "The supervisor did not say why.")}</span></div>
          <div class="mcp-detail-line"><strong>Type</strong><span>${escapeHtml(typeLabel)}</span></div>
          <div class="mcp-detail-line"><strong>Network</strong><span>${networkLine}</span> ${privateLabel}</div>
          ${server.url ? `<div class="mcp-detail-line"><strong>URL</strong><span>${escapeHtml(server.url)}</span></div>` : ""}
          ${
            server.command
              ? `<div class="mcp-detail-line"><strong>Command</strong><span>${escapeHtml(server.command.command)}</span></div>`
              : ""
          }
          ${
            server.transport === "stdio"
              ? ""
              : `<div class="mcp-detail-section">
                  <div class="mcp-detail-section-head">Sign-in</div>
                  <div class="mcp-detail-line"><span>${
                    server.has_token
                      ? `An access token is stored (${escapeHtml(server.token_hint || "")}).`
                      : "No access token is stored."
                  }</span></div>
                  <div class="mcp-token-row">
                    <input type="password" placeholder="Paste an access token" autocomplete="off"
                      data-mcp-token-for="${escapeHtml(server.id)}" />
                    <button class="connect-btn" data-mcp-save-token="${escapeHtml(server.id)}">Save token</button>
                  </div>
                  <p class="section-note">The token is stored in the protected vault on this device. It is never written to the server list, a chat or a project file.</p>
                  <p class="section-note">Use <strong>Sign in</strong> to let the server ask for the token itself. Pasting one by hand is the way out when the server does not offer a sign-in.</p>
                </div>`
          }
          <div class="mcp-detail-section">
            <div class="mcp-detail-section-head">Permissions</div>
            <div class="mcp-permissions">${permissionBoxes || '<span class="section-note">No permissions are known.</span>'}</div>
            <p class="section-note">These are what the server asks for. They are checked against each tool call, and the approval gate asks before one is used. A local server is not put in a sandbox: its process runs with your account.</p>
          </div>
          <div class="mcp-detail-actions">
            ${
              needsAddress
                ? `<button class="connect-btn" data-mcp-allow-address="${escapeHtml(server.id)}">Allow this address</button>`
                : ""
            }
            <button class="connect-btn danger" data-mcp-remove="${escapeHtml(server.id)}">Remove</button>
          </div>
        </div>
      </td>
    </tr>`;
}

function mcpSheetHtml() {
  return `<div class="mcp-sheet-inner">
      <div class="mcp-sheet-title"><h3>Add MCP server</h3></div>
      <div class="mcp-sheet-body">
        <label class="mcp-label" for="mcp-name">Name</label>
        <input id="mcp-name" type="text" placeholder="e.g. files" />

        <span class="mcp-label">Type</span>
        <div class="segmented" id="mcp-type" role="radiogroup" aria-label="Server type">
          <button type="button" class="seg active" data-mcp-type="remote" role="radio" aria-checked="true">Remote (URL)</button>
          <button type="button" class="seg" data-mcp-type="local" role="radio" aria-checked="false">Local process</button>
        </div>

        <div id="mcp-remote-fields">
          <label class="mcp-label" for="mcp-url">Server URL</label>
          <input id="mcp-url" type="text" placeholder="https://example.com/mcp" />
          <p class="section-note mcp-hint">If this server needs a sign-in, open the section below before adding it.</p>
          <details class="mcp-collapse" id="mcp-oauth">
            <summary>OAuth on this device<span class="chev">+</span></summary>
            <div class="mcp-collapse-body">
              <label class="mcp-label" for="mcp-token">Access token</label>
              <input id="mcp-token" type="password" placeholder="Paste the token" autocomplete="off" />
              <p class="section-note">A pasted token is stored in the protected vault on this device and sent with every request. It is never written to the server list, a chat or a project file.</p>
              <p class="section-note">The browser sign-in flow, with client registration and token refresh, is not built yet. It belongs to WP-C.</p>
            </div>
          </details>
        </div>

        <div id="mcp-local-fields" hidden>
          <label class="mcp-label" for="mcp-command">Command</label>
          <input id="mcp-command" type="text" placeholder="npx -y @modelcontextprotocol/server-filesystem" />
          <p class="section-note">The command and its arguments are kept exactly as you write them here.</p>
        </div>
      </div>
      <div class="mcp-sheet-footer">
        <button class="connect-btn" id="mcp-test">Test connection</button>
        <button class="connect-btn" id="mcp-cancel">Cancel</button>
        <button class="connect-btn primary" id="mcp-add" title="Add this server" aria-label="Add this server">Add server</button>
      </div>
      <p class="section-note mcp-sheet-note" id="mcp-note"></p>
    </div>`;
}

function wireMcpSheet() {
  const typeGroup = $("#mcp-type");
  const remoteFields = $("#mcp-remote-fields");
  const localFields = $("#mcp-local-fields");
  const url = $("#mcp-url");

  /* Cancel clears the sheet. While the sheet is empty there is nothing
     to clear, so the button is disabled and says why: a button that
     does nothing is a small lie. */
  const refreshCancel = () => {
    const button = $("#mcp-cancel");
    if (!button) return;
    const empty = !(
      ($("#mcp-name")?.value || "").trim() ||
      ($("#mcp-url")?.value || "").trim() ||
      ($("#mcp-command")?.value || "").trim() ||
      ($("#mcp-token")?.value || "").trim()
    );
    button.disabled = empty;
    button.title = empty ? "There is nothing to cancel." : "Clear the sheet";
  };
  ["#mcp-name", "#mcp-url", "#mcp-command", "#mcp-token"].forEach((selector) => {
    $(selector)?.addEventListener("input", refreshCancel);
  });
  refreshCancel();

  const setType = (kind) => {
    $$("[data-mcp-type]", typeGroup).forEach((button) => {
      const active = button.dataset.mcpType === kind;
      button.classList.toggle("active", active);
      button.setAttribute("aria-checked", active ? "true" : "false");
    });
    const local = kind === "local";
    remoteFields.hidden = local;
    localFields.hidden = !local;
  };
  $$("[data-mcp-type]", typeGroup).forEach((button) => {
    button.addEventListener("click", () => setType(button.dataset.mcpType));
  });
  setType("remote");

  const sheetBody = () => {
    const local = !remoteFields.hidden ? false : true;
    const name = $("#mcp-name").value.trim();
    const parts = ($("#mcp-command")?.value || "")
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    return {
      name,
      local,
      transport: local ? "stdio" : "http",
      command: local ? parts[0] || "" : "",
      args: local ? parts.slice(1) : [],
      url: local ? "" : url.value.trim(),
      enabled: true,
    };
  };

  $("#mcp-test")?.addEventListener("click", async () => {
    const note = $("#mcp-note");
    const button = $("#mcp-test");
    button.disabled = true;
    if (note) {
      note.textContent = "Testing…";
      note.classList.remove("problem");
    }
    try {
      const result = await api("/api/mcp/servers/test", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(sheetBody()),
      });
      const report = result.report || {};
      if (note) {
        if (report.ok) {
          note.textContent = "The server answered.";
        } else if (report.state === "needs_sign_in") {
          note.textContent = "This server needs a sign-in. Paste an access token above, then test again.";
          const oauth = $("#mcp-oauth");
          if (oauth) oauth.open = true;
        } else {
          note.textContent = `${report.state_label || "The server did not answer"}: ${
            report.reason || "no reason given"
          }`;
          note.classList.add("problem");
        }
      }
    } catch (err) {
      if (note) {
        note.textContent = err.message || "The test could not be run.";
        note.classList.add("problem");
      }
    } finally {
      button.disabled = false;
    }
  });

  $("#mcp-cancel")?.addEventListener("click", () => {
    $("#mcp-name").value = "";
    url.value = "";
    $("#mcp-command").value = "";
    $("#mcp-token").value = "";
    const note = $("#mcp-note");
    if (note) {
      note.textContent = "";
      note.classList.remove("problem");
    }
    /* The sheet is empty again, so there is nothing to cancel. */
    refreshCancel();
  });

  $("#mcp-add-top")?.addEventListener("click", () => $("#mcp-name")?.focus());

  $("#mcp-add")?.addEventListener("click", async () => {
    const note = $("#mcp-note");
    const body = sheetBody();
    if (!body.name) {
      if (note) {
        note.textContent = "Give the server a name.";
        note.classList.add("problem");
      }
      return;
    }
    try {
      const token = $("#mcp-token")?.value.trim();
      const result = await api("/api/mcp/servers", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      if (token) {
        await api("/api/mcp/servers/credentials", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id: result.id, access_token: token }),
        });
      }
      toast(result.message || "The server was added.");
      $("#mcp-cancel")?.click();
      await openMcpManager();
    } catch (err) {
      if (note) {
        note.textContent = err.message;
        note.classList.add("problem");
      }
      toast(err.message, true);
    }
  });

  $$("[data-mcp-details]").forEach((button) => {
    button.addEventListener("click", () => {
      const row = document.querySelector(
        `[data-mcp-detail-for="${CSS.escape(button.dataset.mcpDetails)}"]`,
      );
      if (row) row.hidden = !row.hidden;
    });
  });

  $$("[data-mcp-signin]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.mcpSignin;
      button.disabled = true;
      try {
        const result = await api(`/api/mcp/servers/${encodeURIComponent(id)}/oauth/start`, {
          method: "POST",
        });
        if (result.authorization_url) {
          window.open(result.authorization_url, "_blank", "noopener");
          toast("Finish the sign-in in your browser, then come back here.");
        } else {
          toast(result.message || "The sign-in could not be started.", true);
        }
      } catch (err) {
        toast(err.message || "The sign-in could not be started.", true);
      } finally {
        button.disabled = false;
      }
    });
  });

  $$("[data-mcp-save-token]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.mcpSaveToken;
      const field = document.querySelector(`[data-mcp-token-for="${CSS.escape(id)}"]`);
      const token = field?.value.trim() || "";
      if (!token) {
        toast("Paste an access token first.", true);
        return;
      }
      button.disabled = true;
      try {
        const result = await api("/api/mcp/servers/credentials", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, access_token: token }),
        });
        toast(result.message || "The token is stored in the vault.");
        if (field) field.value = "";
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
      } finally {
        button.disabled = false;
      }
    });
  });

  $$("[data-mcp-allow-address]").forEach((button) => {
    button.addEventListener("click", async () => {
      button.disabled = true;
      try {
        const result = await api("/api/mcp/servers/allow-address", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id: button.dataset.mcpAllowAddress }),
        });
        toast(result.message || "The address is allowed.");
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
        button.disabled = false;
      }
    });
  });

  $$("[data-mcp-permission-for]").forEach((box) => {
    box.addEventListener("change", async () => {
      const id = box.dataset.mcpPermissionFor;
      const wanted = $$(`[data-mcp-permission-for="${CSS.escape(id)}"]:checked`).map(
        (element) => element.value,
      );
      try {
        await api("/api/mcp/servers/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, permissions: wanted }),
        });
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
      }
    });
  });

  $$("[data-mcp-retry]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.mcpRetry;
      button.disabled = true;
      try {
        await api("/api/mcp/servers/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, enabled: true }),
        });
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
        button.disabled = false;
      }
    });
  });

  $$("[data-mcp-toggle]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.mcpToggle;
      const server = state.mcp.servers.find((s) => s.id === id);
      if (!server) return;
      try {
        await api("/api/mcp/servers/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, enabled: !server.enabled }),
        });
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
      }
    });
  });

  $$("[data-mcp-remove]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.mcpRemove;
      const server = state.mcp.servers.find((s) => s.id === id);
      if (!server) return;
      if (!confirm(`Remove "${server.name}"? The server will be stopped and deleted from your profile.`)) {
        return;
      }
      try {
        await api("/api/mcp/servers/remove", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id }),
        });
        await api("/api/mcp/servers/credentials/remove", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id }),
        }).catch(() => {});
        toast("The server was removed.");
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
      }
    });
  });
}

/* ------------------------------------------------------------
   Boot
   ------------------------------------------------------------ */

async function boot() {
  clearChatLog();
  /* The composer starts empty, so the Run task button starts disabled. */
  refreshSendButton();
  await checkProfile();
  await refreshSettings();
  connectEvents();
  /* The face is built once its panel has a box. */
  requestAnimationFrame(ensureAvatar);
  refreshStatus();
  refreshProviders();
  refreshModels();
  refreshSessions();
  refreshMcpServers();
  refreshApprovals();
  showView("dashboard");
  setInterval(refreshStatus, 8000);
  setInterval(refreshApprovals, 5000);
  setInterval(refreshSessions, 30000);
  setInterval(refreshMcpServers, 15000);
}

boot();

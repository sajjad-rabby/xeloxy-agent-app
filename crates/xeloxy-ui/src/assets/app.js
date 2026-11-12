/* ============================================================
   XELOXY interface engine
   - nano-cube 3D avatar (WebGL) with a 2D canvas fallback
   - FFT-style waveforms (agent card + speech bubble)
   - rotating globe, CPU/RAM meter
   - provider directory, voice picker, migration wizard
   - live telemetry over SSE
   ============================================================ */

import { createNanoCubeAvatar, createFallbackAvatar } from "/assets/avatar/nanocube.js";

"use strict";

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));

/* roundRect fallback for older canvases */
if (!CanvasRenderingContext2D.prototype.roundRect) {
  CanvasRenderingContext2D.prototype.roundRect = function (x, y, w, h, r) {
    const radius = Math.min(r, w / 2, h / 2);
    this.moveTo(x + radius, y);
    this.arcTo(x + w, y, x + w, y + h, radius);
    this.arcTo(x + w, y + h, x, y + h, radius);
    this.arcTo(x, y + h, x, y, radius);
    this.arcTo(x, y, x + w, y, radius);
    this.closePath();
    return this;
  };
}

const state = {
  status: null,
  hal: null,
  providers: [],
  models: [],
  /* The models a manual selection can offer, and the one in force. */
  modelOptions: [],
  selectedModel: null,
  selectedEffort: null,
  routingMode: "auto_route",
  /* The conversations, the folders they can be bound to, and the one in
     front of the user. */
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
  /* The model that actually answered the last message, as the engine
     reported it. It is kept apart from the chosen model so the two can be
     compared instead of assumed to be the same. */
  lastUsedModel: null,
  lastUsedEngine: null,
  /* The screen the rail is showing. */
  view: "chat",
  /* The engine the person chose for this task, and the project the
     conversation is bound to. */
  engineChoice: "auto",
  activeProject: null,
  /* The requests that are waiting for a person. */
  approvals: [],
};

/* ------------------------------------------------------------
   Toasts
   ------------------------------------------------------------ */

function toast(message, isError = false) {
  const el = document.createElement("div");
  el.className = "toast" + (isError ? " error" : "");
  el.textContent = message;
  $("#toasts").appendChild(el);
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

async function refreshStatus() {
  try {
    state.status = await api("/api/status");
    renderStatus();
  } catch (err) {
    console.warn("status failed", err);
  }
}

async function refreshHal() {
  try {
    state.hal = await api("/api/hal");
    renderHal();
  } catch (err) {
    console.warn("hal failed", err);
  }
}

async function refreshProviders() {
  try {
    const data = await api("/api/providers");
    state.providers = data.providers || [];
    state.models = data.models || [];
    renderModelChip();
  } catch (err) {
    console.warn("providers failed", err);
  }
}

/* The models that can be chosen by hand: only the ones whose provider is
   connected, because choosing anything else would fail on the first
   message. */
async function refreshModels() {
  try {
    const data = await api("/api/models");
    state.modelOptions = data.models || [];
    state.selectedModel = data.selected || null;
    state.routingMode = data.routing_mode || "auto_route";
    state.selectedEffort = data.effort || null;
    renderModelSelect();
    renderModelChip();
  } catch (err) {
    console.warn("models failed", err);
  }
}

/* Save the manual model choice. The server keeps it, so the dock and the
   conversation panel always use the same model. */
async function selectModel(modelId, effort) {
  try {
    const data = await api("/api/models/select", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        model: modelId || null,
        effort: effort === undefined ? state.selectedEffort : effort || null,
      }),
    });
    state.selectedModel = data.selected || null;
    state.routingMode = data.routing_mode || "auto_route";
    state.selectedEffort = data.effort || null;
    renderModelSelect();
    renderModelChip();
  } catch (err) {
    toast(err.message || "the model choice could not be saved", true);
    renderModelSelect();
  }
}

async function refreshVoices() {
  try {
    const data = await api("/api/voices");
    state.voices = data.voices || [];
    state.selection = data.selection || null;
    renderVoiceLabel();
  } catch (err) {
    console.warn("voices failed", err);
  }
}

async function refreshUsage() {
  try {
    const data = await api("/api/usage");
    state.usage = data;
    const breakers = await api("/api/breakers");
    state.breakers = breakers.open || [];
    renderUsageLabel();
  } catch (err) {
    console.warn("usage failed", err);
  }
}

/* ------------------------------------------------------------
   Rendering
   ------------------------------------------------------------ */

/* The name of the engine that is really running.

   The choice says which engine was asked for; the binary says which one
   answered. When the choice is Auto, the binary is the honest answer. */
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
  return "Agent Engine";
}

/* The project a conversation belongs to. The name is the folder's own
   name, so it is never invented. */
function projectName(workspace) {
  if (!workspace) return "";
  const parts = String(workspace).replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || String(workspace);
}

/* The project the conversation is bound to right now. */
function currentProjectName() {
  const workspace =
    state.session?.workspace || state.activeProject || state.workspaces[0] || "";
  return projectName(workspace) || "No project";
}

function renderStatus() {
  const s = state.status;
  if (!s) return;

  const dot = $("#engine-dot");
  const engine = s.engine || {};
  // The engine reports the readiness ladder, not a single on/off flag.
  // These are the exact states the backend can send; anything else is
  // shown as unknown rather than guessed at.
  const engineState = engine.state || "stopped";
  const online = engineState === "model_ready";
  /* The dot is paired with the label beside it, so the colour only says
     "look at the words" and never carries the meaning on its own. */
  const broken = engineState === "failed" || engineState === "stopped";
  dot.classList.toggle("off", broken);
  dot.classList.toggle("warn", !online && !broken);

  const labels = {
    model_ready: "Ready",
    api_authenticated: "API authenticated",
    http_reachable: "Server reachable",
    process_started: "Starting…",
    degraded: "Degraded (restarting)",
    failed: "Engine failed",
    stopped: "Stopped",
  };
  const label = labels[engineState] || "Unknown";

  const stateEl = $("#engine-state");
  if (stateEl) {
    stateEl.textContent = label;
    // The reason belongs next to the claim, not hidden in a log.
    const detail = engine.detail || engine.label || "";
    stateEl.title = detail;
    stateEl.parentElement.title = detail;
  }

  const pillLabel = $("#engine-pill-label");
  if (pillLabel) {
    /* The chip names the engine that is actually running and where it sits
       on the readiness ladder. The engine's own label is used when it has
       one, because that is the engine speaking about itself. */
    pillLabel.textContent = `${engineName(s)} · ${engine.label || label}`;
  }

  const pill = $("#engine-pill");
  if (pill) {
    const detail = engine.detail || engine.label || "";
    pill.title = detail
      ? `XELOXY Agent Engine — ${label}: ${detail}`
      : `XELOXY Agent Engine — ${label}`;
  }

  /* The chip under the avatar names the model that is in use, because
     that is the fact a person checks before trusting an answer. */
  const modelChip = $("#model-chip");
  if (modelChip) {
    const active = engine.active_model || "";
    const known = state.modelOptions.find((m) => m.id === active);
    /* The provider prefix is cut because the model id already says it, and
       the chip is short. The whole id stays in the tooltip. */
    const short = active.includes("/") ? active.split("/").slice(1).join("/") : active;
    modelChip.textContent =
      (known ? known.display_name : short) ||
      (s.providers_connected > 0 ? "Auto-routing" : "No provider connected");
    modelChip.title = active
      ? `The model in use: ${active}`
      : `${s.providers_connected} of ${s.providers_total} providers connected`;
  }

  /* The summary line says what is actually true. It never claims that
     everything is online when the app cannot answer yet. */
  const app = s.app || {};
  const summary = $("#system-status-text");
  if (summary) {
    if (app.ready) {
      summary.textContent = "Ready to answer";
      summary.title = "";
    } else {
      summary.textContent = app.label || `The engine is ${label.toLowerCase()}`;
      summary.title = app.reason || "";
    }
  }
  const summaryRow = $("#system-status-row");
  if (summaryRow) {
    summaryRow.classList.toggle("ok", Boolean(app.ready));
    summaryRow.classList.toggle("bad", app.state === "engine_failed");
    summaryRow.classList.toggle("warn", !app.ready && app.state !== "engine_failed");
  }

  renderStatusDetails();
  renderStatusBar();
  renderEngineSelect();
}

/* The details behind the one status chip.

   The model the user chose and the model that actually answered are two
   different facts. When they differ, the difference is written down
   instead of being smoothed over. */
function renderStatusDetails() {
  const chosen = $("#status-model-chosen");
  if (chosen) {
    if (state.selectedModel) {
      const model = state.modelOptions.find((m) => m.id === state.selectedModel);
      chosen.textContent = model ? model.display_name : state.selectedModel;
    } else {
      chosen.textContent = "Auto (the engine chooses)";
    }
  }

  const used = $("#status-model-used");
  if (used) {
    if (state.lastUsedModel) {
      used.textContent = state.lastUsedModel;
      /* A mismatch is worth saying out loud: the person asked for one
         model and the engine answered with another. */
      const mismatch =
        state.selectedModel &&
        state.lastUsedModel !== state.selectedModel &&
        !state.lastUsedModel.endsWith(state.selectedModel);
      used.parentElement.classList.toggle("warn", mismatch);
      used.parentElement.title = mismatch
        ? `The engine answered with ${state.lastUsedModel}, not the model that was chosen.`
        : "";
    } else {
      used.textContent = "No reply yet";
      used.parentElement.classList.remove("warn");
      used.parentElement.title = "";
    }
  }
}

/* The bottom bar says where the app is and what it is connected to. */
function renderStatusBar() {
  const s = state.status;
  const provider = $("#statusbar-provider");
  if (provider) {
    if (!s) {
      provider.textContent = "Checking the provider…";
    } else {
      const connected = s.providers_connected || 0;
      provider.textContent = connected
        ? "Provider connected"
        : "No provider connected";
      provider.title = `${connected} of ${s.providers_total || 0} providers connected · routing ${
        s.routing_mode === "manual" ? "manual" : "auto"
      }`;
    }
  }

  const profile = $("#statusbar-profile");
  if (profile) {
    const workspace =
      state.session?.workspace || state.activeProject || state.workspaces[0] || "";
    profile.textContent = workspace ? `Profile ${workspace}` : "Profile this machine";
    profile.title = workspace;
  }
}

function renderHal() {
  const h = state.hal;
  if (!h) return;
  const profile = h.profile || h;
  const gpu = profile.primary_gpu;
  const backend = (profile.backend || "cpu").toUpperCase();
  const badge = $("#gpu-badge");
  if (!badge) return;

  /* The badge names the adapter and the backend that was actually observed
     running, not the one that was merely selected. */
  const exercised = h.exercised_backend || profile.backend_report?.exercised_backend;
  const exercisedName = exercised?.backend;
  const suffix = exercisedName ? ` · ${exercisedName}` : "";
  badge.textContent = gpu
    ? `${gpu.name} [${backend}]${suffix}`
    : `CPU only [${backend}]${suffix}`;
  badge.title = exercised?.evidence || "No backend was observed running a model.";
}

function renderModelChip() {
  const connected = state.providers.filter((p) => p.connected);
  const label = $("#model-selector-label");
  if (label) {
    if (state.selectedModel) {
      /* A model was chosen by hand: say which one, so the status details
         agree with the composer. */
      const chosen = state.modelOptions.find((m) => m.id === state.selectedModel);
      label.textContent = chosen ? chosen.display_name : state.selectedModel;
    } else if (connected.length === 0) {
      label.textContent = "Any LLM via API";
    } else if (connected.length === 1) {
      label.textContent = connected[0].definition.name;
    } else {
      label.textContent = `Auto-Route (${connected.length} connected)`;
    }
  }
  renderStatus();
}

/* The short name of a provider, so the composer can say where a model
   runs without repeating the whole name. */
function providerShort(name) {
  const words = String(name || "").trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "";
  return words.length > 1 ? words[words.length - 1] : words[0];
}

/* The model picker in the conversation panel.
   The models are grouped by provider, because a model name alone does not
   say where it runs. */
function renderModelSelect() {
  const select = $("#chat-model");
  if (!select) return;

  select.innerHTML = "";

  if (state.modelOptions.length === 0) {
    /* Nothing to choose yet. The picker says so and opens the provider
       directory, because that is where a model comes from. */
    const empty = document.createElement("option");
    empty.value = "auto";
    empty.textContent = "No provider connected";
    select.appendChild(empty);
    select.value = "auto";
    select.disabled = true;
    select.title = "Connect a provider to choose a model";
    return;
  }

  const auto = document.createElement("option");
  auto.value = "auto";
  auto.textContent = "Auto (best model)";
  select.appendChild(auto);

  const groups = new Map();
  for (const model of state.modelOptions) {
    const key = model.provider_name || model.provider_id;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(model);
  }

  for (const [provider, models] of groups) {
    const group = document.createElement("optgroup");
    group.label = provider;
    for (const model of models) {
      const option = document.createElement("option");
      option.value = model.id;
      /* The closed picker shows where the model runs, because that is the
         part a model name does not carry. */
      option.textContent = `${providerShort(provider)} · ${model.display_name || model.model}`;
      group.appendChild(option);
    }
    select.appendChild(group);
  }

  select.value = state.selectedModel || "auto";
  if (select.value !== (state.selectedModel || "auto")) {
    /* The saved model is gone (its provider was disconnected). Fall back
       to automatic routing rather than showing a choice that cannot work. */
    select.value = "auto";
  }
  select.disabled = false;
  select.title = "Choose the model for this conversation";

  renderEffortSelect();
}

/* The effort control only appears for a model that has one.
   The levels are the provider's own, so the vocabulary matches what the
   model actually accepts. */
function renderEffortSelect() {
  const field = $("#chat-effort-field");
  const select = $("#chat-effort");
  if (!field || !select) return;

  const model = state.modelOptions.find((m) => m.id === state.selectedModel);
  const levels = (model && model.effort_levels) || [];

  if (levels.length === 0) {
    field.hidden = true;
    return;
  }

  field.hidden = false;
  select.innerHTML = "";
  const automatic = document.createElement("option");
  automatic.value = "";
  automatic.textContent = "Default";
  select.appendChild(automatic);
  for (const level of levels) {
    const option = document.createElement("option");
    option.value = level;
    option.textContent = level.charAt(0).toUpperCase() + level.slice(1);
    select.appendChild(option);
  }
  select.value = state.selectedEffort || "";
  if (select.value !== (state.selectedEffort || "")) {
    /* The saved level is not one this model accepts. */
    select.value = "";
  }
  select.title = "Reasoning effort";
}

/* The engine picker in the composer. It shows the choice that is saved on
   this machine, so the person can see which engine will answer. */
function renderEngineSelect() {
  const select = $("#chat-engine");
  if (!select) return;
  const choice = (state.status?.engine_choice || state.engineChoice || "auto").toLowerCase();
  /* The API and the config file spell the choice the same way, and an
     older profile may still carry the other spelling. */
  state.engineChoice = choice === "open_code" ? "opencode" : choice;

  const options = [
    ["auto", "Auto"],
    ["opencode", "OpenCode"],
    ["rig", "Rig (experimental)"],
  ];
  select.innerHTML = "";
  for (const [value, label] of options) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = label;
    select.appendChild(option);
  }
  select.value = options.some(([value]) => value === state.engineChoice)
    ? state.engineChoice
    : "auto";
  select.title = "Choose the engine that runs this task";
}

/* ------------------------- conversations ------------------------- */

/* The conversations and the folders they can be bound to. */
async function refreshSessions() {
  try {
    const data = await api("/api/sessions");
    state.sessions = data.sessions || [];
    state.workspaces = data.workspaces || [];
    renderRailSessions();
    /* The project a conversation belongs to is only known once the store
       has answered, so the crumb and the status bar wait for it. */
    renderCrumb();
    renderStatusBar();
  } catch (err) {
    console.warn("sessions failed", err);
  }
}

/* The header says which conversation is open and where it works. */
function renderSessionHeader() {
  const title = $("#chat-title-text");
  const subtitle = $("#chat-subtitle");
  const session = state.session;

  if (title) title.textContent = session ? session.title : "Conversation";
  if (subtitle) {
    subtitle.textContent = session
      ? session.workspace
      : "XELOXY Agent";
    subtitle.title = session ? session.workspace : "";
  }
}

/* Start a new conversation.

   The workspace is chosen here, the way a coding agent is bound to the
   project it works on. The model and the effort can be set for this
   conversation alone, without changing the default for the app. */
function openNewChatModal() {
  const workspaces = state.workspaces.length
    ? state.workspaces
    : [state.workspaces[0] || ""];

  const workspaceOptions = workspaces
    .map(
      (path) =>
        `<option value="${escapeHtml(path)}">${escapeHtml(path)}</option>`,
    )
    .join("");

  const modelOptions = state.modelOptions.length
    ? `<option value="auto">Auto (best model)</option>` +
      state.modelOptions
        .map(
          (model) =>
            `<option value="${escapeHtml(model.id)}"${model.id === state.selectedModel ? " selected" : ""}>${escapeHtml(model.display_name || model.model)}</option>`,
        )
        .join("")
    : `<option value="auto">Auto (best model)</option>`;

  modal.open(
    "New conversation",
    `<div class="new-chat">
      <label class="new-chat-field">
        <span class="new-chat-label">Title</span>
        <input id="new-chat-title" class="new-chat-input" type="text" placeholder="What is this conversation about?" />
      </label>
      <label class="new-chat-field">
        <span class="new-chat-label">Workspace</span>
        <select id="new-chat-workspace" class="new-chat-select">${workspaceOptions}</select>
      </label>
      <label class="new-chat-field">
        <span class="new-chat-label">Another folder</span>
        <input id="new-chat-workspace-new" class="new-chat-input" type="text" placeholder="C:\\work\\my-project" />
      </label>
      <label class="new-chat-field">
        <span class="new-chat-label">Model</span>
        <select id="new-chat-model" class="new-chat-select">${modelOptions}</select>
      </label>
      <label class="new-chat-field" id="new-chat-effort-field" hidden>
        <span class="new-chat-label">Effort</span>
        <select id="new-chat-effort" class="new-chat-select"></select>
      </label>
      <div class="new-chat-actions">
        <button class="connect-btn" id="new-chat-cancel" type="button">Cancel</button>
        <button class="connect-btn primary" id="new-chat-create" type="button">Start conversation</button>
      </div>
    </div>`,
    { hideSearch: true },
  );

  const modelSelect = $("#new-chat-model");
  const effortField = $("#new-chat-effort-field");
  const effortSelect = $("#new-chat-effort");

  /* The effort control only appears for a model that has one. */
  const syncEffort = () => {
    const model = state.modelOptions.find((m) => m.id === modelSelect.value);
    const levels = (model && model.effort_levels) || [];
    effortField.hidden = levels.length === 0;
    effortSelect.innerHTML = "";
    const automatic = document.createElement("option");
    automatic.value = "";
    automatic.textContent = "Default";
    effortSelect.appendChild(automatic);
    for (const level of levels) {
      const option = document.createElement("option");
      option.value = level;
      option.textContent = level.charAt(0).toUpperCase() + level.slice(1);
      effortSelect.appendChild(option);
    }
  };
  modelSelect.addEventListener("change", syncEffort);
  syncEffort();

  $("#new-chat-cancel").addEventListener("click", () => modal.close());
  $("#new-chat-create").addEventListener("click", createSession);
  $("#new-chat-title").focus();
}

/* Create the conversation and put it in front of the user. */
async function createSession() {
  const title = $("#new-chat-title")?.value ?? "";
  const extra = $("#new-chat-workspace-new")?.value?.trim() ?? "";
  let workspace = $("#new-chat-workspace")?.value ?? "";

  /* A folder that was typed in is registered first, so it can be chosen
     from then on. */
  if (extra) {
    try {
      const data = await api("/api/workspaces", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ path: extra }),
      });
      workspace = data.path || extra;
    } catch (err) {
      toast(err.message || "that folder could not be added", true);
      return;
    }
  }

  if (!workspace) {
    toast("a conversation needs a workspace", true);
    return;
  }

  const model = $("#new-chat-model")?.value || "auto";
  const effort = $("#new-chat-effort")?.value || "";

  try {
    const data = await api("/api/sessions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title,
        workspace,
        model: model === "auto" ? null : model,
        effort: effort || null,
      }),
    });
    state.session = data.session;
    await refreshSessions();
    renderSessionHeader();
    clearChatLog();
    modal.close();
    openChat();
  } catch (err) {
    toast(err.message || "the conversation could not be started", true);
  }
}

/* Empty the transcript, so a new conversation starts clean. */
function clearChatLog() {
  if (!chatLog) return;
  chatLog.innerHTML = "";
  setChatEmpty(true);
}

/* The empty state and the conversation are two shapes of the same screen.
   The avatar stage only comes back when there is something to read, so a
   new conversation is not crowded by a face that has nothing to say. */
function setChatEmpty(empty) {
  const view = $("#view-chat");
  if (!view) return;
  view.classList.toggle("is-empty", !!empty);
  const project = $("#empty-project-name");
  if (project) project.textContent = currentProjectName();
  /* The canvas has to be told that its box changed, or the drawing keeps
     the old size and the face is cropped. */
  window.dispatchEvent(new Event("resize"));
  /* The stage is on screen now, so the face can be built. */
  if (!empty) requestAnimationFrame(ensureAvatar);
}

/* Keep the transcript on disk, so the conversation survives a restart. */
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

/* Make sure there is a conversation to write into.

   The conversation is created when the first message is sent, not when
   the panel is opened, so opening the chat does not leave empty
   conversations behind. */
async function ensureSession() {
  if (state.session) return state.session;
  await refreshSessions();
  const workspace = state.workspaces[0];
  if (!workspace) return null;

  try {
    const data = await api("/api/sessions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title: "",
        workspace,
        model: state.selectedModel,
        effort: state.selectedEffort,
      }),
    });
    state.session = data.session;
    renderSessionHeader();
    return state.session;
  } catch (err) {
    console.warn("the conversation could not be started", err);
    return null;
  }
}

function renderVoiceLabel() {
  const label = $("#voice-selector-label");
  const sel = state.selection;
  if (sel && (sel.brain || sel.tts)) {
    const brain = sel.brain ? sel.brain.display_name : "no brain";
    const tts = sel.tts ? sel.tts.display_name : "no TTS";
    label.textContent = `Auto: ${brain} + ${tts}`.slice(0, 42);
  } else {
    label.textContent = "Auto-Best Voice LLM + TTS";
  }
}

function renderUsageLabel() {
  const label = $("#usage-selector-label");
  const summary = state.usage?.summary;
  if (!summary) {
    label.textContent = "Usage";
    return;
  }
  const spend = summary.estimated_spend_usd;
  const spendText = spend === null || spend === undefined ? "—" : `$${spend.toFixed(2)}`;
  label.textContent = `${summary.calls} calls · ${spendText}`;
}

function pushActivity(icon, cls, html) {
  const list = $("#activity");
  /* The first real event replaces the empty state. */
  $("#activity-empty")?.remove();
  const li = document.createElement("li");
  li.innerHTML = `<span class="act-ico ${cls}">${icon}</span><div>${html}<span class="act-time">just now</span></div>`;
  list.prepend(li);
  while (list.children.length > 8) list.lastChild.remove();
}

/* ------------------------------------------------------------
   Modal
   ------------------------------------------------------------ */

const modal = {
  open(title, bodyHtml, options = {}) {
    $("#modal-title").textContent = title;
    $("#modal-body").innerHTML = bodyHtml;
    /* Some dialogs have nothing to search for, so the box is hidden
       rather than left there doing nothing. */
    const search = $("#modal-search");
    search.hidden = Boolean(options.hideSearch);
    search.value = "";
    $("#modal-backdrop").hidden = false;
  },
  close() {
    $("#modal-backdrop").hidden = true;
    $("#modal-search").value = "";
  },
};

$("#modal-close").addEventListener("click", () => modal.close());
$("#modal-backdrop").addEventListener("click", (e) => {
  if (e.target === $("#modal-backdrop")) modal.close();
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") modal.close();
});

/* ------------------------- provider directory ------------------------- */

async function openProviderDirectory(filter = "") {
  await refreshProviders();
  await refreshModels();
  const needle = filter.trim().toLowerCase();
  const providers = state.providers.filter((p) => {
    if (!needle) return true;
    const hay = `${p.definition.name} ${p.definition.id} ${(p.definition.tags || []).join(" ")}`.toLowerCase();
    return hay.includes(needle);
  });

  const cards = providers
    .map((p) => {
      const d = p.definition;
      const tags = [
        d.local ? '<span class="p-tag local">local</span>' : "",
        d.voice_capable ? '<span class="p-tag voice">voice</span>' : "",
        ...(d.tags || [])
          /* A tag that the flags already say is not shown twice. */
          .filter((t) => !(d.local && t === "local") && !(d.voice_capable && t === "voice"))
          .slice(0, 2)
          .map((t) => `<span class="p-tag">${escapeHtml(t)}</span>`),
      ].join("");
      const btn = p.connected
        ? `<button class="connect-btn connected disconnect" data-id="${d.id}" data-action="disconnect">✓ Connected — click to disconnect</button>`
        : `<button class="connect-btn" data-id="${d.id}" data-action="connect">Connect</button>`;
      const key = p.masked_key ? `<div class="p-meta">key ${p.masked_key}</div>` : "";
      return `<div class="provider-card">
        <div class="p-name">${escapeHtml(d.name)}</div>
        <div class="p-meta">${escapeHtml(d.base_url)}</div>
        ${key}
        <div class="p-tags">${tags}</div>
        ${btn}
      </div>`;
    })
    .join("");

  modal.open(
    `Provider Directory — ${state.providers.length} providers`,
    `<p class="section-note">One-click connect for every provider. Keys are read from environment variables or entered on connect.</p>
     <div class="provider-grid">${cards}</div>`,
  );

  $$("#modal-body .connect-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.id;
      const action = btn.dataset.action;
      try {
        if (action === "connect") {
          await api("/api/providers/connect", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ id }),
          });
          toast(`Connected ${id}`);
        } else {
          await api("/api/providers/disconnect", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ id }),
          });
          toast(`Disconnected ${id}`);
        }
        openProviderDirectory($("#modal-search").value);
        refreshProviders();
        refreshModels();
      } catch (err) {
        toast(err.message, true);
      }
    });
  });
}

$("#model-selector").addEventListener("click", () => openProviderDirectory());

/* ------------------------- model picker ------------------------- */

$("#chat-model")?.addEventListener("change", (event) => {
  const value = event.target.value;
  /* A new model has its own levels, so the old effort does not carry over. */
  selectModel(value === "auto" ? null : value, null);
});

$("#chat-effort")?.addEventListener("change", (event) => {
  selectModel(state.selectedModel, event.target.value || null);
});

/* The engine picker in the composer. The choice is saved on the machine,
   so the next task starts with the same engine. */
$("#chat-engine")?.addEventListener("change", async (event) => {
  const engine = event.target.value;
  try {
    await api("/api/engine/select", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ engine }),
    });
    state.engineChoice = engine;
    await refreshStatus();
    renderStatus();
    renderStatusBar();
  } catch (err) {
    toast(err.message || "the engine could not be changed", true);
    renderStatus();
  }
});

/* The rail's new chat button starts a clean conversation. */
$("#rail-new-chat")?.addEventListener("click", async () => {
  await refreshSessions();
  openNewChatModal();
});

/* The starter cards fill the composer. They never send anything by
   themselves, so the person always sees what is about to go out. */
$$(".starter-card").forEach((card) => {
  card.addEventListener("click", () => {
    const input = $("#chat-input");
    if (!input) return;
    input.value = card.dataset.prompt || "";
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  });
});

/* The project chip in the empty state opens the project list, because the
   project is chosen there. */
$("#empty-project")?.addEventListener("click", () => showView("projects"));

/* The attach button reads a file from this machine and puts its text in
   the composer. There is no upload service and no path is invented: the
   person sees the text before it is sent and can edit it. */
const ATTACH_LIMIT_BYTES = 256 * 1024;

$("#chat-attach")?.addEventListener("click", () => $("#chat-file")?.click());

$("#chat-file")?.addEventListener("change", async (event) => {
  const file = event.target.files?.[0];
  event.target.value = "";
  if (!file) return;
  if (file.size > ATTACH_LIMIT_BYTES) {
    toast(
      `${file.name} is ${Math.round(file.size / 1024)} KB. The limit for one file is 256 KB.`,
      true,
    );
    return;
  }
  let text;
  try {
    text = await file.text();
  } catch (err) {
    toast(`${file.name} could not be read as text.`, true);
    return;
  }
  const input = $("#chat-input");
  if (!input) return;
  const block = `File: ${file.name}\n${text}`;
  input.value = input.value ? `${input.value}\n\n${block}` : block;
  input.focus();
  input.setSelectionRange(input.value.length, input.value.length);
});
$("#modal-search").addEventListener("input", (e) => {
  const needle = e.target.value.trim().toLowerCase();
  $$("#modal-body .provider-card").forEach((card) => {
    card.style.display = card.textContent.toLowerCase().includes(needle) ? "" : "none";
  });
});

/* ------------------------- voice picker ------------------------- */

async function openVoicePicker() {
  await refreshVoices();
  const sel = state.selection;
  const rows = state.voices
    .slice(0, 40)
    .map((v) => {
      const badge = v.local ? '<span class="v-badge local">local</span>' : '<span class="v-badge">cloud</span>';
      return `<div class="voice-row">
        <div class="v-meta"><strong>${v.display_name}</strong>
          <span class="v-sub">${v.engine} · ${v.language} · ${v.latency_ms}ms · quality ${v.quality}</span>
        </div>
        ${badge}
      </div>`;
    })
    .join("");

  const rationale = sel?.rationale
    ? `<p class="section-note">Auto-selection: ${sel.rationale}</p>`
    : '<p class="section-note">Connect a provider with voice support (NVIDIA NIM, MiniMax, OpenAI, Groq, ElevenLabs) or use local engines.</p>';

  modal.open(
    `Voice Stack — ${state.voices.length} voices discovered`,
    rationale + (rows || '<p class="section-note">No voices discovered yet.</p>'),
  );
}

$("#voice-selector").addEventListener("click", () => openVoicePicker());

/* ------------------------- migration wizard ------------------------- */

async function openMigration() {
  let sources;
  try {
    sources = await api("/api/migration/sources");
  } catch (err) {
    toast(err.message, true);
    return;
  }
  const all = sources.all || [];
  const detected = new Set(sources.detected || []);
  const support = new Map((sources.support || []).map((entry) => [entry.source, entry]));
  const rows = all
    .map((s) => {
      const found = detected.has(s);
      const entry = support.get(s.id);
      const omissions = entry?.omissions || [];
      const coverage = entry
        ? ["skills", "memories", "rules", "provider_keys", "mcp_servers"]
            .map((key) => `${key.replace("_", " ")}: ${entry[key]}`)
            .join(" · ")
        : "";
      const notes = omissions.length
        ? `<span class="v-sub">Not imported: ${omissions.map(escapeHtml).join(" ")}</span>`
        : "";
      return `<div class="voice-row">
        <div class="v-meta"><strong>${s.label}</strong>
          <span class="v-sub">${found ? "Setup detected on this machine" : "Not detected (can still scan a folder)"}</span>
          <span class="v-sub">${coverage}</span>
          ${notes}
        </div>
        <button class="connect-btn" data-source="${s.id}" data-found="${found}">${found ? "Scan & Import" : "Scan Folder"}</button>
      </div>`;
    })
    .join("");

  modal.open(
    "Migrate Existing Setup",
    `<p class="section-note">Import skills, memories, rules, provider keys and MCP servers from another agent platform. A dry run runs first so you can review the plan.</p>${rows}`,
  );

  $$("#modal-body [data-source]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const source = btn.dataset.source;
      try {
        const planData = await api("/api/migration/plan", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ source }),
        });
        const plan = planData.plan;
        const fingerprint = planData.fingerprint;
        const counts = (plan.counts || [])
          .map(([kind, count]) => `${count} ${kind}`)
          .join(", ");
        const preview = (plan.items || [])
          .slice(0, 12)
          .map((i) => `<div class="voice-row"><div class="v-meta"><strong>${i.label}</strong><span class="v-sub">${i.target_path}</span></div></div>`)
          .join("");
        modal.open(
          `Migration plan — ${plan.items.length} items`,
          `<p class="section-note">${counts || "Nothing found"}. ${plan.warnings?.join(" ") || ""}</p>
           ${preview}
           <button class="connect-btn" id="apply-migration" style="margin-top:10px">Apply Migration</button>`,
        );
        $("#apply-migration").addEventListener("click", async () => {
          try {
            const report = await api("/api/migration/apply", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              // The fingerprint ties the apply to the plan that was reviewed.
              body: JSON.stringify({ source, fingerprint }),
            });
            const summary = report.report;
            const extras = [];
            if (summary.keys_imported) extras.push(`${summary.keys_imported} key(s) stored in the OS vault`);
            if (summary.reindexed) extras.push("memory index rebuilt");
            toast(
              `Imported ${summary.imported} items (${summary.skipped} skipped)${
                extras.length ? ` — ${extras.join(", ")}` : ""
              }`,
            );
            pushActivity("⇄", "purple", `<b>Migrated from</b> ${escapeHtml(source)}`);
            modal.close();
          } catch (err) {
            toast(err.message, true);
          }
        });
      } catch (err) {
        toast(err.message, true);
      }
    });
  });
}

$("#migrate-btn").addEventListener("click", () => openMigration());

/* ------------------------------------------------------------
   Chat
   ------------------------------------------------------------ */

/* The one place a prompt is sent. Both the main composer and the
   conversation panel go through here, so the avatar, the activity
   feed and the transcript always agree about what happened. */
async function askAgent(prompt, spoken = false) {
  /* The model and the effort the user chose travel with the message, so
     the engine serves the model the interface says it serves. The reply
     carries back the model that actually answered, and the two are shown
     side by side in the status details. */
  const body = { message: prompt };
  if (state.selectedModel) body.model = state.selectedModel;
  if (state.selectedEffort) body.effort = state.selectedEffort;

  const data = await api("/api/chat", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  // The server answers with the whole reply record. The text is the part
  // a person reads; the rest says which engine and model produced it.
  const answer = data.reply || {};
  const text = typeof answer === "string" ? answer : answer.reply || "(no reply)";
  setBubbleReply(text);
  $("#task-chip").textContent = answer.engine || "Done";
  pushActivity("�", "green", `<b>Replied via</b> ${escapeHtml(answer.model || answer.engine || "the engine")}`);
  setAgentSteps([
    `Engine: ${answer.engine || "unknown"}`,
    `Model: ${answer.model || "unknown"}`,
    `Transport: ${answer.transport || "unknown"}`,
    { text: "Ready to help!", status: "done" },
  ]);
  /* What the engine says it used. This is the engine's own report, not the
     choice the interface made, so the status panel can show both. */
  state.lastUsedModel = answer.model || null;
  state.lastUsedEngine = answer.engine || null;
  renderStatusDetails();
  // The reply is spoken only when the user woke the agent with the mic.
  // A message typed in the chat stays in the chat.
  if (spoken && state.selection && state.selection.tts) {
    speakText(text);
  }
  return { ...data, reply: answer, text };
}

/* The composer sends through the session-backed chat path, so the
   transcript and the run binding always agree with what was said. */
async function sendChatMessage(text, spoken = false) {
  const prompt = (text ?? $("#chat-input")?.value ?? "").trim();
  if (!prompt) return;
  if ($("#chat-input")) $("#chat-input").value = "";
  setAgentSteps([
    { text: `Routing: "${prompt.slice(0, 34)}…"`, status: "active" },
    { text: "Selecting best model…", status: "pending" },
    { text: "Waiting for reply…", status: "pending" },
  ]);
  state.speaking = true;

  await ensureSession();
  appendChat("user", prompt);
  saveSessionMessage("user", prompt);

  const pending = document.createElement("div");
  pending.className = "chat-msg agent pending";
  pending.textContent = "Thinking…";
  chatLog.appendChild(pending);
  chatLog.scrollTop = chatLog.scrollHeight;

  try {
    const data = await askAgent(prompt, spoken);
    pending.remove();
    const reply = data.text || "(no reply)";
    appendChat("agent", reply);
    saveSessionMessage("assistant", reply);
  } catch (err) {
    pending.remove();
    appendChat("agent", `The request failed: ${err.message}`);
    toast(err.message, true);
  } finally {
    // Do not clear the flag while the reply is still being spoken.
    if (!voice.playing) state.speaking = false;
  }
}

/* ------------------------------------------------------------
   Approvals
   ------------------------------------------------------------ */

/* A request that needs a person is shown in the conversation with the
   three answers the gate understands. Nothing is answered on the
   person's behalf. */
function approvalCard(item) {
  const card = document.createElement("div");
  card.className = "approval-card";
  card.dataset.approval = item.id;

  const title = document.createElement("strong");
  title.className = "approval-title";
  title.textContent = item.summary || item.capability || "A request needs your answer";

  const detail = document.createElement("div");
  detail.className = "approval-detail";
  detail.textContent =
    item.detail || `${item.capability}${item.project ? ` · ${item.project}` : ""}`;

  const actions = document.createElement("div");
  actions.className = "approval-actions";

  const answers = [
    ["once", "Allow once", "primary"],
    ["always", "Always for this project", ""],
    ["reject", "Deny", "danger"],
  ];
  for (const [answer, label, kind] of answers) {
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

  card.appendChild(title);
  card.appendChild(detail);
  card.appendChild(actions);
  return card;
}

/* The pending requests, read from the gate. The badge counts them, and
   the cards are put in the transcript so they are answered where the
   work is. */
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

  if (!chatLog) return;
  const shown = new Set(pending.map((item) => item.id));
  /* A request that was answered elsewhere leaves the transcript. */
  $$(".approval-card", chatLog).forEach((card) => {
    if (!shown.has(card.dataset.approval)) card.remove();
  });
  for (const item of pending) {
    if (chatLog.querySelector(`.approval-card[data-approval="${CSS.escape(item.id)}"]`)) continue;
    /* A request that needs an answer is something to read, so the empty
       state ends even if no message was sent yet. */
    setChatEmpty(false);
    chatLog.appendChild(approvalCard(item));
    chatLog.scrollTop = chatLog.scrollHeight;
  }
}

/* ------------------------------------------------------------
   Avatar: minimise, expand, and the conversation panel
   ------------------------------------------------------------ */

const stage = $("#stage");
const chatPanel = $("#chat-panel");
const chatLog = $("#chat-log");

/* The avatar shrinks to a corner bubble so the workspace or the
   conversation can take the stage. It is a view change, not a
   shutdown: the same avatar keeps running and can be brought back. */
function setAvatarMinimized(minimized) {
  if (!stage) return;
  stage.classList.toggle("avatar-minimized", minimized);
  /* The stage track collapses so the conversation takes the whole width. */
  $("#view-chat")?.classList.toggle("avatar-docked", minimized);
  /* The bubble floats over the bottom-right of the conversation panel,
     so the composer keeps that corner clear. */
  if (chatPanel) chatPanel.classList.toggle("avatar-bubble", minimized);
  const button = $("#avatar-minimize");
  if (button) {
    button.title = minimized ? "Expand the avatar" : "Minimise the avatar";
    button.setAttribute("aria-label", button.title);
    /* The icon shows the action that is still available, so the button
       never has to be read twice. */
    button.classList.toggle("is-docked", minimized);
  }
  /* The bubble belongs to the docked avatar: with the face on the stage
     the transcript carries the reply. */
  const bubble = $("#bubble");
  if (bubble) bubble.hidden = !(minimized && lastBubbleReply);
  // The canvas has to be told that its box changed, or the drawing
  // keeps the old size and the face is cropped.
  window.dispatchEvent(new Event("resize"));
}

function toggleAvatarMinimized() {
  setAvatarMinimized(!stage.classList.contains("avatar-minimized"));
}

/* The conversation and the avatar share the chat view, so the conversation
   is always on screen there. The avatar still shrinks to a dock so the
   conversation can take the whole width. */
function openChat() {
  if (!chatPanel) return;
  chatPanel.hidden = false;
  renderSessionHeader();
  const input = $("#chat-input");
  if (input) input.focus();
}

/* One line in the transcript. The text is inserted as text, never as
   markup, so a reply cannot inject anything into the page. */
function appendChat(role, text) {
  if (!chatLog) return;
  const empty = chatLog.querySelector(".chat-empty");
  if (empty) empty.remove();
  /* The first line of a conversation ends the empty state. */
  setChatEmpty(false);

  const row = document.createElement("div");
  row.className = `chat-msg ${role}`;

  const who = document.createElement("span");
  who.className = "chat-who";
  who.textContent = role === "user" ? "You" : "XELOXY";

  const body = document.createElement("p");
  body.className = "chat-body";
  body.textContent = text;

  row.appendChild(who);
  row.appendChild(body);
  chatLog.appendChild(row);
  chatLog.scrollTop = chatLog.scrollHeight;
}

$("#avatar-minimize")?.addEventListener("click", toggleAvatarMinimized);
$("#chat-new")?.addEventListener("click", async () => {
  await refreshSessions();
  openNewChatModal();
});
$("#chat-form")?.addEventListener("submit", (e) => {
  e.preventDefault();
  sendChatMessage();
});
$("#chat-input")?.addEventListener("keydown", (e) => {
  // Enter sends, Shift+Enter makes a new line.
  if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    sendChatMessage();
  }
});

/* ------------------------- usage panel ------------------------- */

function money(value) {
  if (value === null || value === undefined) return "not known";
  return `$${Number(value).toFixed(4)}`;
}

async function openUsage() {
  await refreshUsage();
  const summary = state.usage?.summary || {};
  const budgets = state.usage?.budgets || [];
  const alerts = state.usage?.alerts || [];
  const breakers = state.breakers || [];

  const providerRows = (summary.by_provider || [])
    .map(
      (g) => `<tr>
        <td>${escapeHtml(g.id)}</td>
        <td class="num">${g.calls}</td>
        <td class="num">${g.failures}</td>
        <td class="num">${g.total_tokens}</td>
        <td class="num">${money(g.estimated_spend_usd)}</td>
      </tr>`
    )
    .join("");

  const modelRows = (summary.by_model || [])
    .map(
      (g) => `<tr>
        <td>${escapeHtml(g.id)}</td>
        <td class="num">${g.calls}</td>
        <td class="num">${g.total_tokens}</td>
        <td class="num">${money(g.estimated_spend_usd)}</td>
      </tr>`
    )
    .join("");

  const failureRows = Object.entries(summary.failures_by_class || {})
    .map(([cls, count]) => `<tr><td>${escapeHtml(cls)}</td><td class="num">${count}</td></tr>`)
    .join("");

  const budgetRows = budgets.length
    ? budgets
        .map((b) => {
          const alert = alerts.find((a) => a.budget_id === b.id);
          const level = alert ? alert.level : "ok";
          return `<tr>
            <td>${escapeHtml(b.id)}</td>
            <td>${escapeHtml(b.scope)}</td>
            <td>${escapeHtml(b.metric)}</td>
            <td class="num">${b.limit}</td>
            <td>${escapeHtml(b.period)}</td>
            <td>${b.enforce ? "enforced" : "warn only"}</td>
            <td><span class="badge-ico ${level === "exceeded" ? "red" : level === "warning" ? "amber" : "cyan"}">${escapeHtml(level)}</span></td>
            <td><button class="connect-btn danger" data-remove-budget="${escapeHtml(b.id)}">Remove</button></td>
          </tr>`;
        })
        .join("")
    : `<tr><td colspan="8" class="section-note">No budget is set.</td></tr>`;

  const breakerRows = breakers.length
    ? breakers
        .map(
          (b) => `<tr>
            <td>${escapeHtml(b.provider_id)}</td>
            <td>${escapeHtml(b.state)}</td>
            <td class="num">${b.consecutive_failures}</td>
            <td>${escapeHtml(b.reason || b.last_error || "—")}</td>
            <td><button class="connect-btn" data-reset-breaker="${escapeHtml(b.provider_id)}">Close circuit</button></td>
          </tr>`
        )
        .join("")
    : `<tr><td colspan="5" class="section-note">No circuit is open.</td></tr>`;

  const ttft = summary.mean_ttft_ms === null || summary.mean_ttft_ms === undefined ? "not measured" : `${summary.mean_ttft_ms} ms`;

  modal.open(
    "Provider Usage",
    `<div class="usage-panel">
      <div class="usage-tiles">
        <div class="usage-tile"><span class="usage-value">${summary.calls || 0}</span><span class="usage-key">calls</span></div>
        <div class="usage-tile"><span class="usage-value">${summary.failures || 0}</span><span class="usage-key">failed</span></div>
        <div class="usage-tile"><span class="usage-value">${summary.total_tokens || 0}</span><span class="usage-key">tokens</span></div>
        <div class="usage-tile"><span class="usage-value">${money(summary.estimated_spend_usd)}</span><span class="usage-key">estimated spend</span></div>
        <div class="usage-tile"><span class="usage-value">${summary.mean_latency_ms || 0} ms</span><span class="usage-key">mean latency</span></div>
        <div class="usage-tile"><span class="usage-value">${summary.p95_latency_ms || 0} ms</span><span class="usage-key">p95 latency</span></div>
        <div class="usage-tile"><span class="usage-value">${ttft}</span><span class="usage-key">mean time to first token</span></div>
      </div>
      ${
        summary.unpriced_calls
          ? `<p class="section-note">${summary.unpriced_calls} call(s) had no price in the built-in table, so the spend is a lower bound. Prices captured on ${escapeHtml(state.usage?.prices_captured_on || "unknown")}.</p>`
          : `<p class="section-note">Prices captured on ${escapeHtml(state.usage?.prices_captured_on || "unknown")}.</p>`
      }

      <h3 class="usage-heading">Budgets</h3>
      <table class="usage-table">
        <thead><tr><th>id</th><th>scope</th><th>metric</th><th>limit</th><th>period</th><th>mode</th><th>state</th><th></th></tr></thead>
        <tbody>${budgetRows}</tbody>
      </table>
      <div class="usage-budget-form">
        <input id="budget-metric" class="vision-select" type="text" placeholder="spend or tokens" value="spend" />
        <input id="budget-limit" class="vision-select" type="text" placeholder="limit" />
        <select id="budget-period" class="vision-select">
          <option value="day">day</option>
          <option value="week">week</option>
          <option value="month" selected>month</option>
        </select>
        <label class="usage-check"><input id="budget-enforce" type="checkbox" /> enforce</label>
        <button class="connect-btn" id="budget-add">Add budget</button>
      </div>

      <h3 class="usage-heading">Circuit breakers</h3>
      <table class="usage-table">
        <thead><tr><th>provider</th><th>state</th><th>failures</th><th>reason</th><th></th></tr></thead>
        <tbody>${breakerRows}</tbody>
      </table>

      <h3 class="usage-heading">By provider</h3>
      <table class="usage-table">
        <thead><tr><th>provider</th><th>calls</th><th>failed</th><th>tokens</th><th>spend</th></tr></thead>
        <tbody>${providerRows || `<tr><td colspan="5" class="section-note">Nothing recorded yet.</td></tr>`}</tbody>
      </table>

      <h3 class="usage-heading">By model</h3>
      <table class="usage-table">
        <thead><tr><th>model</th><th>calls</th><th>tokens</th><th>spend</th></tr></thead>
        <tbody>${modelRows || `<tr><td colspan="4" class="section-note">Nothing recorded yet.</td></tr>`}</tbody>
      </table>

      ${
        failureRows
          ? `<h3 class="usage-heading">Failures by class</h3>
             <table class="usage-table"><thead><tr><th>class</th><th>count</th></tr></thead><tbody>${failureRows}</tbody></table>`
          : ""
      }

      <div class="usage-actions">
        <button class="connect-btn danger" id="usage-reset">Clear recorded usage</button>
      </div>
    </div>`
  );

  $("#budget-add")?.addEventListener("click", async () => {
    const metric = $("#budget-metric").value.trim().toLowerCase();
    const limit = Number($("#budget-limit").value);
    const period = $("#budget-period").value;
    const enforce = $("#budget-enforce").checked;
    if (!Number.isFinite(limit) || limit < 0) {
      toast("The limit must be a number");
      return;
    }
    try {
      await api("/api/usage/budgets", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ metric, limit, period, enforce }),
      });
      toast("Budget saved");
      openUsage();
    } catch (err) {
      toast(err.message);
    }
  });

  $$("[data-remove-budget]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        await api("/api/usage/budgets/delete", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id: btn.dataset.removeBudget }),
        });
        toast("Budget removed");
        openUsage();
      } catch (err) {
        toast(err.message);
      }
    });
  });

  $$("[data-reset-breaker]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        await api("/api/breakers/reset", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ provider_id: btn.dataset.resetBreaker }),
        });
        toast("Circuit closed");
        openUsage();
      } catch (err) {
        toast(err.message);
      }
    });
  });

  $("#usage-reset")?.addEventListener("click", async () => {
    try {
      await api("/api/usage/reset", { method: "POST" });
      toast("Usage cleared");
      openUsage();
    } catch (err) {
      toast(err.message);
    }
  });
}

/* ------------------------- agent steps ------------------------- */

/* Escape untrusted text for the few places that still build markup.
   The browser does the escaping, so no entity literals are needed. */
function escapeHtml(value) {
  const holder = document.createElement("div");
  holder.textContent = String(value ?? "");
  return holder.innerHTML;
}

/* A step carries its own state, so a failure never reads as a finished
   task. `done` is a green tick, `active` pulses, `failed` is a red cross
   and `pending` is an empty ring. A plain string means `done`. */
const STEP_GLYPH = { done: "✓", active: "◐", failed: "✕", pending: "" };

function setAgentSteps(steps) {
  const list = $("#agent-steps");
  if (!list) return;
  list.innerHTML = steps
    .map((step) => {
      const text = typeof step === "string" ? step : step.text;
      const status = typeof step === "string" ? "done" : step.status || "done";
      const glyph = STEP_GLYPH[status] ?? STEP_GLYPH.done;
      return `<li class="step-${status}"><span class="tick">${glyph}</span>${escapeHtml(text)}</li>`;
    })
    .join("");
}

/* ------------------------- voice input ------------------------- */

const SpeechRecognition = window.SpeechRecognition || window.webkitSpeechRecognition;
let recognition = null;

/* The mic lives in the dock and in the conversation composer, so the
   listening state is applied to every mic button at once. */
function setMicListening(on) {
  $$(".mic-btn").forEach((btn) => btn.classList.toggle("listening", on));
}

function toggleListening() {
  if (state.listening) {
    if (voice.recorder) {
      stopRecording();
    } else {
      state.listening = false;
      setMicListening(false);
      if (recognition) recognition.stop();
    }
    return;
  }

  // Prefer the server STT engine: it works in every browser and uses the
  // same voice stack as the rest of the app.
  if (state.selection && state.selection.stt) {
    startRecording();
    return;
  }
  startWebSpeech();
}

$("#chat-mic-btn")?.addEventListener("click", toggleListening);

/* ------------------------- misc buttons ------------------------- */

async function openSkills() {
  try {
    const data = await api("/api/skills");
    const rows = (data.skills || [])
      .map((s) => `<div class="voice-row"><div class="v-meta"><strong>${s.name}</strong><span class="v-sub">${s.description || s.source}</span></div></div>`)
      .join("");
    modal.open(`Skills — ${(data.skills || []).length}`, rows || '<p class="section-note">No skills synthesised yet. Completed workflows create skills automatically.</p>');
  } catch (err) {
    toast(err.message, true);
  }
}

async function openKnowledge() {
  try {
    const data = await api("/api/memory?q=&limit=20");
    const rows = (data.hits || [])
      .map((h) => `<div class="voice-row"><div class="v-meta"><strong>${h.title}</strong><span class="v-sub">${h.snippet}</span></div><span class="v-badge">score ${h.score.toFixed(1)}</span></div>`)
      .join("");
    modal.open("Knowledge — memory wiki", rows || '<p class="section-note">Memory is empty. Everything you do is remembered here.</p>');
  } catch (err) {
    toast(err.message, true);
  }
}

/* ------------------------------------------------------------
   The shell: the rail, the views, the drawer and the palette
   ------------------------------------------------------------ */

/* The screens the rail can show. Every one of them is backed by a real
   route, so there is no item that only looks clickable. */
const VIEW_TITLES = {
  chat: "Chat",
  projects: "Projects",
  board: "Board",
  mcp: "Tools & MCP",
  settings: "Settings",
};

/* The crumb says where the person is. On the conversation it names the
   project the work belongs to; on the other screens it names the
   screen, because there is no project to name. */
/* The screens that carry their own title in the header. The crumb must not
   repeat it. */
const VIEWS_WITH_OWN_TITLE = new Set(["mcp"]);

function renderCrumb() {
  const crumb = $("#crumb");
  const crumbRoot = $("#crumb-root");
  const crumbView = $("#crumb-view");
  if (!crumb || !crumbRoot || !crumbView) return;
  const view = state.view || "chat";
  if (view === "chat") {
    crumb.classList.remove("plain");
    crumbRoot.textContent = "Project";
    crumbView.textContent = currentProjectName();
    /* The empty state carries the same project name, so both places
       agree with the store. */
    const emptyProject = $("#empty-project-name");
    if (emptyProject) emptyProject.textContent = currentProjectName();
  } else if (VIEWS_WITH_OWN_TITLE.has(view)) {
    /* The screen names itself in its own header, so the crumb must not
       say it a second time. */
    crumb.classList.add("plain");
    crumbRoot.textContent = "XELOXY";
    crumbView.textContent = "";
    crumbView.hidden = true;
  } else {
    crumb.classList.add("plain");
    crumbRoot.textContent = "XELOXY";
    crumbView.textContent = VIEW_TITLES[view] || "";
    crumbView.hidden = false;
  }
}

function showView(view) {
  if (!VIEW_TITLES[view]) return;
  state.view = view;

  $$(".view").forEach((section) => {
    section.hidden = section.id !== `view-${view}`;
    section.classList.toggle("active", section.id === `view-${view}`);
  });
  $$(".nav-item").forEach((item) => {
    item.classList.toggle("active", item.dataset.view === view);
  });

  /* The crumb is refreshed here and whenever the projects change, because
     the project a conversation belongs to is only known once the store has
     answered. */
  renderCrumb();

  /* Each screen loads its own data when it is opened, so what is on screen
     is what the store holds right now. */
  if (view === "projects") openProjects();
  if (view === "board") openBoard();
  if (view === "mcp") openMcpManager();
  if (view === "settings") openSettings();
}

$$(".nav-item").forEach((item) => {
  item.addEventListener("click", () => showView(item.dataset.view));
});

/* The rail can be folded away so the conversation gets the whole width. */
$("#rail-collapse")?.addEventListener("click", () => {
  const app = $("#app");
  const collapsed = app.classList.toggle("rail-collapsed");
  const button = $("#rail-collapse");
  if (button) {
    button.textContent = collapsed ? "»" : "«";
    button.title = collapsed ? "Expand the rail" : "Collapse the rail";
    button.setAttribute("aria-label", button.title);
  }
});

/* The status chip opens the details. One chip, one panel. */
function toggleStatusDetails(force) {
  const panel = $("#status-details");
  if (!panel) return;
  const open = force === undefined ? panel.hidden : force;
  panel.hidden = !open;
}

$("#engine-pill")?.addEventListener("click", (event) => {
  event.stopPropagation();
  toggleStatusDetails();
});

document.addEventListener("click", (event) => {
  const panel = $("#status-details");
  if (!panel || panel.hidden) return;
  if (panel.contains(event.target)) return;
  if (event.target.closest("#engine-pill")) return;
  toggleStatusDetails(false);
});

/* The tasks drawer holds the activity feed and the pending approvals. */
function toggleTasks(force) {
  const drawer = $("#tasks-drawer");
  if (!drawer) return;
  const open = force === undefined ? drawer.hidden : force;
  drawer.hidden = !open;
  $("#tasks-btn")?.classList.toggle("active", open);
}

$("#tasks-btn")?.addEventListener("click", () => toggleTasks());
$("#tasks-close")?.addEventListener("click", () => toggleTasks(false));

/* The rail lists the conversations and the projects that are on this
   machine. Nothing in it is a sample: every row comes from the store. */
function renderRailSessions() {
  const list = $("#rail-sessions");
  if (list) {
    list.innerHTML = "";

    if (!state.sessions.length) {
      const empty = document.createElement("li");
      empty.className = "rail-empty";
      empty.textContent = "No conversations yet";
      list.appendChild(empty);
    }

    for (const session of state.sessions.slice(0, 12)) {
      const row = document.createElement("li");
      row.className = "rail-row";

      const open = document.createElement("button");
      open.className = "rail-session";
      open.textContent = session.title || "Conversation";
      open.title = session.workspace || "";
      open.addEventListener("click", () => openSession(session.id));
      row.appendChild(open);

      const remove = document.createElement("button");
      remove.className = "rail-session-remove";
      remove.textContent = "×";
      remove.title = "Delete this conversation";
      remove.setAttribute("aria-label", `Delete ${session.title || "conversation"}`);
      remove.addEventListener("click", async () => {
        try {
          await api(`/api/sessions/${encodeURIComponent(session.id)}`, { method: "DELETE" });
          await refreshSessions();
          renderRailSessions();
          if (state.session && state.session.id === session.id) {
            state.session = null;
            clearChatLog();
            renderSessionHeader();
          }
        } catch (err) {
          toast(err.message || "the conversation could not be deleted", true);
        }
      });
      row.appendChild(remove);

      list.appendChild(row);
    }
  }

  renderRailPinned();
  renderRailProjects();
}

/* Pinned conversations sit above the recent list. The store has no pin
   flag yet, so the group only appears when there is something pinned. */
function renderRailPinned() {
  const group = $("#rail-pinned-group");
  const list = $("#rail-pinned");
  if (!group || !list) return;
  const pinned = (state.sessions || []).filter((session) => session.pinned);
  group.hidden = pinned.length === 0;
  list.innerHTML = "";
  for (const session of pinned) {
    const row = document.createElement("li");
    row.className = "rail-row";
    const open = document.createElement("button");
    open.className = "rail-session";
    open.textContent = session.title || "Conversation";
    open.addEventListener("click", () => openSession(session.id));
    row.appendChild(open);
    list.appendChild(row);
  }
}

/* The projects are the folders conversations can be bound to. The dot
   colour only separates the rows; it does not mean anything. */
function renderRailProjects() {
  const group = $("#rail-projects-group");
  const list = $("#rail-projects");
  if (!group || !list) return;
  const workspaces = state.workspaces || [];
  group.hidden = workspaces.length === 0;
  list.innerHTML = "";
  workspaces.forEach((workspace, index) => {
    const row = document.createElement("li");
    row.className = "rail-row";
    const button = document.createElement("button");
    button.className = "rail-project";
    button.title = workspace;

    const dot = document.createElement("span");
    dot.className = `rail-project-dot dot-${(index % 5) + 1}`;
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = projectName(workspace);

    button.appendChild(dot);
    button.appendChild(name);
    button.addEventListener("click", () => {
      state.activeProject = workspace;
      renderRailProjects();
      showView("projects");
    });
    row.appendChild(button);
    list.appendChild(row);
  });
}

/* Open a stored conversation and show its transcript. */
async function openSession(id) {
  try {
    const data = await api(`/api/sessions/${encodeURIComponent(id)}`);
    const session = data.session;
    if (!session) return;
    state.session = session;
    renderSessionHeader();
    clearChatLog();
    for (const message of session.messages || []) {
      appendChat(message.role === "user" ? "user" : "agent", message.content);
    }
    showView("chat");
  } catch (err) {
    toast(err.message || "that conversation could not be opened", true);
  }
}

/* The projects screen: the folders conversations can be bound to. */
async function openProjects() {
  const body = $("#projects-body");
  if (!body) return;
  await refreshSessions();

  const workspaces = state.workspaces.length
    ? state.workspaces
    : ["No folder added yet"];

  const rows = workspaces
    .map((path) => {
      const sessions = state.sessions.filter((s) => s.workspace === path);
      const list = sessions.length
        ? sessions
            .map(
              (s) =>
                `<button class="project-session" data-id="${escapeHtml(s.id)}">${escapeHtml(s.title || "Conversation")}</button>`,
            )
            .join("")
        : '<p class="section-note">No conversations in this folder yet.</p>';
      return `<section class="project">
        <header class="project-head">
          <strong>${escapeHtml(path.split(/[\\/]/).filter(Boolean).pop() || path)}</strong>
          <span class="project-path">${escapeHtml(path)}</span>
        </header>
        ${list}
      </section>`;
    })
    .join("");

  body.innerHTML = `
    <header class="view-head">
      <h2>Projects</h2>
      <p class="section-note">Every conversation is bound to a folder on this machine. Pick one to reopen it.</p>
    </header>
    <div class="project-list">${rows}</div>`;

  $$(".project-session", body).forEach((button) => {
    button.addEventListener("click", () => openSession(button.dataset.id));
  });
}

/* The settings screen: the providers and the engines, both real. */
async function openSettings() {
  const body = $("#settings-body");
  if (!body) return;
  await Promise.all([refreshProviders(), refreshModels()]);

  const connected = state.providers.filter((p) => p.connected);
  const providerRows = state.providers.length
    ? state.providers
        .map((p) => {
          const d = p.definition;
          const state_ = p.connected ? "Connected" : "Not connected";
          return `<div class="settings-row">
            <div class="settings-row-main">
              <strong>${escapeHtml(d.name)}</strong>
              <span class="settings-row-sub">${escapeHtml(d.base_url)}</span>
            </div>
            <span class="settings-row-state ${p.connected ? "on" : "off"}">${state_}</span>
          </div>`;
        })
        .join("")
    : '<p class="section-note">No providers are known yet.</p>';

  const engine = state.status?.engine_choice || "auto";
  const engineRows = ["auto", "opencode", "rig"]
    .map(
      (choice) => `<button class="engine-choice ${engine === choice ? "active" : ""}" data-engine="${choice}">
        ${choice === "auto" ? "Auto" : choice === "opencode" ? "OpenCode" : "Rig"}
      </button>`,
    )
    .join("");

  body.innerHTML = `
    <header class="view-head">
      <h2>Settings</h2>
      <p class="section-note">Providers, engines and permissions. Everything here is stored in your profile on this machine.</p>
    </header>

    <section class="settings-group">
      <h3>Providers & models</h3>
      <div class="settings-list">${providerRows}</div>
      <p class="section-note">${connected.length} of ${state.providers.length} providers connected.</p>
      <button class="connect-btn" id="settings-manage-providers">Manage providers</button>
    </section>

    <section class="settings-group">
      <h3>Engines</h3>
      <div class="engine-choices">${engineRows}</div>
      <p class="section-note">Auto uses OpenCode first and falls back to the in-process engine. The fallback is always shown in the status details.</p>
    </section>

    <section class="settings-group">
      <h3>Permissions</h3>
      <div id="settings-grants" class="settings-list"><p class="section-note">Loading grants…</p></div>
    </section>`;

  $("#settings-manage-providers")?.addEventListener("click", () => openProviderDirectory());

  $$(".engine-choice", body).forEach((button) => {
    button.addEventListener("click", async () => {
      try {
        await api("/api/engine/select", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ engine: button.dataset.engine }),
        });
        await refreshStatus();
        openSettings();
      } catch (err) {
        toast(err.message || "the engine could not be changed", true);
      }
    });
  });

  try {
    const grants = await api("/api/approvals/grants");
    const list = grants.grants || [];
    const target = $("#settings-grants");
    if (target) {
      target.innerHTML = list.length
        ? list
            .map(
              (grant) => `<div class="settings-row">
                <div class="settings-row-main"><strong>${escapeHtml(grant.capability || grant.action || "grant")}</strong></div>
                <button class="connect-btn" data-revoke="${escapeHtml(grant.capability || grant.action || "")}">Revoke</button>
              </div>`,
            )
            .join("")
        : '<p class="section-note">No standing grants. Every action asks first.</p>';
      $$("[data-revoke]", target).forEach((button) => {
        button.addEventListener("click", async () => {
          try {
            await api("/api/approvals/revoke", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({
                project: grants.project,
                capability: button.dataset.revoke,
              }),
            });
            openSettings();
          } catch (err) {
            toast(err.message || "the grant could not be revoked", true);
          }
        });
      });
    }
  } catch (err) {
    const target = $("#settings-grants");
    if (target) target.innerHTML = `<p class="section-note">${escapeHtml(err.message)}</p>`;
  }
}

/* The command palette. Ctrl+K opens it, Ctrl+N starts a conversation. */
const PALETTE_ACTIONS = [
  { label: "New conversation", hint: "Ctrl+N", run: () => openNewChatModal() },
  { label: "Projects", run: () => showView("projects") },
  { label: "Board", run: () => showView("board") },
  { label: "Tools & MCP", run: () => showView("mcp") },
  { label: "Settings", run: () => showView("settings") },
  { label: "Choose a model", run: () => openProviderDirectory() },
  { label: "Voice settings", run: () => openVoicePicker() },
  { label: "Vision and capture", run: () => openVision() },
  { label: "Usage and budgets", run: () => openUsage() },
  { label: "Skills", run: () => openSkills() },
  { label: "Knowledge", run: () => openKnowledge() },
  { label: "Migrate an existing setup", run: () => openMigration() },
];

function openPalette() {
  modal.open(
    "Go to",
    `<div class="palette">
      <input id="palette-search" class="palette-search" type="text" placeholder="Type a command…" autocomplete="off" />
      <ul id="palette-list" class="palette-list"></ul>
    </div>`,
    { hideSearch: true },
  );

  const search = $("#palette-search");
  const list = $("#palette-list");

  const render = () => {
    const needle = search.value.trim().toLowerCase();
    const matches = PALETTE_ACTIONS.filter((action) =>
      action.label.toLowerCase().includes(needle),
    );
    list.innerHTML = "";
    if (!matches.length) {
      const empty = document.createElement("li");
      empty.className = "palette-empty";
      empty.textContent = "Nothing matches that.";
      list.appendChild(empty);
      return;
    }
    matches.forEach((action, index) => {
      const row = document.createElement("li");
      const button = document.createElement("button");
      button.className = "palette-item" + (index === 0 ? " active" : "");
      button.innerHTML = `<span>${escapeHtml(action.label)}</span>${action.hint ? `<span class="palette-hint">${escapeHtml(action.hint)}</span>` : ""}`;
      button.addEventListener("click", () => {
        modal.close();
        action.run();
      });
      row.appendChild(button);
      list.appendChild(row);
    });
  };

  search.addEventListener("input", render);
  search.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      const first = list.querySelector(".palette-item");
      if (first) first.click();
    }
  });
  render();
  search.focus();
}

document.addEventListener("keydown", (event) => {
  if (event.key === "k" && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    openPalette();
  }
  if (event.key === "n" && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    refreshSessions().then(openNewChatModal);
  }
});

/* The quick actions and the capability buttons are gone from the shell, so
   the old handlers for them are removed with them. */
$$(".pill-action").forEach((btn) => {
  btn.addEventListener("click", () => {
    if (btn.dataset.pill === "Take Screenshot") {
      openVision();
      return;
    }
    toast(`${btn.dataset.pill} - coming online`);
  });
});

$("#usage-selector")?.addEventListener("click", () => openUsage());

/* ------------------------------------------------------------
   SSE telemetry
   ------------------------------------------------------------ */

function connectEvents() {
  const source = new EventSource("/api/events");
  source.onopen = () => {
    /* The backend is reachable again. */
    if (avatar.state === "error") setAvatarState("idle");
  };
  source.onmessage = (event) => {
    try {
      const data = JSON.parse(event.data);
      if (data.type === "status") toast(data.message);
      if (data.type === "engine_state") {
        refreshStatus();
        toast(`Engine: ${data.state}`);
        if (data.state === "error" || data.state === "offline") setAvatarState("error");
      }
      if (data.type === "provider_health") {
        refreshProviders();
        refreshModels();
      }
      if (data.type === "skill_created") pushActivity("✦", "blue", `<b>Skill created:</b> ${escapeHtml(data.name)}`);
      if (data.type === "memory_write") pushActivity("◉", "purple", `<b>Remembered:</b> ${escapeHtml(data.title)}`);
      /* The backend decides the avatar state. Nothing cycles at random. */
      if (data.type === "avatar_state") setAvatarState(data.state);
    } catch {
      /* ignore malformed frames */
    }
  };
  source.onerror = () => {
    source.close();
    setAvatarState("error");
    setTimeout(connectEvents, 4000);
  };
}

/* ------------------------------------------------------------
   Avatar: the 3D nano-cube face
   ------------------------------------------------------------ */

const avatar = {
  /* The live avatar handle. It is never null: when the GPU cannot run
     the face the handle is the fallback, and the stage says why instead
     of putting a different, generic face on screen. `mode` tells the
     two apart. */
  three: null,
  state: "idle",
};

/* The stage explains itself when the face cannot run. There is no second
   face: the nano-cube avatar is the only one the app has. */
function showAvatarUnavailable(reason) {
  const notice = $("#avatar-unavailable");
  const detail = $("#avatar-unavailable-reason");
  if (detail) detail.textContent = reason || "";
  if (notice) notice.hidden = false;
  const glCanvas = $("#avatar-webgl");
  if (glCanvas) glCanvas.hidden = true;
}

/* The face is only built once the stage is on screen.

   A WebGL context created inside a hidden panel is dropped by the
   browser, and the stage would then show a failure message over a face
   that is working. So the avatar waits for the empty state to end. */
let avatarStarted = false;
let avatarBudget = null;

function ensureAvatar() {
  if (avatarStarted) return;
  const stageEl = $("#stage");
  if (!stageEl) return;
  if (!stageEl.getBoundingClientRect().height) return;
  avatarStarted = true;
  initAvatar(avatarBudget);
}

function initAvatar(cubeBudget) {
  /* The nano-cube face. It always hands back a handle: when the GPU
     cannot run it the handle is the fallback and the stage explains
     itself. */
  const glCanvas = $("#avatar-webgl");
  if (glCanvas) {
    avatar.three = createNanoCubeAvatar({
      canvas: glCanvas,
      container: glCanvas.parentElement,
      /* The hardware layer decides how many cubes the machine may carry.
         A budget of zero means the CPU-only tier, where the face is
         skipped and the stage says so. */
      cubeBudget,
      onLost: (reason) => {
        /* The GPU context went away. */
        avatar.three = createFallbackAvatar(reason || "the GPU context was lost");
        showAvatarUnavailable(reason || "the GPU context was lost");
      },
    });
    if (avatar.three.mode === "webgl") {
      glCanvas.hidden = false;
    } else {
      showAvatarUnavailable(avatar.three.error);
    }
  }
}

/* Route an animation state to whichever avatar is live. */
function setAvatarState(name) {
  avatar.state = name;
  avatar.three?.setState(name);
  const chip = $("#task-chip");
  if (chip && name !== "idle") {
    chip.textContent = name.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
  }
}

function makeWave(canvasId, bars, colorA, colorB) {
  const canvas = $(canvasId);
  const ctx = canvas.getContext("2d");
  let t = 0;
  return function draw() {
    t += 0.09;
    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);
    const energy = state.speaking ? 1 : state.listening ? 0.7 : 0.32;
    const barWidth = w / bars;
    for (let i = 0; i < bars; i += 1) {
      const wave =
        (Math.sin(t + i * 0.55) * 0.5 + 0.5) *
        (Math.sin(t * 0.6 + i * 0.21) * 0.5 + 0.5);
      const amp = Math.max(2, wave * h * energy);
      const x = i * barWidth + barWidth * 0.22;
      const grad = ctx.createLinearGradient(0, h / 2 - amp / 2, 0, h / 2 + amp / 2);
      grad.addColorStop(0, colorA);
      grad.addColorStop(1, colorB);
      ctx.fillStyle = grad;
      const bw = barWidth * 0.56;
      const y = h / 2 - amp / 2;
      ctx.beginPath();
      ctx.roundRect(x, y, bw, amp, bw / 2);
      ctx.fill();
    }
  };
}

const drawAgentWave = makeWave("#agent-wave", 26, "rgba(53, 230, 255, 0.95)", "rgba(139, 92, 246, 0.75)");
const drawBubbleWave = makeWave("#bubble-wave", 30, "rgba(217, 70, 239, 0.9)", "rgba(53, 230, 255, 0.8)");

/* ------------------------------------------------------------
   Canvas: CPU / RAM meter
   ------------------------------------------------------------ */

const meter = { canvas: $("#meter"), cpu: [], ram: [] };

async function sampleMeter() {
  try {
    const data = await api("/api/hal");
    const memory = data.profile?.memory || data.memory;
    if (memory) {
      const total = memory.total_bytes || 1;
      const available = memory.available_bytes ?? total * 0.5;
      meter.ram.push(1 - available / total);
      if (meter.ram.length > 40) meter.ram.shift();
    }
  } catch {
    /* offline sampling */
  }
}
setInterval(sampleMeter, 3000);

function drawMeter() {
  const canvas = meter.canvas;
  const ctx = canvas.getContext("2d");
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);

  const series = [
    { data: meter.ram, color: "rgba(139, 92, 246, 0.85)", label: "RAM" },
  ];
  const barWidth = w / 40;
  series.forEach((s, si) => {
    s.data.forEach((v, i) => {
      const barH = Math.max(2, v * (h - 14));
      ctx.fillStyle = s.color;
      ctx.globalAlpha = 0.35 + 0.5 * (i / Math.max(1, s.data.length));
      ctx.beginPath();
      ctx.roundRect(i * barWidth, h - barH - 12, barWidth * 0.6, barH, 2);
      ctx.fill();
    });
  });
  ctx.globalAlpha = 1;
  ctx.fillStyle = "rgba(154, 163, 199, 0.9)";
  ctx.font = "9px Segoe UI";
  ctx.fillText("RAM pressure (last 2 min)", 4, 9);
}

/* ------------------------------------------------------------
   Bubble reply helper
   ------------------------------------------------------------ */

/* The last thing the avatar said. It is kept so the bubble can come back
   when the avatar is docked again. */
let lastBubbleReply = "";

function setBubbleReply(text) {
  const bubble = $("#bubble");
  const holder = bubble.querySelector(".bubble-text");
  lastBubbleReply = String(text);
  // Built from text nodes, never innerHTML: a model reply is untrusted input.
  holder.textContent = "";
  const body = document.createElement("span");
  body.textContent = String(text).slice(0, 220);
  const tag = document.createElement("span");
  tag.style.opacity = ".6";
  tag.style.fontSize = "11px";
  tag.textContent = "— XELOXY";
  holder.appendChild(body);
  holder.appendChild(document.createElement("br"));
  holder.appendChild(tag);

  let replay = bubble.querySelector(".bubble-speak");
  if (!replay) {
    replay = document.createElement("button");
    replay.className = "bubble-speak";
    replay.type = "button";
    replay.title = "Speak this reply";
    replay.textContent = "Speak";
    replay.addEventListener("click", () => speakText(replay.dataset.text || ""));
    bubble.appendChild(replay);
  }
  replay.dataset.text = String(text);
  /* The bubble stays out of the way until there is something to say, and
     it only appears when the avatar is docked. With the face on the
     stage the transcript already carries the reply, and a bubble over
     the face would only hide it. */
  const docked = $("#view-chat")?.classList.contains("avatar-docked");
  bubble.hidden = !docked;
}

/* ------------------------------------------------------------
   Voice engine: playback with lip sync, and recording for STT
   ------------------------------------------------------------ */

const voice = {
  ctx: null,
  playing: false,
  frames: [],
  frameTimer: null,
  recorder: null,
  recorded: [],
  stream: null,
};

function voiceContext() {
  if (!voice.ctx) {
    const Ctor = window.AudioContext || window.webkitAudioContext;
    if (!Ctor) throw new Error("this browser has no Web Audio support");
    voice.ctx = new Ctor();
  }
  return voice.ctx;
}

function base64ToBytes(encoded) {
  const binary = atob(encoded);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function pcmToFloat(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const samples = new Float32Array(Math.floor(bytes.length / 2));
  for (let i = 0; i < samples.length; i += 1) {
    samples[i] = view.getInt16(i * 2, true) / 32768;
  }
  return samples;
}

function int16ToBase64(samples) {
  const bytes = new Uint8Array(samples.length * 2);
  const view = new DataView(bytes.buffer);
  for (let i = 0; i < samples.length; i += 1) view.setInt16(i * 2, samples[i], true);
  let binary = "";
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + step));
  }
  return btoa(binary);
}

/* Speak a reply. Voice is a bonus: a failure never blocks the chat. */
async function speakText(text) {
  const clean = String(text || "").trim();
  if (!clean || voice.playing) return;
  try {
    const data = await api("/api/voice/speak", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: clean }),
    });
    await playAudio(data);
  } catch (err) {
    console.warn("speak failed:", err.message);
  }
}

function playAudio(data) {
  return new Promise((resolve) => {
    const ctx = voiceContext();
    const samples = pcmToFloat(base64ToBytes(data.audio.pcm_base64));
    const buffer = ctx.createBuffer(1, samples.length, data.audio.sample_rate);
    buffer.copyToChannel(samples, 0);
    const source = ctx.createBufferSource();
    source.buffer = buffer;
    source.connect(ctx.destination);

    state.speaking = true;
    voice.playing = true;
    voice.frames = data.frames || [];
    let index = 0;
    const startedAt = ctx.currentTime;

    const step = () => {
      if (!voice.playing) return;
      const elapsed = (ctx.currentTime - startedAt) * 1000;
      while (index < voice.frames.length && voice.frames[index].time_ms <= elapsed) {
        const frame = voice.frames[index];
        avatar.three?.setMouth(frame.openness, frame.viseme);
        index += 1;
      }
      if (elapsed < data.audio.duration_ms + 150) {
        voice.frameTimer = requestAnimationFrame(step);
      } else {
        stopMouth();
        resolve();
      }
    };

    source.onended = () => {
      if (voice.playing) {
        stopMouth();
        resolve();
      }
    };
    source.start();
    step();
  });
}

function stopMouth() {
  voice.playing = false;
  state.speaking = false;
  avatar.three?.setMouth(0, "rest");
  /* The audio finished, so the speaking state is over. */
  if (avatar.state === "speaking") setAvatarState("idle");
  if (voice.frameTimer) cancelAnimationFrame(voice.frameTimer);
  voice.frameTimer = null;
}

/* Record from the microphone and hand the audio to the server STT engine. */
async function startRecording() {
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    const ctx = voiceContext();
    if (ctx.state === "suspended") await ctx.resume();
    const source = ctx.createMediaStreamSource(stream);
    const processor = ctx.createScriptProcessor(4096, 1, 1);
    const sink = ctx.createGain();
    sink.gain.value = 0;

    voice.recorded = [];
    processor.onaudioprocess = (event) => {
      const input = event.inputBuffer.getChannelData(0);
      const pcm = new Int16Array(input.length);
      for (let i = 0; i < input.length; i += 1) {
        const sample = Math.max(-1, Math.min(1, input[i]));
        pcm[i] = sample < 0 ? sample * 0x8000 : sample * 0x7fff;
      }
      voice.recorded.push(pcm);
    };

    source.connect(processor);
    processor.connect(sink);
    sink.connect(ctx.destination);
    voice.recorder = { processor, source, sink };
    voice.stream = stream;
    state.listening = true;
    setAvatarState("listening");
    setMicListening(true);
    pushActivity("mic", "blue", "<b>Listening</b> - speak, then click the mic again");
  } catch (err) {
    toast("Microphone unavailable: " + err.message, true);
    startWebSpeech();
  }
}

function stopRecording() {
  const recorder = voice.recorder;
  state.listening = false;
  if (avatar.state === "listening") setAvatarState("idle");
  setMicListening(false);
  if (!recorder) return;

  try {
    recorder.processor.disconnect();
    recorder.source.disconnect();
    recorder.sink.disconnect();
  } catch (err) {
    console.warn("recorder teardown", err);
  }
  if (voice.stream) voice.stream.getTracks().forEach((track) => track.stop());
  voice.stream = null;
  voice.recorder = null;

  const chunks = voice.recorded;
  voice.recorded = [];
  const total = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
  const rate = voice.ctx ? voice.ctx.sampleRate : 16_000;
  if (total < rate / 2) {
    toast("That was too short - hold the mic a little longer", true);
    return;
  }
  const pcm = new Int16Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    pcm.set(chunk, offset);
    offset += chunk.length;
  }
  transcribeAndSend(pcm, rate);
}

async function transcribeAndSend(pcm, sampleRate) {
  setAgentSteps([
    { text: "Transcribing", status: "active" },
    { text: "Sending to the STT engine", status: "pending" },
    { text: "Waiting for text", status: "pending" },
  ]);
  try {
    const data = await api("/api/voice/transcribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ pcm_base64: int16ToBase64(pcm), sample_rate: sampleRate }),
    });
      pushActivity("mic", "green", `<b>Heard:</b> ${escapeHtml(String(data.text).slice(0, 60))}`);
      sendChatMessage(data.text, true);
  } catch (err) {
    toast(err.message, true);
    setAgentSteps([
      { text: "Transcription failed", status: "failed" },
      { text: err.message.slice(0, 40), status: "failed" },
      { text: "Type instead", status: "pending" },
      { text: "Ready to help!", status: "pending" },
    ]);
  }
}

/* Browser speech recognition, used when no server STT voice is connected. */
function startWebSpeech() {
  if (!SpeechRecognition) {
    toast("Voice input needs a connected STT voice or the Web Speech API", true);
    return;
  }
  state.listening = true;
  setMicListening(true);
  recognition = new SpeechRecognition();
  recognition.lang = "en-US";
  recognition.interimResults = false;
  recognition.onresult = (event) => {
    const text = event.results[0][0].transcript;
    const input = $("#chat-input");
    if (input) input.value = text;
    state.listening = false;
    setMicListening(false);
    sendChatMessage(text, true);
  };
  recognition.onerror = () => {
    state.listening = false;
    setMicListening(false);
  };
  recognition.start();
}

/* ------------------------------------------------------------
   Vision: models, capture sessions, image analysis
   ------------------------------------------------------------ */

const vision = {
  models: [],
  selected: null,
  rejected: [],
  session: null,
  stream: null,
  devices: [],
  frames: [],          // base64 images waiting to be analysed
  timer: null,
  capturing: false,
};

function setCameraIndicator(active, label) {
  const el = $("#camera-indicator");
  if (!el) return;
  el.hidden = !active;
  if (active) {
    const text = $("#camera-indicator-text");
    if (text) text.textContent = label || "Camera active";
  }
}

async function refreshVisionModels() {
  try {
    const data = await api("/api/vision/models");
    vision.models = data.candidates || [];
    vision.selected = data.selected || null;
    vision.rejected = data.rejected || [];
  } catch (err) {
    toast(err.message, true);
  }
}

async function refreshCaptureState() {
  try {
    const data = await api("/api/vision/capture");
    vision.devices = data.devices || [];
    vision.capturing = !!data.active;
    setCameraIndicator(vision.capturing, "Capture active");
  } catch (err) {
    /* the capture endpoint is optional; stay quiet */
  }
}

function bytesToBase64(bytes) {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

async function canvasToBase64(canvas) {
  const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) return null;
  const buffer = await blob.arrayBuffer();
  return bytesToBase64(new Uint8Array(buffer));
}

function stopVisionStream() {
  if (vision.timer) {
    clearInterval(vision.timer);
    vision.timer = null;
  }
  if (vision.stream) {
    vision.stream.getTracks().forEach((track) => track.stop());
    vision.stream = null;
  }
  vision.capturing = false;
  setCameraIndicator(false);
  if (vision.session) {
    api("/api/vision/capture", {
      method: "POST",
      body: JSON.stringify({ action: "stop", session_id: vision.session.id }),
    }).catch(() => {});
    vision.session = null;
  }
}

async function startCaptureSession(source, mode, deviceId) {
  const body = {
    action: "start",
    source,
    mode,
    device_id: deviceId || null,
    destination: "local-only",
    retention: "ephemeral",
    max_duration_s: 60,
  };
  const data = await api("/api/vision/capture", { method: "POST", body: JSON.stringify(body) });
  vision.session = data.session;
  return data.session;
}

async function captureCameraFrame() {
  if (!vision.stream) return null;
  const video = document.createElement("video");
  video.srcObject = vision.stream;
  video.muted = true;
  await video.play().catch(() => {});
  const canvas = document.createElement("canvas");
  canvas.width = video.videoWidth || 640;
  canvas.height = video.videoHeight || 480;
  const ctx = canvas.getContext("2d");
  ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
  video.pause();
  return canvasToBase64(canvas);
}

async function captureScreenFrame() {
  if (!vision.stream) return null;
  const video = document.createElement("video");
  video.srcObject = vision.stream;
  video.muted = true;
  await video.play().catch(() => {});
  const canvas = document.createElement("canvas");
  canvas.width = video.videoWidth || 1280;
  canvas.height = video.videoHeight || 720;
  const ctx = canvas.getContext("2d");
  ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
  video.pause();
  return canvasToBase64(canvas);
}

async function startCamera(deviceId) {
  if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
    toast("This browser cannot open a camera", true);
    return;
  }
  try {
    const constraints = {
      video: deviceId ? { deviceId: { exact: deviceId } } : true,
      audio: false,
    };
    vision.stream = await navigator.mediaDevices.getUserMedia(constraints);
  } catch (err) {
    toast(`Camera permission was not granted (${err.name || err.message})`, true);
    return;
  }
  await startCaptureSession("camera", "snapshot", deviceId);
  const frame = await captureCameraFrame();
  if (frame) {
    vision.frames.push(frame);
    toast("Camera frame captured");
  }
  stopVisionStream();
}

async function startScreen() {
  if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) {
    toast("This browser cannot capture the screen", true);
    return;
  }
  try {
    vision.stream = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: false });
  } catch (err) {
    toast(`Screen capture was not allowed (${err.name || err.message})`, true);
    return;
  }
  await startCaptureSession("screen", "snapshot", null);
  const frame = await captureScreenFrame();
  if (frame) {
    vision.frames.push(frame);
    toast("Screen frame captured");
  }
  stopVisionStream();
}

async function listCameraDevices() {
  if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) return [];
  const devices = await navigator.mediaDevices.enumerateDevices();
  return devices
    .filter((device) => device.kind === "videoinput")
    .map((device, index) => ({
      id: device.deviceId,
      label: device.label || `Camera ${index + 1}`,
      kind: "camera",
    }));
}

async function analyzeImages(prompt) {
  if (!vision.frames.length) {
    toast("Capture or upload an image first", true);
    return;
  }
  const body = {
    prompt: prompt || "Describe what you see in this image.",
    images: vision.frames,
    model_id: vision.selected ? vision.selected.model_id : null,
    source: "xeloxy-ui",
  };
  try {
    const data = await api("/api/vision/analyze", { method: "POST", body: JSON.stringify(body) });
    modal.open(
      `Vision — ${data.model_id}`,
      `<div class="vision-result">${escapeHtml(data.text)}</div>
       <p class="section-note">${data.images_used} image(s), ${data.image_bytes} bytes,
       ${data.transmitted ? "sent to the provider" : "kept on this machine"}.</p>`,
    );
  } catch (err) {
    toast(err.message, true);
  }
}

async function openVision() {
  await refreshVisionModels();
  await refreshCaptureState();
  const devices = await listCameraDevices();

  const modelRows = vision.models.length
    ? vision.models
        .map(
          (m) => `<div class="voice-row">
            <div class="v-meta"><strong>${escapeHtml(m.display_name)}</strong>
              <span class="v-sub">${escapeHtml(m.model_id)} · score ${m.score.toFixed(2)} ·
              ${m.local ? "local" : "cloud"}</span>
            </div>
            ${vision.selected && vision.selected.model_id === m.model_id ? '<span class="v-badge local">selected</span>' : ""}
          </div>`,
        )
        .join("")
    : '<p class="section-note">No usable vision model. Connect a provider that declares image input support.</p>';

  const rejected = vision.rejected.length
    ? `<p class="section-note">Not usable: ${vision.rejected
        .slice(0, 6)
        .map((r) => `${escapeHtml(r.model_id)} (${escapeHtml(r.reason)})`)
        .join("; ")}</p>`
    : "";

  const deviceOptions = devices.length
    ? devices
        .map(
          (d) =>
            `<option value="${escapeHtml(d.id)}">${escapeHtml(d.label)}</option>`,
        )
        .join("")
    : '<option value="">No camera detected</option>';

  modal.open(
    "Vision",
    `<div class="vision-grid">
      <section class="vision-block">
        <h3>Vision models</h3>
        ${modelRows}
        ${rejected}
      </section>
      <section class="vision-block">
        <h3>Capture</h3>
        <p class="section-note">Capture is off until you start it. Frames stay on this machine unless you analyse them.</p>
        <label class="vision-label" for="vision-device">Camera</label>
        <select id="vision-device" class="vision-select">${deviceOptions}</select>
        <div class="vision-actions">
          <button class="connect-btn" id="vision-camera">Open camera</button>
          <button class="connect-btn" id="vision-screen">Capture screen</button>
          <button class="connect-btn" id="vision-upload">Upload image</button>
          <button class="connect-btn danger" id="vision-stop">Stop capture</button>
        </div>
        <input type="file" id="vision-file" accept="image/*" hidden />
        <p class="section-note" id="vision-frames">0 frame(s) ready</p>
      </section>
      <section class="vision-block">
        <h3>Analyse</h3>
        <input id="vision-prompt" class="vision-select" type="text" placeholder="What should XELOXY look for?" />
        <div class="vision-actions">
          <button class="connect-btn" id="vision-analyze">Analyse images</button>
        </div>
      </section>
    </div>`,
  );

  const updateFrameCount = () => {
    const el = $("#vision-frames");
    if (el) el.textContent = `${vision.frames.length} frame(s) ready`;
  };
  updateFrameCount();

  const device = $("#vision-device");
  const cameraBtn = $("#vision-camera");
  const screenBtn = $("#vision-screen");
  const uploadBtn = $("#vision-upload");
  const stopBtn = $("#vision-stop");
  const fileInput = $("#vision-file");
  const analyzeBtn = $("#vision-analyze");
  const promptInput = $("#vision-prompt");

  if (cameraBtn) {
    cameraBtn.addEventListener("click", async () => {
      await startCamera(device ? device.value : null);
      updateFrameCount();
    });
  }
  if (screenBtn) {
    screenBtn.addEventListener("click", async () => {
      await startScreen();
      updateFrameCount();
    });
  }
  if (uploadBtn && fileInput) {
    uploadBtn.addEventListener("click", () => fileInput.click());
    fileInput.addEventListener("change", async () => {
      const file = fileInput.files && fileInput.files[0];
      if (!file) return;
      const buffer = await file.arrayBuffer();
      vision.frames.push(bytesToBase64(new Uint8Array(buffer)));
      updateFrameCount();
      toast(`${file.name} attached`);
    });
  }
  if (stopBtn) {
    stopBtn.addEventListener("click", () => {
      stopVisionStream();
      updateFrameCount();
      toast("Capture stopped");
    });
  }
  if (analyzeBtn) {
    analyzeBtn.addEventListener("click", async () => {
      await analyzeImages(promptInput ? promptInput.value : "");
    });
  }
}

$("#vision-selector")?.addEventListener("click", () => openVision());

/* ------------------------- connectors ------------------------- */

const connectors = {
  list: [],
  slack: { scopes: [], minimum: [], write: [], app_configured: false },
};

async function refreshConnectors() {
  try {
    const data = await api("/api/connectors");
    connectors.list = data.connectors || [];
  } catch (err) {
    connectors.list = [];
  }
}

async function refreshSlackScopes() {
  try {
    const data = await api("/api/connectors/slack/scopes");
    connectors.slack = {
      scopes: data.scopes || [],
      minimum: data.minimum || [],
      write: data.write || [],
      app_configured: !!data.app_configured,
    };
  } catch (err) {
    connectors.slack = { scopes: [], minimum: [], write: [], app_configured: false };
  }
}

function connectorKindLabel(kind) {
  return kind === "native_oauth" ? "Native OAuth" : "MCP server";
}

/* ------------------------------------------------------------
   Custom MCP servers
   ------------------------------------------------------------ */

const mcp = {
  servers: [],
  permissions: [],
  networkPolicies: [],
};

async function refreshMcpServers() {
  try {
    const data = await api("/api/mcp/servers");
    mcp.servers = data.servers || [];
  } catch (err) {
    mcp.servers = [];
  }
  renderMcpTag();
}

/* The card says how many MCP servers are running right now. It never
   claims "Active" when nothing is connected. */
function renderMcpTag() {
  const tag = $("#mcp-active");
  if (!tag) return;
  const running = mcp.servers.filter((s) => s.running).length;
  const configured = mcp.servers.length;
  if (running > 0) {
    tag.textContent = `${running} running`;
    tag.classList.remove("idle");
  } else if (configured > 0) {
    tag.textContent = "None running";
    tag.classList.add("idle");
  } else {
    tag.textContent = "None connected";
    tag.classList.add("idle");
  }
}

async function refreshMcpPermissions() {
  try {
    const data = await api("/api/mcp/permissions");
    mcp.permissions = data.permissions || [];
    mcp.networkPolicies = data.network_policies || [];
  } catch (err) {
    mcp.permissions = [];
    mcp.networkPolicies = [];
  }
}

/* One row per configured server.

   The columns are the ones the mockup shows: Name, Type, Status and the one
   action that makes sense for that state. The status comes from the
   supervisor, and the wording is plain: the raw error belongs in the
   details, not in the table. */
function mcpServerRow(server) {
  const state = server.state || "idle";
  const detail = server.state_detail || server.problem || "";
  const reason = server.state_reason || "";

  const dotClass = {
    connected: "ok",
    starting: "warn",
    needs_sign_in: "warn",
    failed: "bad",
  }[state] || "idle";

  const typeLabel = server.transport === "stdio" ? "Local process" : "Remote (URL)";

  /* The status reads in plain words. Nothing here says "HTTP 401" or shows
     a URL; that is what the details are for. */
  let statusText;
  if (state === "connected") statusText = "Connected";
  else if (state === "starting") statusText = "Starting";
  else if (state === "needs_sign_in") statusText = "Needs sign-in";
  else if (state === "failed") statusText = "Could not reach the server";
  else statusText = "Not started";

  /* The action depends on what the person can do about the state. */
  let actions;
  if (state === "connected") {
    actions = `<button class="connect-btn" data-mcp-toggle="${escapeHtml(server.id)}">Disable</button>
      <button class="connect-btn" data-mcp-details="${escapeHtml(server.id)}">Details</button>`;
  } else if (state === "needs_sign_in") {
    actions = `<button class="connect-btn primary" data-mcp-signin="${escapeHtml(server.id)}">Sign in</button>
      <button class="connect-btn" data-mcp-details="${escapeHtml(server.id)}">Details</button>`;
  } else if (state === "failed") {
    actions = `<button class="connect-btn" data-mcp-retry="${escapeHtml(server.id)}">Retry</button>
      <button class="connect-btn" data-mcp-details="${escapeHtml(server.id)}">Details</button>`;
  } else if (state === "starting") {
    actions = `<span class="v-sub">Starting</span>`;
  } else {
    actions = `<button class="connect-btn" data-mcp-toggle="${escapeHtml(server.id)}">${
      server.enabled ? "Start" : "Enable"
    }</button>`;
  }

  /* The private address rule is on by default. A server that waits for the
     person to allow its address says so, and offers the one action that
     allows it. */
  const needsAddress = reason === "this address is on a private network";
  const allowAddress = needsAddress
    ? `<button class="connect-btn" data-mcp-allow-address="${escapeHtml(server.id)}">Allow this address</button>`
    : "";

  const networkLine = server.transport === "stdio"
    ? "No network access"
    : server.allowed_host
      ? `Only ${escapeHtml(server.allowed_host)}`
      : "No network access";

  const privateLabel = server.private_network_allowed
    ? `<span class="v-badge warn">Private network allowed</span>`
    : "";

  const permissionBoxes = (mcp.permissions || [])
    .map(
      (p) => `<label class="mcp-check">
        <input type="checkbox" name="mcp-detail-permission" value="${escapeHtml(p.id)}"
          data-mcp-permission-for="${escapeHtml(server.id)}"
          ${(server.permissions || []).includes(p.id) ? "checked" : ""} />
        <span>${escapeHtml(p.label)}</span>
      </label>`,
    )
    .join("");

  const detailRow = `<tr class="mcp-detail" data-mcp-detail-for="${escapeHtml(server.id)}" hidden>
      <td colspan="4">
        <div class="mcp-detail-body">
          <div class="mcp-detail-line"><strong>Status</strong><span>${escapeHtml(statusText)}</span></div>
          <div class="mcp-detail-line"><strong>Reason</strong><span>${escapeHtml(
            detail || "The supervisor did not say why.",
          )}</span></div>
          <div class="mcp-detail-line"><strong>Type</strong><span>${escapeHtml(typeLabel)}</span></div>
          <div class="mcp-detail-line"><strong>Network</strong><span>${networkLine}</span> ${privateLabel}</div>
          ${
            server.url
              ? `<div class="mcp-detail-line"><strong>URL</strong><span>${escapeHtml(
                  server.url,
                )}</span></div>`
              : ""
          }
          ${
            server.command
              ? `<div class="mcp-detail-line"><strong>Command</strong><span>${escapeHtml(
                  server.command.command,
                )}${server.command.args?.length ? " " + escapeHtml(server.command.args.join(" ")) : ""}</span></div>`
              : ""
          }
          ${
            server.transport === "stdio"
              ? ""
              : `<div class="mcp-detail-section">
                  <div class="mcp-detail-section-head">Sign-in</div>
                  <div class="mcp-detail-line"><span>${escapeHtml(
                    server.has_token
                      ? `An access token is stored (${server.token_hint}).`
                      : "No access token is stored.",
                  )}</span></div>
                  <div class="mcp-token-row">
                    <input class="mcp-input" type="password" placeholder="Paste an access token"
                      data-mcp-token-for="${escapeHtml(server.id)}" autocomplete="off" />
                    <button class="connect-btn" data-mcp-save-token="${escapeHtml(server.id)}">Save token</button>
                  </div>
                  <p class="section-note">The token is stored in the protected vault on this device. It is never written to the server list, a chat or a project file.</p>
                </div>`
          }
          <div class="mcp-detail-section">
            <div class="mcp-detail-section-head">Permissions</div>
            <div class="mcp-permissions">${
              permissionBoxes || '<span class="v-sub">No permissions are known.</span>'
            }</div>
            <p class="section-note">These are what the server asks for. They are checked against each tool call, and the approval gate asks before one is used. A local server is not put in a sandbox: its process runs with your account.</p>
          </div>
          <div class="mcp-detail-actions">
            ${allowAddress}
            <button class="connect-btn danger" data-mcp-remove="${escapeHtml(server.id)}">Remove</button>
          </div>
        </div>
      </td>
    </tr>`;

  return `<tr data-mcp-row="${escapeHtml(server.id)}">
      <td class="mcp-name" title="${escapeHtml(server.name)}"><span>${escapeHtml(server.name)}</span></td>
      <td class="mcp-type" title="${escapeHtml(typeLabel)}"><span>${escapeHtml(typeLabel)}</span></td>
      <td class="mcp-status"><span class="status-dot ${dotClass}"></span><span class="mcp-status-text">${escapeHtml(statusText)}</span></td>
      <td class="mcp-action">${actions}</td>
    </tr>${detailRow}`;
}

/* The table the mockup shows. The supervisor is the only source of the
   rows, so an empty table means there is nothing configured. */
function mcpTableHtml() {
  if (!mcp.servers.length) {
    return `<div class="mcp-empty">
        <p>No MCP servers are configured yet.</p>
        <p class="section-note">Add one with the panel on the right. Every new server starts with no shell, no file writes and no network grants.</p>
      </div>`;
  }
  const rows = mcp.servers.map(mcpServerRow).join("");
  return `<table class="mcp-table">
      <thead>
        <tr><th class="col-name">Name</th><th class="col-type">Type</th><th class="col-status">Status</th><th class="col-action"><span class="sr-only">Action</span></th></tr>
      </thead>
      <tbody>${rows}</tbody>
    </table>`;
}

/* The add-server side sheet.

   The sheet follows the mockup: a name, a segmented choice between a remote
   endpoint and a local process, only the fields that choice needs, one
   collapsed section for a remote server, and the three actions that finish
   the job. The permissions and the network are the app's safe defaults, not
   something the form asks for. */
function mcpSheetHtml() {
  return `<div class="mcp-sheet-inner">
      <div class="mcp-sheet-title">
        <h3>Add MCP server</h3>
      </div>

      <div class="mcp-sheet-body">
        <label class="mcp-label" for="mcp-name">Name</label>
        <input id="mcp-name" class="mcp-input" type="text" placeholder="e.g. files" />

        <span class="mcp-label">Type</span>
        <div class="segmented" id="mcp-type" role="radiogroup" aria-label="Server type">
          <button type="button" class="seg active" data-mcp-type="remote" role="radio" aria-checked="true">Remote (URL)</button>
          <button type="button" class="seg" data-mcp-type="local" role="radio" aria-checked="false">Local process</button>
        </div>

        <div id="mcp-remote-fields">
          <label class="mcp-label" for="mcp-url">Server URL</label>
          <input id="mcp-url" class="mcp-input" type="text" placeholder="https://example.com/mcp" />

          <p class="section-note mcp-hint">If this server needs a sign-in, open the section below before adding it.</p>
          <details class="mcp-collapse" id="mcp-oauth">
            <summary>OAuth on this device<span class="chev">+</span></summary>
            <div class="mcp-collapse-body">
              <label class="mcp-label" for="mcp-token">Access token</label>
              <input id="mcp-token" class="mcp-input" type="password" placeholder="Paste the token" autocomplete="off" />
              <p class="section-note">A pasted token is stored in the protected vault on this device and sent with every request. It is never written to the server list, a chat or a project file.</p>
              <p class="section-note">The browser sign-in flow, with client registration and token refresh, is not built yet. It belongs to WP-C.</p>
            </div>
          </details>
        </div>

        <div id="mcp-local-fields" hidden>
          <label class="mcp-label" for="mcp-command">Command</label>
          <input id="mcp-command" class="mcp-input" type="text" placeholder="npx -y @modelcontextprotocol/server-filesystem" />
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

/* A screen renders into its own view, not into a dialog. The dialogs are
   for the short tasks: a picker, a confirmation, a card editor. */
function renderView(view, html) {
  const body = $(`#view-${view}-body`) || $(`#${view}-body`);
  if (!body) return;
  body.innerHTML = html;
}

async function openMcpManager() {
  await Promise.all([refreshMcpServers(), refreshMcpPermissions()]);

  renderView(
    "mcp",
    `<div class="mcp-layout">
      <div class="mcp-main">
        <header class="view-head mcp-head">
          <div>
            <h2>Tools &amp; MCP</h2>
            <p class="section-note">Only servers reported by the supervisor appear here.</p>
          </div>
          <button class="connect-btn primary" id="mcp-add-top">Add server</button>
        </header>
        ${mcpTableHtml()}
      </div>
      <aside class="mcp-sheet" id="mcp-sheet" aria-label="Add MCP server">
        ${mcpSheetHtml()}
      </aside>
    </div>`,
  );

  /* The type is a segmented choice, not a dropdown. */
  const typeGroup = $("#mcp-type");
  const remoteFields = $("#mcp-remote-fields");
  const localFields = $("#mcp-local-fields");
  const url = $("#mcp-url");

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

  /* The body of the sheet is what the actions read.

     A local server is one command line. It is split here into the command
     and its arguments, and the registry keeps them apart. */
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

  /* Test connection. The supervisor performs the handshake against a
     throwaway actor; nothing is added to the registry. */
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
          /* The sign-in section opens by itself, because the person has to
             use it now. */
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
  });

  $("#mcp-add-top")?.addEventListener("click", () => {
    $("#mcp-name")?.focus();
    $("#mcp-name")?.scrollIntoView({ block: "center" });
  });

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
      /* The access token, when there is one, goes to the vault before the
         server is added, so the very first handshake can use it. */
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

  /* The Details action opens the reason the supervisor gave. */
  $$("[data-mcp-details]").forEach((button) => {
    button.addEventListener("click", () => {
      const row = document.querySelector(
        `[data-mcp-detail-for="${CSS.escape(button.dataset.mcpDetails)}"]`,
      );
      if (row) row.hidden = !row.hidden;
    });
  });

  /* Sign in opens the sign-in section of that server's details. */
  $$("[data-mcp-signin]").forEach((button) => {
    button.addEventListener("click", () => {
      const id = button.dataset.mcpSignin;
      const row = document.querySelector(`[data-mcp-detail-for="${CSS.escape(id)}"]`);
      if (row) row.hidden = false;
      const field = document.querySelector(`[data-mcp-token-for="${CSS.escape(id)}"]`);
      if (field) {
        field.focus();
        field.scrollIntoView({ block: "center" });
      }
    });
  });

  /* The token is written to the vault and the server is asked again. */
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

  /* Allowing one address is an explicit act, and it applies to that server
     only. */
  $$("[data-mcp-allow-address]").forEach((button) => {
    button.addEventListener("click", async () => {
      const id = button.dataset.mcpAllowAddress;
      button.disabled = true;
      try {
        const result = await api("/api/mcp/servers/allow-address", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id }),
        });
        toast(result.message || "The address is allowed.");
        await openMcpManager();
      } catch (err) {
        toast(err.message, true);
        button.disabled = false;
      }
    });
  });

  /* The permissions a server asks for can be changed later. */
  $$("[data-mcp-permission-for]").forEach((box) => {
    box.addEventListener("change", async () => {
      const id = box.dataset.mcpPermissionFor;
      const server = mcp.servers.find((s) => s.id === id);
      if (!server) return;
      const wanted = $$(
        `[data-mcp-permission-for="${CSS.escape(id)}"]:checked`,
      ).map((element) => element.value);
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

  /* Retry asks the supervisor to start the server again. */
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
      const server = mcp.servers.find((s) => s.id === id);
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
      const server = mcp.servers.find((s) => s.id === id);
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
        /* The token goes with the server. */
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
   The board
   ------------------------------------------------------------ */

const board = {
  columns: [],
  cards: [],
};

async function refreshBoard() {
  try {
    const data = await api("/api/board");
    board.columns = data.columns || [];
    board.cards = data.cards || [];
  } catch (err) {
    board.columns = [];
    board.cards = [];
  }
}

function boardCardHtml(card) {
  const labels = (card.labels || [])
    .map((label) => `<span class="p-tag">${escapeHtml(label)}</span>`)
    .join("");
  const priorityClass =
    card.priority === "urgent" || card.priority === "high"
      ? "high"
      : card.priority === "normal"
        ? "medium"
        : "low";
  const assignee = card.assignee
    ? `<span class="board-card-meta-item">${escapeHtml(card.assignee)}</span>`
    : "";
  return `<article class="board-card" draggable="true" data-card-id="${escapeHtml(card.id)}">
    <div class="board-card-title">${escapeHtml(card.title)}</div>
    <div class="board-card-meta">
      <span class="prio ${priorityClass}">${escapeHtml(card.priority_label || card.priority)}</span>
      ${assignee}
    </div>
    ${labels ? `<div class="p-tags">${labels}</div>` : ""}
  </article>`;
}

function boardColumnHtml(column) {
  const cards = board.cards.filter((card) => card.column === column.id);
  const body = cards.length
    ? cards.map(boardCardHtml).join("")
    : '<p class="board-empty">Nothing here yet.</p>';
  return `<section class="board-col" data-column-id="${escapeHtml(column.id)}">
    <header class="board-col-head">
      <strong>${escapeHtml(column.title)}</strong>
      <span class="board-col-count">${cards.length}</span>
    </header>
    <div class="board-cards" data-drop-column="${escapeHtml(column.id)}">${body}</div>
    <button class="board-add" data-add-to="${escapeHtml(column.id)}">+ Add card</button>
  </section>`;
}

async function openBoard() {
  await refreshBoard();

  const columns = board.columns
    .map(boardColumnHtml)
    .join("");

  renderView(
    "board",
    `<header class="view-head">
       <h2>Board</h2>
       <p class="section-note">Cards are stored on this machine and survive a restart. Drag a card to another column to move it.</p>
     </header>
     <div class="board" id="board">${columns}</div>
     <div class="vision-actions">
       <input id="board-new-column" class="vision-select" type="text" placeholder="New column name" />
       <button class="connect-btn" id="board-add-column">Add column</button>
     </div>`,
  );

  wireBoard();
}

function wireBoard() {
  // -- drag and drop ------------------------------------------------
  let draggedId = null;

  $$(".board-card").forEach((card) => {
    card.addEventListener("dragstart", (e) => {
      draggedId = card.dataset.cardId;
      card.classList.add("dragging");
      e.dataTransfer.effectAllowed = "move";
      // Firefox refuses to start a drag without data.
      e.dataTransfer.setData("text/plain", draggedId);
    });
    card.addEventListener("dragend", () => {
      draggedId = null;
      card.classList.remove("dragging");
      $$(".board-col").forEach((col) => col.classList.remove("drop-target"));
    });
    card.addEventListener("click", () => openCardEditor(card.dataset.cardId));
  });

  $$("[data-drop-column]").forEach((zone) => {
    zone.addEventListener("dragover", (e) => {
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      zone.closest(".board-col")?.classList.add("drop-target");
    });
    zone.addEventListener("dragleave", () => {
      zone.closest(".board-col")?.classList.remove("drop-target");
    });
    zone.addEventListener("drop", async (e) => {
      e.preventDefault();
      zone.closest(".board-col")?.classList.remove("drop-target");
      const id = draggedId || e.dataTransfer.getData("text/plain");
      const column = zone.dataset.dropColumn;
      if (!id || !column) return;
      const card = board.cards.find((c) => c.id === id);
      if (!card || card.column === column) return;
      try {
        await api("/api/board/cards/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, column }),
        });
        await openBoard();
      } catch (err) {
        toast(err.message, true);
      }
    });
  });

  // -- add a card ----------------------------------------------------
  $$("[data-add-to]").forEach((button) => {
    button.addEventListener("click", () => openCardEditor(null, button.dataset.addTo));
  });

  // -- add a column --------------------------------------------------
  const addColumn = $("#board-add-column");
  if (addColumn) {
    addColumn.addEventListener("click", async () => {
      const input = $("#board-new-column");
      const title = input.value.trim();
      if (!title) return;
      try {
        await api("/api/board/columns", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ title }),
        });
        await openBoard();
      } catch (err) {
        toast(err.message, true);
      }
    });
  }
}

/* The card editor. With no id it creates a card; with one it edits it. */
function openCardEditor(id, column) {
  const card = id ? board.cards.find((c) => c.id === id) : null;
  const targetColumn = card?.column || column || board.columns[0]?.id || "backlog";
  const columnOptions = board.columns
    .map(
      (c) =>
        `<option value="${escapeHtml(c.id)}"${c.id === targetColumn ? " selected" : ""}>${escapeHtml(
          c.title,
        )}</option>`,
    )
    .join("");

  const priorityOptions = ["low", "normal", "high", "urgent"]
    .map(
      (p) =>
        `<option value="${p}"${p === (card?.priority || "normal") ? " selected" : ""}>${p}</option>`,
    )
    .join("");

  modal.open(
    card ? "Edit card" : "New card",
    `<div class="vision-block">
      <label class="vision-label" for="card-title">Title</label>
      <input id="card-title" class="vision-select" type="text" value="${escapeHtml(card?.title || "")}" />
      <label class="vision-label" for="card-body">Details</label>
      <textarea id="card-body" class="vision-select" rows="4">${escapeHtml(card?.body || "")}</textarea>
      <label class="vision-label" for="card-column">Column</label>
      <select id="card-column" class="vision-select">${columnOptions}</select>
      <label class="vision-label" for="card-priority">Priority</label>
      <select id="card-priority" class="vision-select">${priorityOptions}</select>
      <label class="vision-label" for="card-labels">Labels</label>
      <input id="card-labels" class="vision-select" type="text" value="${escapeHtml(
        (card?.labels || []).join(", "),
      )}" placeholder="backend, release" />
      <label class="vision-label" for="card-assignee">Owner</label>
      <input id="card-assignee" class="vision-select" type="text" value="${escapeHtml(
        card?.assignee || "",
      )}" />
      <div class="vision-actions">
        <button class="connect-btn" id="card-save">${card ? "Save" : "Add card"}</button>
        ${
          card
            ? '<button class="connect-btn danger" id="card-delete">Delete</button>'
            : ""
        }
        <button class="connect-btn" id="card-cancel">Cancel</button>
      </div>
      <p class="section-note" id="card-note"></p>
    </div>`,
  );

  /* Cancelling closes the dialog and puts the board back as it was. */
  $("#card-cancel").addEventListener("click", () => {
    modal.close();
    openBoard();
  });

  $("#card-save").addEventListener("click", async () => {
    const note = $("#card-note");
    const title = $("#card-title").value.trim();
    if (!title) {
      if (note) note.textContent = "Give the card a title.";
      return;
    }
    const labels = $("#card-labels")
      .value.split(",")
      .map((value) => value.trim())
      .filter(Boolean);
    const body = {
      title,
      body: $("#card-body").value,
      column: $("#card-column").value,
      priority: $("#card-priority").value,
      labels,
      assignee: $("#card-assignee").value.trim(),
    };

    try {
      if (card) {
        await api("/api/board/cards/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id: card.id, ...body }),
        });
      } else {
        await api("/api/board/cards", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
        });
      }
      modal.close();
      await openBoard();
    } catch (err) {
      if (note) note.textContent = err.message;
      toast(err.message, true);
    }
  });

  const remove = $("#card-delete");
  if (remove) {
    remove.addEventListener("click", async () => {
      try {
        await api("/api/board/cards/remove", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id: card.id }),
        });
        modal.close();
        await openBoard();
      } catch (err) {
        toast(err.message, true);
      }
    });
  }
}

async function openConnectors(focus) {
  await refreshConnectors();
  await refreshSlackScopes();

  const rows = connectors.list.length
    ? connectors.list
        .map((c) => {
          const scopeTags = (c.scopes || [])
            .map((s) => `<span class="p-tag">${escapeHtml(s)}</span>`)
            .join("");
          const kindBadge =
            c.kind === "native_oauth"
              ? '<span class="v-badge local">Native OAuth</span>'
              : '<span class="v-badge">MCP server</span>';
          const healthBadge = c.health
            ? `<span class="v-badge ${c.health === "healthy" ? "local" : ""}">${escapeHtml(c.health)}</span>`
            : "";
          const permission = c.permission_status
            ? `<span class="v-sub">permission: ${escapeHtml(c.permission_status)}</span>`
            : "";
          return `<div class="voice-row connector-row">
            <div class="v-meta">
              <strong>${escapeHtml(c.name)}</strong>
              <span class="v-sub">${escapeHtml(connectorKindLabel(c.kind))}${
                c.workspace ? " · " + escapeHtml(c.workspace) : ""
              }</span>
              ${c.detail ? `<span class="v-sub">${escapeHtml(c.detail)}</span>` : ""}
              ${permission}
              ${scopeTags ? `<div class="p-tags">${scopeTags}</div>` : ""}
            </div>
            <div class="connector-badges">${kindBadge}${healthBadge}</div>
          </div>`;
        })
        .join("")
    : '<p class="section-note">No connectors are configured yet.</p>';

  const slack = connectors.list.find((c) => c.id === "slack");
  const slackConnected = !!(slack && slack.connected);

  const scopeRows = (connectors.slack.scopes || [])
    .map(
      (s) => `<div class="voice-row">
        <div class="v-meta"><strong>${escapeHtml(s.title)}</strong>
        <span class="v-sub">${escapeHtml(s.description)}</span></div>
        <span class="v-badge ${s.granted ? "local" : ""}">${escapeHtml(s.id)}</span>
      </div>`,
    )
    .join("");

  const slackBlock = slackConnected
    ? `<section class="vision-block">
        <h3>Slack — native OAuth</h3>
        <p class="section-note">Connected to ${escapeHtml(slack.workspace || "a workspace")}. Sending a message always needs an explicit approval.</p>
        <div class="vision-actions">
          <button class="connect-btn" id="slack-channels">Load channels</button>
          <button class="connect-btn danger" id="slack-disconnect">Disconnect</button>
        </div>
        <div id="slack-channels-list"></div>
        <label class="vision-label" for="slack-channel">Channel</label>
        <input id="slack-channel" class="vision-select" type="text" placeholder="C0123456789" />
        <label class="vision-label" for="slack-message">Message</label>
        <input id="slack-message" class="vision-select" type="text" placeholder="What should XELOXY post?" />
        <div class="vision-actions">
          <button class="connect-btn" id="slack-send">Approve & send</button>
        </div>
      </section>`
    : `<section class="vision-block">
        <h3>Slack — native OAuth</h3>
        <p class="section-note">XELOXY runs Slack's OAuth 2.0 installation flow itself. The token is stored in the Windows credential vault, never on disk.</p>
        <label class="vision-label" for="slack-client-id">Client ID</label>
        <input id="slack-client-id" class="vision-select" type="text" placeholder="1234567890.1234567890" />
        <label class="vision-label" for="slack-client-secret">Client secret</label>
        <input id="slack-client-secret" class="vision-select" type="password" placeholder="stored in the OS vault" />
        <label class="vision-label" for="slack-redirect">Redirect URI</label>
        <input id="slack-redirect" class="vision-select" type="text" placeholder="http://127.0.0.1:8080/api/connectors/slack/callback" />
        <div class="vision-actions">
          <button class="connect-btn" id="slack-save-app">Save application</button>
          <button class="connect-btn" id="slack-request">Request access</button>
        </div>
        <p class="section-note" id="slack-authorize-note"></p>
      </section>`;

  modal.open(
    "Connectors",
    `<p class="section-note">Native OAuth connectors are authenticated by XELOXY itself. MCP servers are third-party processes or endpoints — they are labelled separately and never presented as native connectors.</p>
     <div class="vision-grid">
       <section class="vision-block">
         <h3>Installed connectors</h3>
         ${rows}
       </section>
       ${slackBlock}
       <section class="vision-block">
         <h3>Slack scopes</h3>
         <p class="section-note">These are the scopes XELOXY knows about. The minimum request is read-only; sending and uploading are optional and always approval-gated.</p>
         ${scopeRows}
       </section>
     </div>`,
  );

  const saveAppBtn = $("#slack-save-app");
  if (saveAppBtn) {
    saveAppBtn.addEventListener("click", async () => {
      try {
        await api("/api/connectors/slack/configure", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            client_id: $("#slack-client-id").value.trim(),
            client_secret: $("#slack-client-secret").value,
            redirect_uri: $("#slack-redirect").value.trim(),
          }),
        });
        toast("Slack application saved to the OS vault");
        await refreshSlackScopes();
      } catch (err) {
        toast(err.message, true);
      }
    });
  }

  const requestBtn = $("#slack-request");
  if (requestBtn) {
    requestBtn.addEventListener("click", async () => {
      try {
        const data = await api("/api/connectors/slack/authorize", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ extra_scopes: [] }),
        });
        const note = $("#slack-authorize-note");
        if (note) {
          note.textContent = "Open the authorisation page, then paste the code back here.";
        }
        window.open(data.authorize_url, "_blank", "noopener");
        const code = window.prompt("Paste the authorisation code Slack gave you:");
        if (!code) return;
        const result = await api("/api/connectors/slack/callback", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ code: code.trim() }),
        });
        toast(`Slack connected to ${result.workspace}`);
        await openConnectors(focus);
      } catch (err) {
        toast(err.message, true);
      }
    });
  }

  const channelsBtn = $("#slack-channels");
  if (channelsBtn) {
    channelsBtn.addEventListener("click", async () => {
      try {
        const data = await api("/api/connectors/slack/channels");
        const list = $("#slack-channels-list");
        if (list) {
          list.innerHTML = (data.channels || [])
            .map(
              (c) =>
                `<div class="voice-row"><div class="v-meta"><strong>${escapeHtml(c.name)}</strong><span class="v-sub">${escapeHtml(c.id)}${
                  c.is_private ? " · private" : ""
                }</span></div></div>`,
            )
            .join("");
        }
      } catch (err) {
        toast(err.message, true);
      }
    });
  }

  const sendBtn = $("#slack-send");
  if (sendBtn) {
    sendBtn.addEventListener("click", async () => {
      try {
        const result = await api("/api/connectors/slack/message", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            channel: $("#slack-channel").value.trim(),
            text: $("#slack-message").value,
            approved: true,
          }),
        });
        toast("Message posted to Slack");
        if (result && result.message) {
          pushActivity("✣", "purple", `<b>Posted to Slack:</b> ${escapeHtml(result.message.text || "")}`);
        }
      } catch (err) {
        toast(err.message, true);
      }
    });
  }

  const disconnectBtn = $("#slack-disconnect");
  if (disconnectBtn) {
    disconnectBtn.addEventListener("click", async () => {
      try {
        await api("/api/connectors/slack/disconnect", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({}),
        });
        toast("Slack disconnected");
        await openConnectors(focus);
      } catch (err) {
        toast(err.message, true);
      }
    });
  }
}

/* ------------------------------------------------------------
   Main loop
   ------------------------------------------------------------ */

function frame() {
  drawAgentWave();
  drawBubbleWave();
  drawMeter();
  requestAnimationFrame(frame);
}

/* ------------------------------------------------------------
   Boot
   ------------------------------------------------------------ */

async function boot() {
  frame();
  refreshStatus();
  refreshProviders();
  refreshModels();
  refreshSessions();
  refreshVoices();
  refreshMcpServers();
  refreshApprovals();
  connectEvents();
  setInterval(refreshStatus, 8000);
  setInterval(refreshHal, 15000);
  setInterval(refreshMcpServers, 15000);
  setInterval(refreshApprovals, 5000);
  pushActivity("⚡", "blue", "<b>XELOXY online</b> - the app is running");

  /* The chat view is the one the app opens on, and it opens empty: the
     new-chat shape, with the starters and no transcript. */
  setChatEmpty(true);
  showView("chat");

  /* The hardware layer decides how many cubes the avatar may draw, so the
     profile is read before the 3D face is built. */
  await refreshHal();
  const profile = state.hal?.profile || state.hal;
  avatarBudget = profile?.avatar_cube_budget;
  /* The face is built when the stage is on screen. The app opens on the
     empty state, where the stage is hidden, so this usually waits for
     the first message. */
  ensureAvatar();
}

boot();

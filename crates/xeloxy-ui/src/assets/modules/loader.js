/* Load the real data from the backend into the store.

   The backend is the source of truth. This module only translates the
   shapes the API returns into the shapes the views read, so a view never
   has to know how the API is shaped. */

import { state } from "./state.js";
import { api } from "./api.js";
import { render } from "./render.js";
import { LABELS } from "./views/board.js";

/* The colours the workspaces are marked with. */
const COLORS = ["#7f77dd", "#5ad1c8", "#e0a050", "#f0706b", "#4cc38a", "#8b8b95"];

/* A stable colour for a path, so a workspace keeps its colour between
   runs. */
function colorFor(text) {
  let hash = 0;
  for (let index = 0; index < text.length; index += 1) {
    hash = (hash * 31 + text.charCodeAt(index)) >>> 0;
  }
  return COLORS[hash % COLORS.length];
}

function lastPart(path) {
  const parts = String(path || "").split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || "Workspace";
}

/* The day a date falls on, as the date field of the interface wants it. */
function dateText(milliseconds) {
  if (!milliseconds) return "";
  const date = new Date(Number(milliseconds));
  if (Number.isNaN(date.getTime())) return "";
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

/* The engine names the interface uses. */
export const ENGINE_NAMES = { opencode: "OpenCode", rig: "Rig", auto: "Auto" };

/* Every workspace gets a number of its own for the interface.
   The backend gives the workspaces it knows a string id, and the ones that
   come from the conversations have no id at all, so the interface keeps its
   own number. The number stays with the folder, so a refresh does not
   shuffle the sidebar and two workspaces are never confused for one
   another. */
const workspaceKeys = new Map();
let nextWorkspaceKey = 100000;

function workspaceKey(path) {
  if (!workspaceKeys.has(path)) {
    nextWorkspaceKey += 1;
    workspaceKeys.set(path, nextWorkspaceKey);
  }
  return workspaceKeys.get(path);
}

/* Put the conversations into the workspaces.
   The workspaces that are already known keep their identity, their colour
   and whether they are open, so a refresh does not shuffle the sidebar. */
function applySessions(sessions, settings) {
  const workspaces = new Map();
  const expanded = settings?.settings?.expanded_workspaces || [];

  /* The workspaces that are already on screen keep their name, their id and
     whether they are open, so a refresh does not shuffle the sidebar. */
  const known = new Map(state.ws.map((workspace) => [workspace.path, workspace]));

  const add = (path, name, id, open) => {
    const previous = known.get(path);
    workspaces.set(path, {
      /* The id the backend knows the workspace by. It is sent back when the
         workspace is renamed or removed. */
      id: previous?.id || id || path,
      /* The number the interface uses to point at the workspace. */
      key: workspaceKey(path),
      n: previous?.n || name || lastPart(path),
      path,
      c: previous?.c || colorFor(path),
      open: previous ? previous.open : open,
      chats: [],
    });
  };

  for (const workspace of settings?.settings?.workspaces || []) {
    add(workspace.folder, workspace.name, workspace.id, expanded.includes(workspace.folder));
  }
  for (const path of sessions?.workspaces || []) {
    if (!workspaces.has(path)) add(path, null, null, false);
  }
  for (const session of sessions?.sessions || []) {
    const workspace = workspaces.get(session.workspace);
    if (!workspace) continue;
    workspace.chats.push({
      id: session.id,
      t: session.title || "New session",
      model: session.model,
      engine: session.engine,
      effort: session.effort,
    });
  }

  state.ws = [...workspaces.values()];
  state.pins = (sessions?.sessions || []).filter((session) => session.pinned).map((session) => session.id);
  if (!state.ws.some((workspace) => workspace.key === state.nws)) {
    state.nws = state.ws.length ? state.ws[0].key : null;
  }
}

/* Watch the conversations.
   A session made in another window, or by the engine, shows up in the
   sidebar without a reload. It reports whether anything changed, so the
   screen is only drawn again when it has to be. */
export async function refreshSessions() {
  /* In fixture mode the sample data is the point, so the live list does
     not replace it. */
  if (state.fixtures) return false;
  const sessions = await api("/api/sessions").catch(() => null);
  if (!sessions) return false;

  const before = JSON.stringify(
    state.ws.map((workspace) => [workspace.key, workspace.n, (workspace.chats || []).map((chat) => [chat.id, chat.t])]),
  );
  applySessions(sessions, null);
  const after = JSON.stringify(
    state.ws.map((workspace) => [workspace.key, workspace.n, (workspace.chats || []).map((chat) => [chat.id, chat.t])]),
  );
  return before !== after;
}

/* Put the board into the store.
   The backend is the source of truth for the board, so the cards are read
   from it rather than guessed at. */
export function applyBoard(board) {
  if (!board?.columns) return;
  const columns = board.columns.map((column) => ({
    id: column.id,
    n: column.title,
    cards: [],
  }));
  for (const card of board.cards || []) {
    const column = columns.find((item) => item.id === card.column);
    if (!column) continue;
    column.cards.push({
      id: card.id,
      t: card.title || "",
      d: card.body || "",
      /* The backend keeps the labels as names; the interface keeps them as
         the numbers of the labels it shows. */
      lb: (card.labels || [])
        .map((label) => LABELS.findIndex(([, name]) => name === label))
        .filter((index) => index >= 0),
      due: dateText(card.due_at),
      /* The checklist is kept with the card, so it comes back with the
         board. */
      ck: (card.checklist || []).map((item) => ({
        t: item.text || "",
        done: !!item.done,
      })),
      /* The board carries the number of comments, so the card face is
         right before the card is opened. The comments themselves are read
         from the card's own route when it is opened. */
      cm: [],
      cmc: card.comment_count || 0,
      dep: (card.depends_on || [])[0] || 0,
    });
  }
  state.board = columns;
}

/* Read the board again, after something was added or removed. */
export async function refreshBoard() {
  /* In fixture mode the sample board is the point, so the live board does
     not replace it. */
  if (state.fixtures) return false;
  const board = await api("/api/board").catch(() => null);
  if (!board) return false;
  applyBoard(board);
  return true;
}

/* Put the automations into the store.
   The backend keeps the workspace as a folder path; the interface keeps it
   as the number of the workspace it shows, so the two are matched here. */
export function applyAutos(answer) {
  if (!answer?.automations) return;
  state.autos = answer.automations.map((item) => {
    const workspace = state.ws.find((entry) => entry.path === item.ws);
    return {
      id: item.id,
      n: item.n,
      p: item.p,
      ws: workspace ? workspace.key : item.ws,
      type: item.type,
      time: item.time,
      day: item.day,
      every: item.every,
      on: !!item.on,
      nf: !!item.nf,
      runs: (item.runs || []).map((run) => ({
        id: run.id,
        t: run.t,
        s: run.s,
        conversation: run.conversation,
        reply: run.reply,
        detail: run.detail,
      })),
    };
  });
}

/* Read the automations again, after one was added, changed or removed. */
export async function refreshAutos() {
  /* In fixture mode the sample automations are the point, so the live list
     does not replace them. */
  if (state.fixtures) return false;
  const answer = await api("/api/automations").catch(() => null);
  if (!answer) return false;
  applyAutos(answer);
  return true;
}

/* Put the Kiri check into the store. The backend is the only one that looks
   for the executable and asks the Docker endpoint, so the interface only
   translates what it reports. */
export function applyKiri(info) {
  if (!info?.state) return;
  state.kiriSt = info.state;
  state.kiriInfo = info;
}

/* Look for Kiri again, after the person pressed Re-check. */
export async function refreshKiri() {
  const info = await api("/api/integrations/kiri").catch(() => null);
  if (!info) return false;
  applyKiri(info);
  return true;
}

/* Read the skills and their saved state again, after one was added or
   changed. */
export async function refreshSkills() {
  const [skills, saved] = await Promise.all([
    api("/api/skills").catch(() => null),
    api("/api/skills/state").catch(() => null),
  ]);
  if (!skills?.skills) return false;
  const stateOf = saved?.skills || {};
  state.skills = skills.skills.map((skill) => {
    const name = skill.name || skill.id;
    const entry = stateOf[name] || {};
    /* A skill that was imported or generated says it has not been reviewed.
       It is not used until the person approves it, so the screen says so
       rather than showing it as an ordinary skill. */
    const reviewed = skill.reviewed !== false;
    const approved = entry.reviewed === true || skill.approved === true;
    return {
      id: skill.id || skill.name,
      n: name,
      d: skill.description || "",
      src: skill.source || "Built in",
      on: entry.enabled !== undefined ? (entry.enabled ? 1 : 0) : skill.enabled === false ? 0 : 1,
      scope: entry.scope || skill.scope || "All workspaces",
      tools: skill.tools || [],
      used: entry.used || skill.used || 0,
      body: skill.body || skill.instructions || "",
      reviewed,
      approved,
      needsReview: !reviewed && !approved,
      perms: skill.permissions || [],
    };
  });
  return true;
}

/* Put the MCP servers into the store. */
export function applyMcp(mcp) {
  if (!mcp?.servers) return;
  state.mcp = mcp.servers.map((server) => {
    /* The backend names the states its own way; the interface shows three
       kinds of state: it works, it needs a sign-in, or it failed. */
    const state = server.state || "idle";
    const s =
      state === "connected"
        ? "ok"
        : state === "needs_sign_in"
          ? "auth"
          : state === "failed"
            ? "fail"
            : "idle";
    return {
      id: server.id,
      n: server.name,
      f: server.transport_label || server.transport || "",
      d: server.state_label || server.state_detail || server.state || "",
      s,
      /* The detail screen shows what the backend knows about the server, so
         the whole description is kept rather than the three short fields. */
      url: server.url || "",
      /* The backend keeps a local server's command and its arguments
         together, so they are taken apart here. */
      command: server.command?.command || "",
      commandArgs: server.command?.args || [],
      enabled: server.enabled !== false,
      running: !!server.running,
      valid: server.valid !== false,
      problem: server.problem || "",
      reason: server.state_reason || "",
      detail: server.state_detail || "",
      permissions: server.permissions || [],
      permissionLabels: server.permission_labels || [],
      networkPolicy: server.network_policy || "disabled",
      networkPolicyLabel: server.network_policy_label || "",
      allowedOrigins: server.allowed_origins || [],
      allowedHost: server.allowed_host || "",
      hasToken: !!server.has_token,
      tokenHint: server.token_hint || "",
    };
  });
}

/* Read the MCP servers again, after one was added or removed. */
export async function refreshMcp() {
  const mcp = await api("/api/mcp/servers").catch(() => null);
  if (!mcp) return false;
  applyMcp(mcp);
  return true;
}

/* Read the cache again, after a repair or a reset.
 *
 * The cache is only read when the page that shows it is open, so the
 * status is not fetched on every load. */
export async function refreshCache() {
  const answer = await api("/api/cache").catch(() => null);
  if (!answer) return false;
  state.cache = answer;
  if (answer.job) state.cacheJob = answer.job;
  return true;
}

/* Read the profiles on this machine again.
 *
 * The backend is the authority on which folders are profiles, so the list
 * is read from it rather than worked out in the interface. */
export async function refreshProfiles() {
  const answer = await api("/api/profiles").catch(() => null);
  if (!answer?.profiles) return false;
  state.profiles = answer.profiles;
  return true;
}

/* The size of a model, as the interface shows it. */
function modelSizeLabel(bytes) {
  const mb = Math.round((bytes || 0) / (1024 * 1024));
  if (mb < 1024) return `${mb} MB`;
  return `${(mb / 1024).toFixed(1)} GB`;
}

/* Read the models the local runtime really has.
 *
 * The runtime is the authority: a model that is not installed is not
 * offered, and a runtime that is not running is reported as not running
 * rather than as an empty list.
 *
 * It says whether anything changed, so the page is only redrawn when the
 * runtime really did say something new. */
export async function refreshLocalModels() {
  const answer = await api("/api/local/models?id=ollama").catch(() => null);
  if (!answer) return false;

  const budgetGb = ((answer.vram_budget_mb || 0) / 1024).toFixed(1);
  const models = (answer.models || []).map((model) => ({
    id: model.name,
    n: model.name,
    s: modelSizeLabel(model.size_bytes),
    f: model.embedding
      ? "Embeddings only"
      : model.fits
        ? `Fits ${budgetGb} GB`
        : `Too large for ${budgetGb} GB`,
    embedding: !!model.embedding,
    fits: !!model.fits,
  }));
  const runtime = {
    running: !!answer.running,
    reason: answer.reason || "",
    budget: answer.vram_budget_mb || 0,
    loaded: true,
  };

  const before = JSON.stringify([state.oll, state.ollState]);
  const after = JSON.stringify([models, runtime]);
  state.oll = models;
  state.ollState = runtime;
  return before !== after;
}

/* The timer that reads the runtime again while its page is open. */
let localWatch = null;

/* Watch the local runtime, so a runtime that starts or stops is noticed
   without the person having to press anything. */
export function watchLocalModels() {
  if (localWatch) return;
  localWatch = setInterval(() => {
    refreshLocalModels().then((changed) => {
      if (changed) render();
    });
  }, 5000);
}

/* Stop watching. */
export function stopWatchingLocalModels() {
  if (!localWatch) return;
  clearInterval(localWatch);
  localWatch = null;
}

/* Fetch everything the interface shows. A failure in one call does not take
   the others down: the part that failed keeps its empty state. */
export async function loadAll() {
  const [status, settings, sessions, models, providers, skills, skillState, board, automations, kiri, approvals, grants, engines, mcp, connectors, mcpPerms, voices, profile, migration, memory, usage, breakers, hal, slackScopes] =
    await Promise.all([
      api("/api/status").catch(() => null),
      api("/api/settings").catch(() => null),
      api("/api/sessions").catch(() => null),
      api("/api/models").catch(() => null),
      api("/api/providers").catch(() => null),
      api("/api/skills").catch(() => null),
      api("/api/skills/state").catch(() => null),
      api("/api/board").catch(() => null),
      api("/api/automations").catch(() => null),
      api("/api/integrations/kiri").catch(() => null),
      api("/api/approvals").catch(() => null),
      api("/api/approvals/grants").catch(() => null),
      api("/api/engines").catch(() => null),
      api("/api/mcp/servers").catch(() => null),
      api("/api/connectors").catch(() => null),
      api("/api/mcp/permissions").catch(() => null),
      api("/api/voices").catch(() => null),
      api("/api/profile").catch(() => null),
      api("/api/migration/sources").catch(() => null),
      api("/api/memory/status").catch(() => null),
      api("/api/usage").catch(() => null),
      api("/api/breakers").catch(() => null),
      api("/api/hal").catch(() => null),
      api("/api/connectors/slack/scopes").catch(() => null),
    ]);

  /* ---- the profile ---- */
  if (profile?.profile) {
    state.profile = profile.profile;
    state.profileName = profile.profile.name || "Local profile";
  }

  /* ---- the models ---- */
  if (models?.models) {
    state.models = models.models.map((model) => ({
      id: model.id,
      n: model.display_name || model.id,
      p: model.provider_name || (model.local ? "Local" : "Provider"),
      /* The effort levels as the provider takes them, in lower case. The
         screen shows them capitalised; the backend is given the level
         itself. */
      e: model.effort_levels || [],
      model: model.model,
      local: !!model.local,
      /* The provider that serves the model, so the list can be grouped
         under it, and whether the model can answer out loud. */
      pid: model.provider_id || "",
      voice: !!model.voice_capable,
      ttft: model.ttft_ms ?? null,
    }));
  }

  /* The routing mode says whether a model is pinned.
   *
   * Under automatic routing the app picks the model for each task, so the
   * interface must not send one: sending it would force the choice and
   * quietly turn automatic routing into a manual one. */
  state.routing = models?.routing_mode || "auto_route";

  /* The effort the app has saved, so the picker shows the level that is in
     force after a restart. */
  if (models?.effort && models?.selected) {
    state.eff[models.selected] = models.effort;
  }

  /* The model that is in use.
   *
   * The app's own choice comes first, because it is what the person chose
   * and it survives a restart. The engine's active model is the fallback
   * when the app is routing on its own. */
  const chosen = models?.routing_mode === "manual" ? models.selected : null;
  const active = status?.engine?.active_model;
  const activeModel =
    (chosen && state.models.find((model) => model.id === chosen)) ||
    state.models.find((model) => model.model === active) ||
    state.models[0];
  if (activeModel) state.model = activeModel.id;

  /* ---- the engine ---- */
  if (status?.engine_choice) {
    state.engine = ENGINE_NAMES[status.engine_choice] || "Auto";
  }

  /* ---- the providers ---- */
  if (providers?.providers) {
    const connected = [];
    const open = [];
    for (const provider of providers.providers) {
      const definition = provider.definition || {};
      const name = definition.name || definition.id || "Provider";
      if (provider.connected) {
        connected.push({ id: definition.id || name, n: name, d: "Key stored in the vault", on: 1 });
      } else {
        open.push(name);
      }
    }
    state.prov = connected;
    state.allp = open;
  }

  /* ---- the workspaces and the conversations ---- */
  applySessions(sessions, settings);

  /* ---- the board ---- */
  applyBoard(board);

  /* ---- the automations ---- */
  applyAutos(automations);

  /* ---- the Kiri check ---- */
  applyKiri(kiri);

  /* ---- the skills ---- */
  if (skills?.skills) {
    const saved = skillState?.skills || {};
    state.skills = skills.skills.map((skill) => {
      const name = skill.name || skill.id;
      const stateOfSkill = saved[name] || {};
      return {
        id: skill.id || skill.name,
        n: name,
        d: skill.description || "",
        src: skill.source || "Built in",
        /* The saved choice wins over the default in the SKILL.md. */
        on: stateOfSkill.enabled !== undefined ? (stateOfSkill.enabled ? 1 : 0) : skill.enabled === false ? 0 : 1,
        scope: stateOfSkill.scope || skill.scope || "All workspaces",
        tools: skill.tools || [],
        used: stateOfSkill.used || skill.used || 0,
        body: skill.body || skill.instructions || "",
      };
    });
  }

  /* ---- the approvals ---- */
  if (approvals?.pending) {
    state.approvals = approvals.pending;
  }
  if (Array.isArray(grants?.grants)) {
    state.grants = [...grants.grants];
  }

  /* ---- the engines ---- */
  if (engines?.engines) {
    const map = {};
    for (const engine of engines.engines) {
      map[engine.id] = {
        label: engine.status,
        ok: /running|ready|connected/i.test(engine.status || ""),
        version: engine.version,
        source: engine.source,
        update_note: engine.update_note,
      };
    }
    state.engines = map;
  }
  /* The update mode and the note about the updater come from the backend,
     so the screen says what the backend says. */
  if (engines?.update) state.update = engines.update;
  if (engines?.app_version) state.appVersion = engines.app_version;

  /* ---- the MCP servers ---- */
  applyMcp(mcp);
  /* ---- the connectors, native and MCP, labelled by kind ---- */
  if (connectors?.connectors) state.connectors = connectors;

  /* ---- the Slack connector ----
     The workspace name comes from the connector list, so the screen names
     the workspace the backend has, not one the interface remembers. */
  if (slackScopes) {
    const slackConnector = (connectors?.connectors || []).find(
      (connector) => connector.kind === "native_oauth" && connector.id === "slack",
    );
    state.slack = {
      ...state.slack,
      configured: !!slackScopes.app_configured,
      scopes: slackScopes.scopes || [],
      workspace: slackConnector?.workspace || state.slack.workspace,
    };
  }

  /* ---- the diagnostics the panel reads ---- */
  state.diag = {
    memory: memory || state.diag.memory,
    usage: usage || state.diag.usage,
    breakers: breakers || state.diag.breakers,
    hal: hal || state.diag.hal,
  };

  /* The permissions and the network policies the backend understands. The
     editor is built from these, so it can never offer something the
     backend would reject. */
  if (mcpPerms?.permissions) {
    state.mcpPerms = {
      permissions: mcpPerms.permissions || [],
      network_policies: mcpPerms.network_policies || [],
    };
  }

  /* ---- the voices ---- */
  if (voices?.voices) {
    state.vprov = voices.voices.filter((voice) => voice.available).map((voice) => voice.id);
  }
  if (voices) {
    /* The model that answers out loud, and the voice stack that follows
       it. The backend is the authority on both. */
    state.voiceBrain = voices.preferred_voice_brain || "";
    state.voiceSelection = voices.selection || null;
  }

  /* ---- migration ---- */
  if (migration) state.migSources = migration;

  /* ---- the settings ---- */
  const preferences = settings?.settings || {};
  if (preferences.theme) state.theme = preferences.theme;
  if (preferences.avatar_enabled !== undefined) state.t.showav = preferences.avatar_enabled ? 1 : 0;
  if (preferences.speak_replies !== undefined) state.t.speakout = preferences.speak_replies ? 1 : 0;
  if (preferences.keep_frames_on_device !== undefined) state.t.camlocal = preferences.keep_frames_on_device ? 1 : 0;
  if (preferences.show_reasoning !== undefined) state.t.reason = preferences.show_reasoning ? 1 : 0;
  /* The remaining switches are stored by their key in the profile. */
  for (const [key, value] of Object.entries(preferences.toggles || {})) {
    if (key in state.t) state.t[key] = value ? 1 : 0;
  }
  if (preferences.stage_collapsed !== undefined) state.avOpen = !preferences.stage_collapsed;
  if (preferences.sidebar_width) state.sidebarWidth = preferences.sidebar_width;
  if (preferences.auto_lock_minutes !== undefined) state.autoLock = preferences.auto_lock_minutes;
  if (Array.isArray(preferences.pinned_models)) state.mpin = [...preferences.pinned_models];
  if (preferences.model_shortcuts && typeof preferences.model_shortcuts === "object") {
    state.shortcuts = { ...preferences.model_shortcuts };
  }
  if (Array.isArray(preferences.todos)) {
    /* The backend keeps the tasks in its own shape; the interface keeps them
       in the shape the reference uses. The backend's own id is kept, because
       a reminder is dismissed and snoozed by that id and not by its place
       on the list. */
    state.todos = preferences.todos.map((entry, index) => ({
      id: entry.id || `local-${index + 1}`,
      t: entry.text || "",
      done: entry.done ? 1 : 0,
      due: entry.due || 0,
      type: entry.kind || "note",
      fired: entry.fired ? 1 : 0,
      snoozedUntil: entry.snoozed_until || 0,
    }));
    /* A reminder that came due while the app was closed is shown at once,
       so the person sees it rather than having to remember it. */
    const waiting = state.todos.find((task) => task.fired && !task.done);
    if (waiting) {
      state.alarm = { id: waiting.id, title: waiting.t, kind: waiting.type, dueAt: waiting.due };
    }
  }
  if (Array.isArray(preferences.workspaces)) {
    state.folders = preferences.workspaces.map((workspace) => workspace.folder || workspace);
  }

  return state;
}

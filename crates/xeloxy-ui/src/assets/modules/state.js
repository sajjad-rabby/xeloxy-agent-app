/* The one store.
   Every view reads from this object; every action writes to it. There is no
   second copy of the state anywhere in the frontend. */

import { titleCase } from "./dom.js";

const listeners = new Set();

export const state = {
  /* navigation */
  view: "new",
  sub: "home",
  /* The active Tools & MCP section. The disassembler lives inside Tools,
     rather than taking a new place in the main navigation. */
  toolsSub: null,
  pop: null,
  modal: null,
  toast: "",

  /* the profile gate */
  locked: false,
  needsSetup: false,
  gateError: "",
  profileName: "Local profile",
  /* The profile as the backend describes it: its name, whether a password
     is set, whether it has been set up and whether it is locked. */
  profile: null,
  /* The profiles on this machine, and the one in use. */
  profiles: [],
  /* How long the app waits before it locks itself, in minutes. Zero means
     it never does. */
  autoLock: 0,
  /* The export that was written, and where it went. */
  profileExport: null,

  /* shell */
  theme: "dark",
  avOpen: true,
  avFloating: false,
  avTab: "activity",
  /* The avatar look: "companion" (new original mascot), "hologram" (3D nano-cube),
     or "custom" (user-uploaded image). Persisted in localStorage. */
  avStyle: (typeof localStorage !== "undefined" && localStorage.getItem("xeloxy.avatar.style")) || "companion",
  avImage: (typeof localStorage !== "undefined" && localStorage.getItem("xeloxy.avatar.custom")) || "",
  /* The days folded shut in the panel's activity list. */
  avFold: {},
  /* What has been typed in the voice panel's message field. */
  avDraft: "",
  speaking: 0,
  /* Live voice call mode */
  callActive: false,
  callMuted: false,
  callStartedAt: 0,
  callConnecting: false,
  callSpeakerMuted: false,
  callBusy: false,
  callPhase: "",
  run: 0,
  /* The run that is in flight, and the answer as it arrives. The pieces
     come from the backend's event stream, so the person reads the answer
     while it is being made. */
  runId: "",
  streamText: "",
  /* The engine that is serving the live run. It decides whether a steer is
   * native to the active turn or is a stop-and-continue on Rig. */
  activeEngine: "",
  /* Durable follow-ups reported by the Rust queue. */
  queueItems: [],
  queueLoading: false,
  /* Whether a draw is already booked for the live text. */
  streamPending: false,
  cur: null,
  model: null,
  engine: "Auto",
  /* Whether a model is pinned ("manual") or the app picks one for each
     task ("auto_route"). The interface sends a model only when it is
     pinned, so automatic routing stays automatic. */
  routing: "auto_route",
  nws: null,
  wstep: 0,
  camOn: 0,
  /* The live camera: the webview stream, the backend capture session and a
     frame held for the next message. None of these are stored in the profile. */
  cameraStream: null,
  captureSession: "",
  pendingFrame: "",
  camDevices: [],
  /* The sidebar session filter, set by the search prompt. */
  sessionSearch: "",
  q: "",
  /* The composer text shown for the open conversation. The durable copies
     live on the conversations themselves; this map keeps the live copy
     separate so switching chats never leaks one draft into another. */
  draft: "",
  drafts: {},
  /* Text typed before a conversation has been created. */
  newDraft: "",
  /* The width of the left sidebar, in pixels. The separator drags it and
     the profile keeps it. */
  sidebarWidth: 248,
  /* The microphone. The recorder is not part of the store's data, but it
     has to survive a redraw, so it is kept here. */
  listening: 0,
  recorder: null,

  /* migration */
  migSources: null,
  migSource: "",
  migPlan: null,
  migFingerprint: "",
  migReport: null,

  /* integrations */
  kiriSt: "missing",
  kiriInfo: null,
  /* The Slack connector: whether the application is set up, the workspace
     that is connected, and the channels it may post to. "step" is the
     sheet's own step: the application details, then the code. "state" is
     the proof key of a sign-in that is waiting to be finished. */
  slack: { configured: false, workspace: "", channels: [], scopes: [], url: "", redirect: "", step: "", state: "" },
  skF: "All",
  skq: "",
  skView: "list",
  skills: [],

  /* board */
  bq: "",
  drag: 0,
  cardSel: 0,
  board: [],
  /* What has happened to the open card: the moves, the edits and the
     comments, in the order the backend recorded them. */
  cardHistory: [],

  /* automations */
  autoSel: 0,
  autos: [],

  /* dashboard */
  dashboardDays: 7,
  taskDraft: {},
  folder: "",
  /* The reminder that is firing, or null when none is. */
  alarm: null,
  todos: [],

  /* settings toggles */
  t: {
    reason: 1,
    compact: 0,
    hidebar: 0,
    menubar: 0,
    chk: 0,
    dl: 0,
    dev: 0,
    lock: 0,
    showav: 1,
    speakout: 0,
    camlocal: 0,
    skauto: 1,
    skshow: 1,
    sktrust: 1,
  },

  /* per-model effort and pins */
  eff: {},
  pins: [],
  mpin: [],
  /* The key that switches to each model, by model id. */
  shortcuts: {},
  /* The shortcut picker: {model, step}. The step is "model" while a model is
     being chosen and "key" once one has been. */
  shortcut: null,
  /* The text in the shortcut picker's model filter. */
  shortcutQ: "",

  /* data */
  ws: [],
  models: [],
  msgs: [],
  /* Child-agent inventory for the open conversation. The backend decides
     which children belong to it and in which order they are shown. */
  subagents: [],
  subagentsExpanded: true,
  subagentsConversation: "",
  /* The child transcript opened from the tracker. */
  subagentDetail: null,
  /* Child ids whose stop request is in flight. */
  subagentStopping: {},
  /* The desktop computer controls for the open conversation. The backend is
     the authority on the lease, the crew and the cleanup; this is only
     what the interface shows while it waits for an answer. */
  computer: {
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
  },
  /* The local PE disassembler. The result is kept in memory only; it is
     never written to the profile. */
  disasm: {
    folder: "",
    path: "",
    result: null,
    page: 0,
    pageSize: 100,
    loading: false,
    error: "",
  },
  mcp: [],
  connectors: null,
  prov: [],
  allp: [],
  oll: [],
  ollSel: 0,
  /* What the local runtime said: whether it is running, why it did not
     answer, and the budget its models are measured against. */
  ollState: { running: false, reason: "", budget: 0, loaded: false },
  vprov: [],
  /* The model that answers out loud, and the voice stack that follows it.
     An empty brain means the app picks the model itself. */
  voiceBrain: "",
  voiceSelection: null,
  grants: [],
  folders: [],
  approvals: [],
  engines: {},
  /* What the backend knows about updates: the mode, whether a check is
     allowed and what the updater says about itself. */
  update: {},
  /* The version of XELOXY itself. */
  appVersion: "",
  recent: [],
  /* What the backend knows about memory, usage, the circuit breakers and
     the hardware. The diagnostics panel reads it. */
  diag: { memory: null, usage: null, breakers: null, hal: null },
  /* The local cache: where it is, how big it is and what is in it. */
  cache: null,
  /* The cache job that is running, or the last one that ran. */
  cacheJob: null,

  /* True while the development fixtures are on screen. The live data does
     not replace them, so the sample screens stay the same from one draw to
     the next. */
  fixtures: false,
  /* The sample transcript, kept aside so opening a sample chat can put it
     back after the transcript is cleared. */
  fixtureMsgs: [],

  /* transient modal state */
  mcpSel: 0,
  mcpType: "remote",
  /* The text in the MCP name filter. */
  mcpFilter: "",
  /* What has been typed in the add sheet. It is kept here so a redraw does
     not throw away a name or an address that was pasted in. */
  mcpDraft: { name: "", url: "" },
  /* The OAuth client fields in the add sheet, kept across a redraw. */
  mcpOAuth: 0,
  mcpOAuthDraft: { clientId: "", clientSecret: "", scope: "" },
  /* The permissions the backend offers, and the network policies. */
  mcpPerms: { permissions: [], network_policies: [] },
  /* The permissions editor: {id, permissions, networkPolicy, origins,
     originsText}. The text is kept apart from the list, so a redraw does
     not throw away what has been typed into the origins field. */
  mcpEdit: null,
  del: null,
  /* the in-app prompt: {title, description, value, placeholder, action, id} */
  prompt: null,
};

/* Merge a patch into the store and tell the views. */
export function setState(patch) {
  Object.assign(state, patch);
  notify();
}

export function notify() {
  for (const listener of listeners) listener(state);
}

export function subscribe(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export const lightSystem = globalThis.matchMedia?.("(prefers-color-scheme: light)");

export function currentTheme() {
  return state.theme === "light" || (state.theme === "system" && lightSystem?.matches) ? "light" : "dark";
}

/* The model that is selected, or null when none is known yet. */
export function currentModel() {
  return state.models.find((m) => m.id === state.model) || null;
}

/* The effort of the selected model, as the provider takes it.
   Models without effort levels show none. */
export function currentEffort() {
  const model = currentModel();
  if (!model || !model.e.length) return "";
  return state.eff[state.model] || "";
}

/* The effort as it is shown on screen. */
export function effortLabel() {
  const effort = currentEffort();
  return effort ? titleCase(effort) : "Default";
}

/* The workspace a new session would use. */
export function currentWorkspace() {
  return state.ws.find((w) => w.key === state.nws) || state.ws[0] || null;
}

/* The title and workspace of the open chat. */
export function chatTitle() {
  for (const workspace of state.ws) {
    for (const chat of workspace.chats || []) {
      if (chat.id === state.cur) return [chat.t, workspace.n];
    }
  }
  return ["New session", currentWorkspace()?.n || ""];
}

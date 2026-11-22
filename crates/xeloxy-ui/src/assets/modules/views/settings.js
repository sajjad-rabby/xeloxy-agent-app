/* The settings screen: the navigation and every settings page. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml, shortcutLabel, sizeLabel } from "../dom.js";
import { modelListHtml } from "../model-list.js";

const GROUPS = [
  [
    "Workspace",
    [
      ["prefs", "Preferences", "Default model, reasoning and compaction."],
      ["perms", "Permissions", "Authorized folders and file access."],
      ["adv", "Advanced", "Runtime, engines and recovery options."],
    ],
  ],
  [
    "Global",
    [
      ["providers", "AI Providers", "Connect services that provide AI models."],
      ["ollama", "Ollama", "Local models on this machine."],
      ["voice", "Voice & avatar", "Speech, avatar and camera."],
      ["skills", "Skills", "Folders, loading and trust for skills."],
      ["migration", "Migration", "Import skills from other agent applications."],
      ["integrations", "Integrations", "Kiri containers and other tools on this machine."],
      ["appearance", "Appearance", "Theme, language and window."],
      ["keys", "Keyboard shortcuts", "Keys that switch to your saved models."],
      ["updates", "Updates", "App and engine versions, with rollback."],
    ],
  ],
  ["Profile", [["account", "Account", "Local profile, password and lock."]]],
];

/* The name a screen reader reads for each switch.
   A switch carries no text of its own, so without this it has no name at
   all and the person cannot tell what it turns on. */
const TOGGLE_NAMES = {
  reason: "Show model reasoning",
  compact: "Auto context compaction",
  hidebar: "Hide titlebar",
  menubar: "Display menu bar",
  chk: "Check for updates automatically",
  dl: "Download updates automatically",
  dev: "Developer mode",
  lock: "Lock the profile",
  showav: "Show the avatar",
  speakout: "Speak the replies out loud",
  camlocal: "Keep camera frames on this device",
  kiri: "Use Kiri",
  kiriShell: "Run shell commands in a container",
  kiriMcp: "Run local MCP servers in a container",
  skkiri: "Run skill scripts in a container",
  skauto: "Let the agent pick skills automatically",
  skshow: "Show which skills a chat used",
  sktrust: "Ask before running bundled scripts",
};

/* A switch. */
export function toggle(key) {
  return `<button class="tg ${state.t[key] ? "on" : ""}" data-a="tg" data-v="${key}" role="switch" aria-checked="${!!state.t[key]}" aria-label="${escapeHtml(TOGGLE_NAMES[key] || key)}"><i></i></button>`;
}

/* A labelled row. */
export function row(title, description, control) {
  return `<div class="sr"><div><b>${title}</b><div class="mu sm">${description || ""}</div></div>${control || ""}</div>`;
}

const heading = (title, description) =>
  `<h1 style="margin:0">${title}</h1><div class="mu" style="margin-bottom:18px">${description}</div>`;

/* The cache, in one line.
   The backend is the authority on what is in the cache and on whether the
   memory index is current, so the line says what it said. */
function cacheSummary() {
  const cache = state.cache;
  if (!cache) return "Reading the cache…";
  const index = cache.memory_index;
  const indexState = index?.stale
    ? "The memory index is out of date."
    : `The memory index holds ${index?.indexed ?? 0} page(s).`;
  return `${sizeLabel(cache.bytes)} · ${indexState}`;
}

const CLOUD = [
  ["MiniMax", "https://api.minimax.io/v1"],
  ["OpenAI", "https://api.openai.com/v1"],
  ["Groq", "https://api.groq.com/openai/v1"],
  ["ElevenLabs", "https://api.elevenlabs.io/v1"],
  ["Deepgram", "https://api.deepgram.com/v1"],
  ["Cartesia", "https://api.cartesia.ai/v1"],
];

const VOICES = [
  ["Kokoro TTS (local)", "kokoro · en-US", 0],
  ["Piper TTS (local)", "piper · en-US", 0],
  ["whisper.cpp STT (local)", "whisper-cpp · en-US", 0],
  ["Whisper STT (local, Python)", "whisper-python · en-US", 1],
  ["Windows SAPI TTS (local)", "sapi · en-US", 1],
];

/* The picker for the model that answers out loud. It is the composer's
   model picker, with the models that cannot speak left out and the time to
   the first word shown, because that is what the choice is about. */
export function voiceBrainPopover() {
  const query = state.q.toLowerCase();
  const list = state.models.filter(
    (model) => model.voice && `${model.n}${model.p}`.toLowerCase().includes(query),
  );
  const note = (model) => `${model.p}${model.ttft ? ` · ${model.ttft} ms TTFT` : ""}`;
  return `<div class="pop pop-model" data-pop="vbrain" style="width:380px"><input class="in" data-a="mq" placeholder="Search models…" value="${escapeHtml(state.q)}" autofocus><div class="pop-list"><div class="grp">The model that speaks</div><button class="pr" data-a="vbs" data-v=""><span style="flex:1"><b>Let the app choose</b><div class="mu sm">The fastest model that can answer out loud</div></span>${state.voiceBrain ? "" : ic("ck")}</button>${modelListHtml(list, "vbs", note, state.voiceBrain)}</div></div>`;
}

function voiceSettings() {
  const select = (options) => `<select class="in" style="width:260px">${options.map((option) => `<option>${option}</option>`).join("")}</select>`;

  /* The model that answers out loud. The backend is the authority on which
     one is in use, so the line names that one and not a remembered one. */
  const brain = state.voiceSelection?.brain;
  const brainName = brain?.display_name || brain?.id || "";
  const brainNote = brain
    ? `${brainName}${brain.ttft_ms ? ` · ${brain.ttft_ms} ms TTFT` : ""}`
    : "No model can answer out loud yet";
  const brainControl = `<button class="ol" data-a="vb" aria-haspopup="listbox" aria-expanded="${state.pop?.t === "vbrain"}">${state.voiceBrain ? "Change" : "Choose"}</button>`;

  return `<h1 style="margin:0">Voice & avatar</h1><div class="mu" style="margin-bottom:18px">Speech, the avatar and the camera.</div>
<b>Voice</b><div class="cd pad" style="margin:10px 0 22px">${row("Speech output", "Spoken on this machine", select(["Windows SAPI TTS (local)", "Kokoro TTS (local)", "Piper TTS (local)"]))}${row("Speech input", "Speech to text", select(["Whisper STT (local, Python)", "whisper.cpp STT (local)"]))}${row("Brain for voice", "A fast model for spoken replies", `<span class="row"><span class="mu">${escapeHtml(brainNote)}</span>${brainControl}</span>`)}<div class="row" style="margin-top:12px"><input class="in" value="Hello, I am your assistant."><button class="pb" data-a="speak">Try the voice</button></div><p class="mu sm">${escapeHtml(brainName || "No voice brain")} + Windows SAPI TTS (local) + Whisper STT (local, Python) for speech input. The voice is spoken on this machine and the face follows the sound.</p></div>
<b>Cloud voice providers</b><p class="mu sm">A cloud voice needs a key for its provider. The key goes to the operating system's credential store, never to a file the app owns.</p><div class="cd" style="margin-bottom:22px">${CLOUD.map(
    (cloud, index) =>
      `<div class="sr" style="padding:12px 16px;${index ? "" : "border-top:0"}"><div><b>${cloud[0]}</b><div class="mu sm">${cloud[1]}</div></div>${
        state.vprov.includes(cloud[0])
          ? `<span class="row"><span class="ok sm">● Connected</span><button class="ol" data-a="vc" data-v="${cloud[0]}">Disconnect</button></span>`
          : `<button class="ol" data-a="vc" data-v="${cloud[0]}">Connect</button>`
      }</div>`,
  ).join("")}</div>
<b>Available voices</b><div class="cd" style="margin:10px 0 22px">${VOICES.map(
    (voice, index) =>
      `<div class="sr" style="padding:12px 16px;${index ? "" : "border-top:0"}"><div><b>${voice[0]}</b><div class="mu sm">${voice[1]}</div></div><span class="sm ${voice[2] ? "ok" : "mu"}">● on this machine · ${voice[2] ? "ready" : "not available"}</span></div>`,
  ).join("")}</div>
<b>Avatar</b><div class="cd pad" style="margin:10px 0 22px">${row("Show the avatar", "The nano-cube face is the app's own. It needs WebGL; without it the panel says so instead of showing another face.", toggle("showav"))}${row("Speak the replies out loud", "Replies from typed chat are spoken too", toggle("speakout"))}<p class="mu sm">When the face speaks, the mouth follows the voice engine's viseme frames on the audio clock, so the lips stay in step with the sound.</p></div>
<b>Camera</b><div class="cd pad" style="margin-top:10px">${row("Keep camera frames on this device", "With this on, only a model that runs on this machine may see a camera frame. A frame that would leave the machine is not sent, and the reply says so.", toggle("camlocal"))}<p class="mu sm">${state.t.camlocal ? "On: frames stay on this machine." : "Off: the frame goes to the provider named in the consent, which is shown when the camera is turned on."}</p></div>`;
}

function skillSettings() {
  return `<h1 style="margin:0">Skills</h1><div class="mu" style="margin-bottom:18px">Where skills come from and how the agent uses them.</div><b>Skill folders</b><div class="cd pad" style="margin:10px 0 22px">${row("My skills", "Stored in your XELOXY profile", '<span class="mu sm">profile/skills</span>')}${row("Workspace skills", "Each workspace can add skills in its own folder", '<span class="mu sm"><workspace>/.xeloxy/skills</span>')}<div class="row" style="margin-top:12px"><button class="ol" data-a="T" data-v="Opens the native folder picker">Add a skills folder</button></div></div><b>Behavior</b><div class="cd pad" style="margin-top:10px">${row("Let the agent pick skills automatically", "Matches skills to the task by name and description", toggle("skauto"))}${row("Show which skills a chat used", "A small chip in the transcript", toggle("skshow"))}${row("Ask before running bundled scripts", "Scripts that come with a skill need approval each time", toggle("sktrust"))}${row("Default scope for new skills", "Where a new skill is available", '<select class="in" style="width:190px"><option>All workspaces</option><option>Current workspace only</option></select>')}<div class="mu sm" style="margin-top:8px">Skills work with both engines. A skill can never grant itself permissions.</div></div>`;
}

function integrations() {
  const status = state.kiriSt;
  const found = status !== "missing";
  const labels = {
    missing: ["wn", "● Not found on this computer"],
    stopped: ["wn", "● Installed, not running"],
    running: ["ok", "● Running"],
  };
  const label = labels[status] || labels.missing;
  const on = state.t.kiri && found;

  /* The Slack connector. The backend carries the whole flow, so the screen
     shows what is connected and offers the steps that are left. */
  const slack = state.slack || {};
  const slackCard = `<div class="cd pad" style="margin-top:14px"><div class="row"><div style="flex:1"><b>Slack</b> <span class="mu sm">team messaging</span><div class="mu sm">Connect a workspace so the agent can read a channel and post a message. Every send asks you first.</div></div>${slack.workspace ? `<span class="ok sm">● ${escapeHtml(slack.workspace)}</span>` : '<span class="mu sm">Not connected</span>'}</div>${
    slack.workspace
      ? `<div class="row" style="margin-top:12px"><button class="ol" data-a="slackch">Load channels</button><button class="ol er" data-a="slackdisc">Disconnect</button></div>${
          slack.channels.length
            ? `<div style="margin-top:10px">${slack.channels
                .map(
                  (channel) =>
                    `<div class="sr"><span style="flex:1">${escapeHtml(channel.name || channel.id || "")}${channel.is_private ? " · private" : ""}</span><span class="mu sm">${escapeHtml(channel.id || "")}</span></div>`,
                )
                .join("")}</div>`
            : ""
        }`
      : `<div class="row" style="margin-top:12px"><button class="pb" data-a="slacknew">${slack.configured ? "Change the application" : "Set up the application"}</button>${slack.configured ? '<button class="ol" data-a="slackauth">Connect a workspace</button>' : ""}</div>`
  }</div>`;

  return `<h1 style="margin:0">Integrations</h1><div class="mu" style="margin-bottom:18px">Optional tools on this machine that XELOXY can connect to.</div><div class="cd pad"><div class="row"><div style="flex:1"><b>Kiri</b> <span class="mu sm">container runtime, separate download</span><div class="mu sm">A small Docker-compatible runtime. XELOXY can run risky commands and local MCP servers inside containers.</div></div><button class="tg ${on ? "on" : ""}" ${found ? "" : 'disabled style="opacity:.4"'} data-a="tg" data-v="kiri" role="switch" aria-checked="${!!on}" aria-label="Use Kiri" title="${found ? "" : "Install Kiri first"}"><i></i></button></div>${row("Status", state.kiriInfo?.detail || "Checked by looking for the executable, the Docker context and a health check", `<span class="${label[0]}">${label[1]}</span>`)}${found ? "" : row("Get Kiri", "Download and install it yourself; XELOXY never downloads or installs it", '<button class="pb" data-a="kget">Download Kiri</button>')}<div class="row" style="margin-top:12px"><button class="ol" data-a="kdet">Re-check</button>${found ? '<button class="ol" data-a="kopen">Open Kiri</button>' : ""}</div></div>
${slackCard}
${on ? `<div class="cd pad" style="margin-top:14px"><b>How XELOXY uses Kiri</b>${row("Run agent shell commands in a container", "Fresh container with only the folders you authorized", toggle("kiriShell"))}${row("Run local MCP servers in a container", "Chosen per server when you add it", toggle("kiriMcp"))}${row("Run skill scripts in a container", "Scripts bundled with a skill", toggle("skkiri"))}${row("Network inside containers", "Off unless you allow it", '<select class="in" style="width:170px"><option>Off</option><option>Allowed hosts only</option><option>On</option></select>')}${row("Authorized folders", "Read-only unless the workspace allows writing", '<select class="in" style="width:170px"><option>Read-only</option><option>Read and write</option></select>')}${row("Default image", "Used when a task does not name one", '<input class="in" style="width:170px" value="ubuntu:24.04">')}<div class="mu sm" style="margin-top:8px">Every action still goes through the approval gate first. A container isolates an action; it does not permit it. If Kiri stops, tasks that need it fail visibly instead of running on this computer.</div></div><div class="cd pad" style="margin-top:14px"><b>Containers started by XELOXY</b>${status === "running" ? '<div class="mu sm" style="margin-top:8px">Kiri is running. Containers XELOXY starts will be listed here.</div>' : '<div class="mu sm" style="margin-top:8px">Kiri is not running. Start it to run containers.</div>'}</div>` : ""}`;
}

/* The migration screen: detect sources, preview a plan, then import. */
function migration() {
  const sources = state.migSources;
  const detected = new Set((sources?.detected || []).map((s) => (typeof s === "string" ? s : s.source || s.id)));
  const all = sources?.all || [];
  const support = sources?.support || [];
  const supportOf = (name) => support.find((s) => (s.source || s.id) === name);

  const sourceRows = all.length
    ? all
        .map((source) => {
          const name = typeof source === "string" ? source : source.source || source.id;
          const label = typeof source === "string" ? source : source.label || name;
          const found = detected.has(name);
          const info = supportOf(name);
          return `<div class="sr"><div style="flex:1"><b>${escapeHtml(label)}</b><div class="mu sm">${found ? "Detected on this machine" : "Not detected"}${info?.skills ? ` · skills: ${escapeHtml(String(info.skills))}` : ""}</div></div><button class="ol" data-a="migscan" data-v="${escapeHtml(name)}">Scan</button></div>`;
        })
        .join("")
    : '<div class="mu sm">Loading sources…</div>';

  let preview = "";
  if (state.migPlan) {
    const items = state.migPlan.items || [];
    const rows = items.length
      ? items
          .map(
            (item) =>
              `<div class="sr"><div style="flex:1"><b>${escapeHtml(item.label || item.kind)}</b><div class="mu sm">${escapeHtml(item.kind)} · ${escapeHtml(item.source_path || "")}</div></div></div>`,
          )
          .join("")
      : '<div class="mu sm">Nothing to import from this source.</div>';
    const warnings = (state.migPlan.warnings || [])
      .map((w) => `<div class="mu sm" style="color:var(--wn)">● ${escapeHtml(w)}</div>`)
      .join("");
    preview = `<div class="cd pad" style="margin-top:14px"><div class="row"><b>Preview</b><span class="sp"></span><span class="mu sm">${items.length} item(s)</span></div><div style="margin-top:8px">${rows}${warnings}</div>${items.length ? `<div class="row" style="margin-top:12px"><span class="sp"></span><button class="pb" data-a="migapply">Import ${items.length} item(s)</button></div>` : ""}</div>`;
  }

  let report = "";
  if (state.migReport) {
    const r = state.migReport;
    report = `<div class="cd pad" style="margin-top:14px"><b>Import result</b><div class="mu sm" style="margin-top:6px">${r.imported || 0} imported · ${r.skipped || 0} skipped · ${r.keys_imported || 0} keys stored</div>${(r.warnings || []).map((w) => `<div class="mu sm">● ${escapeHtml(w)}</div>`).join("")}</div>`;
  }

  return heading("Migration", "Bring skills and settings in from another agent application.") +
    `<div class="cd pad"><div class="row"><b>Sources</b><span class="sp"></span><button class="ol" data-a="migrefresh">Refresh</button></div><div style="margin-top:8px">${sourceRows}</div></div>${preview}${report}`;
}

/* The diagnostics panel: what the backend knows about memory, usage, the
   circuit breakers and the machine. Every line names the backend's own
   numbers, so a fault can be read without leaving the app. */
function diagnostics() {
  const diag = state.diag || {};
  const memory = diag.memory;
  const usage = diag.usage?.summary;
  const breakers = diag.breakers?.open || [];
  const hal = diag.hal?.profile;

  const memoryLine = memory
    ? `${memory.index?.indexed ?? 0} document(s) over ${memory.pages ?? 0} page(s) · ${memory.index?.stale ? "the index is stale" : "the index is current"}`
    : "Not read yet";
  const usageLine = usage
    ? `${usage.calls ?? 0} call(s) · ${usage.successes ?? 0} succeeded · ${usage.failures ?? 0} failed · ${usage.total_tokens ?? 0} token(s)`
    : "Not read yet";
  const breakerLine = breakers.length
    ? breakers.map((breaker) => `${breaker.provider_id} (${breaker.state})`).join(", ")
    : "None open";
  const machineLine = hal
    ? `${hal.cpu?.brand || "CPU"} · ${Math.round((hal.memory?.total_bytes || 0) / 1073741824)} GB of memory · ${hal.gpus?.length ?? 0} adapter(s) · ${hal.tier || "unknown tier"}`
    : "Not read yet";

  return `<div class="cd pad" style="margin-top:14px"><div class="row"><b>Diagnostics</b><span class="sp"></span><button class="ol" data-a="diagref">Read now</button></div>${row("Memory", memoryLine, "")}${row("Usage", usageLine, "")}${row("Circuit breakers", breakerLine, "")}${row("Machine", machineLine, "")}</div>`;
}

export function settings() {
  const nav = `<nav class="sd"><button class="it" data-a="nav" data-v="new">${ic("bk")}<span class="lb">Back to app</span></button>${GROUPS.map(
    (group) =>
      `<div class="grp">${group[0]}</div>` +
      group[1]
        .map(
          (item) =>
            `<button class="it ${state.sub === item[0] ? "on" : ""}" data-a="sub" data-v="${item[0]}"><span class="lb">${item[1]}</span></button>`,
        )
        .join(""),
  ).join("")}</nav>`;

  let content = "";

  if (state.sub === "home") {
    content =
      heading("Settings", "Overview of all settings") +
      GROUPS.map(
        (group) =>
          `<div class="grp" style="padding-left:0">${group[0].toUpperCase()}</div><div class="g2">${group[1]
            .map(
              (item) =>
                `<button class="cd pad" style="text-align:left" data-a="sub" data-v="${item[0]}"><b>${item[1]}</b><div class="mu sm">${item[2]}</div></button>`,
            )
            .join("")}</div>`,
      ).join("");
  }

  if (state.sub === "migration") {
    content = migration();
  }

  if (state.sub === "prefs") {
    content =
      heading("Preferences", "Default model, reasoning and compaction") +
      row("Show model reasoning", "Expand reasoning traces when a model exposes them.", toggle("reason")) +
      row("Auto context compaction", "Applies to OpenCode runs; reload the engine after changing it.", toggle("compact")) +
      row("Default model", "Used for new sessions", '<button class="chip" data-a="sub" data-v="providers">Default ▾</button>') +
      row("Notify me", "Native desktop notifications", '<select class="in" style="width:140px"><option>All</option><option>None</option></select>') +
      row("Open links in", "Where links open by default", '<select class="in" style="width:170px"><option>External browser</option><option>In app</option></select>');
  }

  if (state.sub === "perms") {
    content =
      heading("Permissions", "Authorized folders and file access") +
      `<div class="row"><b>Authorized folders</b><span class="sp"></span><button class="pb" data-a="wsAdd">+ Add folder</button></div>` +
      state.folders
        .map(
          (folder, index) =>
            `<div class="cd pad row" style="margin-top:10px"><div><b>${escapeHtml(folder.split("/").pop())}</b> ${index ? "" : '<span class="chip sm">Project root</span>'}<div class="mu sm">${escapeHtml(folder)}</div></div><span class="sp"></span>${index ? `<button class="ib" data-a="fr" data-v="${index}" aria-label="Remove">×</button>` : ""}</div>`,
        )
        .join("") +
      `<div style="margin-top:22px"><b>Always allowed</b></div>` +
      state.grants
        .map((grant, index) => `<div class="sr"><span>${escapeHtml(grant)}</span><button class="ol" data-a="gr" data-v="${index}">Revoke</button></div>`)
        .join("") +
      (state.grants.length ? "" : '<div class="mu">No grants.</div>') +
      row("New tool requests", "Shell and network stay off until you allow them", '<select class="in" style="width:200px"><option>Ask every time</option><option>Ask for writes and shell</option><option>Read-only</option></select>');
  }

  if (state.sub === "adv") {
    content =
      heading("Advanced", "Runtime health, engines and developer options") +
      `<b>Runtime</b>` +
      row("OpenCode engine", "Local runtime for agents and tools", '<span class="ok">● Connected</span>') +
      row("Rig engine", "In-process Rust agent", '<span class="ok">● Ready</span>') +
      row("Default engine", "Auto routes by task; you can always override", '<select class="in" style="width:140px"><option>Auto</option><option>OpenCode</option><option>Rig</option></select>') +
      `<div style="margin-top:22px"><b>How agents run here</b></div>` +
      [["Shell commands", "Asks you"], ["File edits", "Asks you"], ["Web fetches", "Asks you"], ["MCP tools", "Asks you"], ["Files outside authorized folders", "Asks you"], [".env files", "Asks you"]]
        .map((item) => row(item[0], 0, item[1]))
        .join("") +
      `<div style="margin-top:22px"><b>Developer</b></div>` +
      row("Developer mode", "Debug tools and diagnostics", toggle("dev")) +
      row("Local cache", cacheSummary(), '<button class="ol" data-a="cacherepair">Repair</button>') +
      row("Repair and reset", "Progress, cancel, repair and reset", '<button class="ol" data-a="cacheopen">Open</button>') +
      diagnostics();
  }

  if (state.sub === "providers") {
    content = `<div class="row"><div><h1 style="margin:0">AI Providers</h1><div class="mu">Keys stay on this device.</div></div><span class="sp"></span><button class="pb" data-a="pa">Connect a provider</button></div><div class="cd" style="margin-top:18px">${state.prov
      .map(
        (provider) =>
          `<div class="row sr" style="padding:14px 16px"><div><b>${escapeHtml(provider.n)}</b> <span class="ok sm">● Ready to use</span><div class="mu sm">${escapeHtml(provider.d)}</div></div><span class="sp"></span><button class="ol" data-a="pd" data-v="${provider.id}">Disconnect</button></div>`,
      )
      .join("")}</div>`;
  }

  if (state.sub === "ollama") {
    /* The runtime is the authority. A runtime that is not running is said
       so, rather than shown as an empty list. */
    const runtime = state.ollState || { running: false, reason: "", loaded: false };
    const budgetGb = ((runtime.budget || 0) / 1024).toFixed(1);
    const banner = runtime.loaded
      ? runtime.running
        ? `<div class="cd pad ok" style="margin:12px 0">● Ollama running (${state.oll.length} models)</div>`
        : `<div class="cd pad er" style="margin:12px 0">● Ollama is not running. ${escapeHtml(runtime.reason || "")}</div>`
      : `<div class="cd pad" style="margin:12px 0">Reading the local runtime…</div>`;
    content =
      heading("Ollama", "Connect to Ollama and manage local models") +
      `<div class="cd pad"><div class="row"><b>Configuration</b><span class="sp"></span><button class="ib" data-a="ollr" aria-label="Refresh">${ic("cl")}</button></div>${banner}${state.oll
        .map((model, index) => {
          /* An embedding model cannot answer a chat, so it is shown but not
             offered as a choice. */
          const chosen = state.model === `ollama/${model.id}`;
          const dot = `<span class="dot" style="background:${chosen ? "var(--ac)" : "var(--ln)"}"></span>`;
          const label = `<b style="flex:1">${escapeHtml(model.n)}</b><span class="mu sm">${escapeHtml(model.s)} · ${escapeHtml(model.f)}</span>`;
          if (model.embedding) {
            return `<div class="pr cd" style="margin-bottom:6px">${dot}${label}</div>`;
          }
          return `<button class="pr cd" style="margin-bottom:6px" data-a="os" data-v="${index}">${dot}${label}</button>`;
        })
        .join("")}<div class="mu sm">Fit is estimated for this machine's VRAM${budgetGb !== "0.0" ? ` (${budgetGb} GB is left for local models)` : ""}.</div></div>`;
  }

  if (state.sub === "appearance") {
    content =
      heading("Appearance", "Theme, language and window") +
      `<b>Theme</b><div class="row" role="radiogroup" aria-label="Theme" style="margin:10px 0 18px">${["system", "light", "dark"]
        .map(
          (theme) =>
            `<button class="cd pad" role="radio" aria-checked="${state.theme === theme}" style="width:130px;${state.theme === theme ? "border-color:var(--ac)" : ""}" data-a="th" data-v="${theme}">${theme[0].toUpperCase() + theme.slice(1)}</button>`,
        )
        .join("")}</div>` +
      row("Language", "Preferred language", '<select class="in" style="width:150px"><option>English</option></select>') +
      row("Hide titlebar", "Useful for tiling windows", toggle("hidebar")) +
      row("Display menu bar", "Show the native menu bar", toggle("menubar"));
  }

  if (state.sub === "keys") {
    const assigned = state.models.filter((model) => state.shortcuts[model.id]).length;
    content =
      heading("Keyboard shortcuts", "Keys that switch to the models you use most") +
      `<div class="row"><b>Model shortcuts</b> <span class="mu sm">${assigned} of ${state.models.length} keys set</span><span class="sp"></span><button class="pb" data-a="shortcutadd">+ Add model shortcut</button></div>` +
      state.models
        .map((model) => {
          const key = state.shortcuts[model.id];
          const control = key
            ? `<button class="kb" data-a="shortcut" data-v="${escapeHtml(model.id)}" title="Change this shortcut">${escapeHtml(shortcutLabel(key))}</button>`
            : `<button class="ol" data-a="shortcut" data-v="${escapeHtml(model.id)}">Assign a key</button>`;
          return row(escapeHtml(model.n), 0, control);
        })
        .join("") +
      `<div style="margin-top:22px"><b>Chat</b></div>` +
      [["New chat", "Ctrl+N"], ["Command palette", "Ctrl+K"], ["Next saved model", "Ctrl+Shift+M"], ["Cycle reasoning", "Ctrl+Alt+T"]]
        .map((key) => row(key[0], 0, `<span class="kb">${key[1]}</span>`))
        .join("");
  }

  if (state.sub === "updates") {
    /* The backend is the authority on the versions and on the update mode,
       so the screen says what it said. The updater itself is built with
       the installer, so the controls that would use it are disabled with
       the reason rather than left as buttons that do nothing. */
    const update = state.update || {};
    const opencode = state.engines.opencode || {};
    const rig = state.engines.rig || {};
    const mode = update.mode || "off";
    const modeOptions = [
      ["off", "Off"],
      ["notify", "Notify me"],
      ["install_when_idle", "Install when idle"],
    ]
      .map(
        ([value, label]) =>
          `<option value="${value}" ${mode === value ? "selected" : ""}>${label}</option>`,
      )
      .join("");
    const modeNote =
      mode === "off"
        ? "Off. XELOXY never looks for a new engine version."
        : "XELOXY may look for a new engine version once the updater is built.";
    content =
      heading("Updates", "App and engine versions. XELOXY never reaches for a version on its own.") +
      `<div class="cd pad"><b>XELOXY app</b>${row("Current version", 0, `<span class="mu">${escapeHtml(state.appVersion || "Not reported")}</span>`)}${row("How updates arrive", "XELOXY has no in-app updater yet. A new version comes with a new installer.", '<span class="mu sm">Installer</span>')}<div class="row"><button class="ol" disabled title="There is no in-app updater yet, so there is nothing to check">Check now</button><button class="ol" disabled title="There is no in-app updater yet, so there is nothing to download">Download</button></div></div><div class="cd pad" style="margin-top:14px"><b>OpenCode engine</b> <span class="mu sm">${escapeHtml(opencode.source || "")}</span>${row("Installed version", 0, `<span class="mu">${escapeHtml(opencode.version || "Not reported")}</span>`)}${row("Update mode", modeNote, `<select class="in" style="width:170px" data-a="updatemode">${modeOptions}</select>`)}<div class="row"><button class="ol" disabled title="The updater is built with the installer, so there is nothing to check yet">Check now</button><button class="ol" disabled title="No update has been installed, so there is no earlier version to go back to">Roll back</button></div><div class="mu sm" style="margin-top:10px">${escapeHtml(opencode.update_note || "")}</div></div><div class="cd pad" style="margin-top:14px"><b>Rig engine</b>${row("Built-in version", 0, `<span class="mu">${escapeHtml(rig.version || "Not reported")}</span>`)}<div class="mu sm">Rig is updated together with XELOXY releases.</div></div>`;
  }

  if (state.sub === "account") {
    /* The backend is the authority on the profile, so the screen says what
       it said: whether a password is set, and whether the profile is
       locked right now. */
    const profile = state.profile || {};
    const hasPassword = !!profile.has_password;
    const initial = (state.profileName || "L").trim().slice(0, 1).toUpperCase() || "L";
    const autoLockOptions = [
      [0, "Never"],
      [5, "5 minutes"],
      [30, "30 minutes"],
    ]
      .map(
        ([value, label]) =>
          `<option value="${value}" ${Number(state.autoLock) === value ? "selected" : ""}>${label}</option>`,
      )
      .join("");
    const lockControl = hasPassword
      ? '<button class="ol" data-a="locknow">Lock now</button>'
      : '<button class="ol" disabled title="Set a password first, then the profile can be locked">Lock now</button>';
    content =
      heading("Account", "Local profile. Everything stays on this device.") +
      `<div class="cd pad row"><span class="logo" style="border-radius:50%;width:40px;height:40px">${escapeHtml(initial)}</span><div><b>${escapeHtml(state.profileName || "Local profile")}</b><div class="mu sm">Local profile</div></div><span class="sp"></span><button class="ol" data-a="editname">Edit name</button></div>` +
      row(
        "Password",
        hasPassword
          ? "Locks access to the app. Provider keys stay in the Windows vault."
          : "No password is set, so the app opens without one.",
        `<button class="ol" data-a="password">${hasPassword ? "Change password" : "Set password"}</button>`,
      ) +
      row(
        "Auto-lock",
        hasPassword
          ? "Lock after the app has been left alone."
          : "Needs a password. Set one first.",
        `<select class="in" style="width:150px" data-a="autolock" ${hasPassword ? "" : "disabled"}>${autoLockOptions}</select>`,
      ) +
      row(
        "Lock now",
        hasPassword ? "Ask for the password again." : "Set a password first, then the profile can be locked.",
        lockControl,
      ) +
      row("Switch profile", "Each profile has its own data folder", '<button class="ol" data-a="switchprofile">Switch</button>') +
      row("Back up or restore", "Export this profile to a file", '<button class="ol" data-a="exportprofile">Export</button>') +
      row("Delete profile", "Removes this profile and its data after confirmation", '<button class="ol er" data-a="deleteprofile">Delete</button>');
  }

  if (state.sub === "voice") content = voiceSettings();
  if (state.sub === "skills") content = skillSettings();
  if (state.sub === "integrations") content = integrations();

  return `<div class="set">${nav}<div class="sc"><div style="max-width:760px;margin:0 auto">${content}</div></div></div>`;
}

/* Development fixtures.
   ---------------------------------------------------------------------------
   This module is sample data for building and comparing the UI before the
   backend is wired. It is loaded only when the backend reports that the
   development UI is on AND the page asks for it with ?fixtures=1.

   It is never imported by a release build, and every value it provides is
   marked as sample in the interface. Nothing here may be presented to the
   person as a real provider, engine, MCP server, automation or connection.
   --------------------------------------------------------------------------- */

export const fixtures = {
  skills: [
    {
      id: 1,
      n: "Code review",
      d: "Reviews a change for bugs, tests and style.",
      src: "Built in",
      on: 1,
      scope: "All workspaces",
      tools: ["Read files"],
      used: 5,
      body: "# Code review\nUse when the user asks for a review. Read the diff, list risks, suggest tests.",
    },
    {
      id: 2,
      n: "Document drafting",
      d: "Drafts and edits text documents in the workspace.",
      src: "Built in",
      on: 1,
      scope: "All workspaces",
      tools: ["Read files", "Write files"],
      used: 2,
      body: "# Document drafting\nAsk for the audience, then draft in the workspace.",
    },
    {
      id: 3,
      n: "Weekly report builder (sample)",
      d: "Builds a weekly summary from workspace files.",
      src: "Mine",
      on: 0,
      scope: "All workspaces",
      tools: ["Read files"],
      used: 0,
      body: "# Weekly report builder\nCollect changes from the week and summarize them.",
    },
    {
      id: 4,
      n: "Release checklist (sample)",
      d: "Steps to ship a build of this project.",
      src: "Workspace: XELOXY app",
      on: 1,
      scope: "XELOXY app",
      tools: ["Run commands"],
      used: 1,
      body: "# Release checklist\nRun the gate, build, smoke test.",
    },
  ],

  board: [
    {
      id: 101,
      n: "To do",
      cards: [
        { id: 1, t: "Wire the engine updater", d: "", lb: [3], due: "", ck: [], cm: [], cmc: 0, dep: 0 },
        {
          id: 2,
          t: "Local profile lock",
          d: "Argon2id hash and auto-lock.",
          lb: [4],
          due: "2026-11-30",
          ck: [
            { t: "Hash", done: 1 },
            { t: "Throttle", done: 0 },
          ],
          cm: ["Sample comment"],
          cmc: 1,
          dep: 0,
        },
      ],
    },
    { id: 102, n: "In progress", cards: [{ id: 3, t: "Model picker data", d: "", lb: [1], due: "", ck: [], cm: [], cmc: 0, dep: 1 }] },
    { id: 103, n: "Review", cards: [] },
    { id: 104, n: "Done", cards: [{ id: 4, t: "Dashboard reminders", d: "", lb: [0], due: "", ck: [], cm: [], cmc: 0, dep: 0 }] },
  ],

  autos: [
    {
      id: 1,
      n: "Morning summary (sample)",
      p: "Summarize yesterday activity and list open tasks.",
      ws: 1,
      type: "daily",
      time: "09:00",
      day: "Mon",
      every: 60,
      on: 1,
      nf: 1,
      runs: [
        { t: "Today 09:00", s: "Succeeded" },
        { t: "Yesterday 09:00", s: "Needs approval" },
      ],
    },
  ],

  todos: [
    { id: 1, t: "Review the weekly report (sample)", due: 0, type: "none", done: 0, fired: 0 },
  ],

  msgs: [
    { k: "me", t: "Make the vault test use its own temporary index." },
    { k: "think", t: "I should check how the index path is resolved before changing the test.", d: 1, o: 0 },
    { k: "read", f: "vault.rs", d: 1 },
    { k: "edit", f: "vault.rs", d: 1, c: 1 },
    { k: "ai", t: "Done. The test now writes to its own temporary index and cleans up afterwards." },
  ],

  /* Child agents shown only by the development fixture. The sample marker
     keeps them from being mistaken for work started by the person. */
  subagents: [
    { id: "sample-child-1", parent_id: "11", agent: "Reviewer (sample)", title: "Check the vault change", status: "working", current_turn: true, can_stop: true, created_at: 0 },
    { id: "sample-child-2", parent_id: "11", agent: "Test runner (sample)", title: "Run the focused tests", status: "attention", attention: "permission", current_turn: true, can_stop: true, created_at: 0 },
    { id: "sample-child-3", parent_id: "10", agent: "Explorer (sample)", title: "Find the storage root", status: "done", outcome: "succeeded", current_turn: false, can_stop: false, created_at: 0 },
  ],

  mcp: [
    { id: 1, n: "filesystem", f: "Local process", d: "Running on this computer", s: "ok" },
    { id: 2, n: "github", f: "Remote (URL)", d: "Sign in with your account", s: "auth" },
    { id: 3, n: "notes-sync", f: "Remote (URL)", d: "Could not reach the server", s: "fail" },
  ],

  prov: [
    { id: "nvidia-nim", n: "NVIDIA NIM", d: "Key stored in the vault", on: 1, local: false },
    { id: "openrouter", n: "OpenRouter", d: "Key stored in the vault", on: 1, local: false },
  ],

  allp: [
    { id: "openai", n: "OpenAI" },
    { id: "anthropic", n: "Anthropic" },
    { id: "google-gemini", n: "Google Gemini" },
    { id: "mistral", n: "Mistral" },
    { id: "groq", n: "Groq" },
    { id: "opencode-zen", n: "OpenCode Zen" },
  ],

  oll: [
    { id: "phi4-mini:latest", n: "phi4-mini:latest", s: "2.3 GB", f: "Fits 6 GB" },
    { id: "gemma4:e2b-it-qat", n: "gemma4:e2b-it-qat", s: "4 GB", f: "Fits 6 GB" },
    { id: "qwen3-embedding:0.6b", n: "qwen3-embedding:0.6b", s: "609 MB", f: "Embeddings only" },
    { id: "sample-70b-q4", n: "sample-70b-q4", s: "40 GB", f: "Too large for 6 GB" },
  ],

  grants: ["Write files inside src/", "Run cargo test"],
  folders: ["E:/Projects/xeloxy-app", "F:/Video Projects"],

  ws: [
    {
      id: "1",
      key: 1,
      n: "XELOXY app",
      c: "#7f77dd",
      open: true,
      chats: [
        { id: "11", t: "Vault test isolation" },
        { id: "12", t: "Installer defaults" },
      ],
    },
    { id: "2", key: 2, n: "Research paper", c: "#5ad1c8", open: false, chats: [{ id: "21", t: "Zenodo preparation" }] },
  ],

  models: [
    { id: "nem", n: "Nemotron 3.5 Lightning 30B", p: "NVIDIA NIM", e: ["low", "medium", "high"], model: "nvidia/nemotron-3.5-lightning-30b-a3b", pid: "nvidia-nim", local: false, voice: true, ttft: 90 },
    { id: "sup", n: "Nemotron 3.5 Super VL 120B", p: "NVIDIA NIM", e: [], model: "nvidia/nemotron-3.5-super-vl-120b-a12b", pid: "nvidia-nim", local: false, voice: true, ttft: 120 },
    { id: "or", n: "DeepSeek V4.1 Flash", p: "OpenRouter", e: ["low", "high"], model: "deepseek/deepseek-v4.1-flash", pid: "openrouter", local: false, voice: true, ttft: 300 },
    { id: "phi", n: "phi4-mini", p: "Ollama (local)", e: [], model: "phi4-mini:latest", pid: "ollama", local: true, voice: true, ttft: 180 },
  ],

  eff: { nem: "high" },
  pins: ["11"],
  mpin: ["nem"],
  cur: "11",
  nws: 1,
  model: "nem",
  profileName: "Sajjad",

  /* The engine states the dashboard reports. */
  engines: {
    opencode: { state: "model_ready", label: "Model ready", ok: true, reason: "" },
    rig: { state: "ready", label: "Ready", ok: true, reason: "" },
  },

  /* The activity line. The reference marks its sample content in brackets,
     so the sample is never mistaken for a real event. */
  recent: ["(Sample content)"],
};

/* Put the sample data into the store. */
export function applyFixtures(state) {
  Object.assign(state, fixtures);
  state.fixtures = true;
  state.skills = fixtures.skills.map((s) => ({ ...s }));
  state.board = fixtures.board.map((column) => ({
    ...column,
    cards: column.cards.map((card) => ({ ...card, ck: [...card.ck], cm: [...card.cm] })),
  }));
  state.autos = fixtures.autos.map((a) => ({ ...a, runs: [...a.runs] }));
  state.todos = fixtures.todos.map((t) => ({ ...t }));
  state.msgs = fixtures.msgs.map((m) => ({ ...m }));
  state.fixtureMsgs = fixtures.msgs.map((m) => ({ ...m }));
  state.subagents = fixtures.subagents.map((child) => ({ ...child }));
  state.subagentsExpanded = true;
  state.mcp = fixtures.mcp.map((m) => ({ ...m }));
  state.prov = fixtures.prov.map((p) => ({ ...p }));
  state.oll = fixtures.oll.map((o) => ({ ...o }));
  state.ollState = { running: true, reason: "", budget: 6144, loaded: true };
  state.ws = fixtures.ws.map((w) => ({ ...w, chats: [...w.chats] }));
  state.models = fixtures.models.map((m) => ({ ...m, e: [...m.e] }));
  state.voiceBrain = "";
  state.voiceSelection = {
    brain: {
      id: "nem",
      display_name: "Nemotron 3.5 Lightning 30B",
      ttft_ms: 90,
    },
    tts: null,
    stt: null,
    rationale: "The fastest model that can answer out loud.",
  };
  state.eff = { ...fixtures.eff };
  state.pins = [...fixtures.pins];
  state.mpin = [...fixtures.mpin];
  state.shortcuts = { ...(fixtures.shortcuts || {}) };
  state.allp = fixtures.allp.map((provider) =>
    typeof provider === "string" ? { id: provider, n: provider } : { ...provider },
  );
  state.grants = [...fixtures.grants];
  state.folders = [...fixtures.folders];
  state.engines = { ...fixtures.engines };
  state.recent = [...fixtures.recent];
}

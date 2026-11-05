/* ============================================================
   XELOXY interface engine
   - nano-cube 3D avatar (WebGL) with a 2D canvas fallback
   - FFT-style waveforms (agent card + speech bubble)
   - rotating globe, CPU/RAM meter
   - provider directory, voice picker, migration wizard
   - live telemetry over SSE
   ============================================================ */

import { createNanoCubeAvatar } from "/assets/avatar/nanocube.js";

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
  voices: [],
  selection: null,
  listening: false,
  speaking: false,
  activity: [],
  usage: null,
  breakers: [],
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

function renderStatus() {
  const s = state.status;
  if (!s) return;

  const dot = $("#engine-dot");
  const engineState = s.engine?.state || "stopped";
  const online = engineState === "ready";
  dot.classList.toggle("off", !online);
  $("#engine-state").textContent =
    engineState === "ready"
      ? "Running via OpenCode"
      : engineState === "starting"
        ? "Starting…"
        : engineState === "degraded"
          ? "Degraded (restarting)"
          : engineState === "failed"
            ? "Engine failed"
            : "Stopped";

  $("#model-chip").textContent =
    s.providers_connected > 0
      ? `${s.providers_connected}/${s.providers_total} providers connected`
      : "No provider connected";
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
  if (connected.length === 0) {
    label.textContent = "Any LLM via API";
  } else if (connected.length === 1) {
    label.textContent = connected[0].definition.name;
  } else {
    label.textContent = `Auto-Route (${connected.length} connected)`;
  }
  renderStatus();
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
  const li = document.createElement("li");
  li.innerHTML = `<span class="act-ico ${cls}">${icon}</span><div>${html}<span class="act-time">just now</span></div>`;
  list.prepend(li);
  while (list.children.length > 8) list.lastChild.remove();
}

/* ------------------------------------------------------------
   Modal
   ------------------------------------------------------------ */

const modal = {
  open(title, bodyHtml) {
    $("#modal-title").textContent = title;
    $("#modal-body").innerHTML = bodyHtml;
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
        ...(d.tags || []).slice(0, 2).map((t) => `<span class="p-tag">${t}</span>`),
      ].join("");
      const btn = p.connected
        ? `<button class="connect-btn connected disconnect" data-id="${d.id}" data-action="disconnect">✓ Connected — click to disconnect</button>`
        : `<button class="connect-btn" data-id="${d.id}" data-action="connect">Connect</button>`;
      const key = p.masked_key ? `<div class="p-meta">key ${p.masked_key}</div>` : "";
      return `<div class="provider-card">
        <div class="p-name">${d.name}</div>
        <div class="p-meta">${d.base_url}</div>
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
      } catch (err) {
        toast(err.message, true);
      }
    });
  });
}

$("#model-selector").addEventListener("click", () => openProviderDirectory());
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

async function sendPrompt(text) {
  const prompt = (text ?? $("#prompt").value).trim();
  if (!prompt) return;
  $("#prompt").value = "";
  setAgentSteps([`Routing: "${prompt.slice(0, 34)}…"`, "Selecting best model…", "Waiting for reply…"]);
  state.speaking = true;

  try {
    const data = await api("/api/chat", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ message: prompt }),
    });
    setBubbleReply(data.reply);
    $("#task-chip").textContent = data.task?.replace(/([a-z])([A-Z])/g, "$1 $2") || "Done";
    pushActivity("✓", "green", `<b>Replied via</b> ${escapeHtml(data.model?.display_name || "model")}`);
    setAgentSteps([
      `Task: ${data.task}`,
      `Model: ${data.model?.display_name}`,
      `Score: ${Number(data.score).toFixed(2)}`,
      "Ready to help!",
    ]);
    // Speak the reply when a text to speech voice is connected.
    if (state.selection && state.selection.tts) {
      speakText(data.reply);
    }
  } catch (err) {
    toast(err.message, true);
    setAgentSteps(["Routing failed", err.message.slice(0, 40), "Connect a provider", "Ready to help!"]);
  } finally {
    // Do not clear the flag while the reply is still being spoken.
    if (!voice.playing) state.speaking = false;
  }
}

$("#send-btn").addEventListener("click", () => sendPrompt());
$("#prompt").addEventListener("keydown", (e) => {
  if (e.key === "Enter") sendPrompt();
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

function setAgentSteps(steps) {
  const list = $("#agent-steps");
  list.innerHTML = steps
    .map((s) => `<li><span class="tick">✓</span>${escapeHtml(s)}</li>`)
    .join("");
}

/* ------------------------- voice input ------------------------- */

const SpeechRecognition = window.SpeechRecognition || window.webkitSpeechRecognition;
let recognition = null;

function toggleListening() {
  if (state.listening) {
    if (voice.recorder) {
      stopRecording();
    } else {
      state.listening = false;
      $("#mic-btn").classList.remove("listening");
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

$("#mic-btn").addEventListener("click", toggleListening);
$("#mic-header").addEventListener("click", toggleListening);

/* ------------------------- misc buttons ------------------------- */

$$(".nav-item").forEach((item) => {
  item.addEventListener("click", () => {
    $$(".nav-item").forEach((i) => i.classList.remove("active"));
    item.classList.add("active");
    const view = item.dataset.view;
    if (view === "settings") openProviderDirectory();
    if (view === "mcp") openConnectors();
    if (view === "skills") openSkills();
    if (view === "knowledge") openKnowledge();
  });
});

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

$$(".quick").forEach((btn) => {
  btn.addEventListener("click", () => {
    const action = btn.dataset.action;
    if (action === "More") {
      openProviderDirectory();
      return;
    }
    $("#prompt").value = `${action}: `;
    $("#prompt").focus();
  });
});

$$(".cap").forEach((btn) => {
  btn.addEventListener("click", () => {
    const cap = btn.dataset.cap;
    if (cap === "Voice") toggleListening();
    else if (cap === "Chat") $("#prompt").focus();
    else toast(`${cap} — coming online`);
  });
});

$$(".pill-action").forEach((btn) => {
  btn.addEventListener("click", () => {
    if (btn.dataset.pill === "Take Screenshot") {
      openVision();
      return;
    }
    toast(`${btn.dataset.pill} - coming online`);
  });
});

$$(".cap").forEach((btn) => {
  if (btn.dataset.cap === "Analyze") {
    btn.addEventListener("click", () => openVision());
  }
});

$("#see-all").addEventListener("click", () => openProviderDirectory());
$("#usage-selector").addEventListener("click", () => openUsage());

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
      if (data.type === "provider_health") refreshProviders();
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
   Avatar: 3D nano-cube face, with a 2D canvas fallback
   ------------------------------------------------------------ */

const avatar = {
  canvas: $("#avatar-canvas"),
  particles: [],
  t: 0,
  mouth: 0,
  viseme: "rest",
  /* The live 3D avatar. Null when WebGL is unavailable, in which case
     the 2D canvas hologram below stays on screen. */
  three: null,
  state: "idle",
};

function initAvatar(cubeBudget) {
  const canvas = avatar.canvas;
  const resize = () => {
    canvas.width = canvas.clientWidth * devicePixelRatio;
    canvas.height = canvas.clientHeight * devicePixelRatio;
  };
  resize();
  window.addEventListener("resize", resize);

  const count = 150;
  for (let i = 0; i < count; i += 1) {
    avatar.particles.push({
      angle: Math.random() * Math.PI * 2,
      radius: 0.18 + Math.random() * 0.42,
      speed: 0.0015 + Math.random() * 0.004,
      size: 0.6 + Math.random() * 1.8,
      y: Math.random(),
      drift: 0.0004 + Math.random() * 0.0012,
      hue: Math.random() > 0.5 ? 187 : 265,
    });
  }

  /* Try the real 3D face. It returns null when WebGL is missing, so the
     2D hologram stays as the low-power fallback. */
  const glCanvas = $("#avatar-webgl");
  if (glCanvas) {
    avatar.three = createNanoCubeAvatar({
      canvas: glCanvas,
      container: glCanvas.parentElement,
      /* The hardware layer decides how many cubes the machine may carry.
         A budget of zero means the CPU-only tier, where the 3D face is
         skipped and the 2D hologram stays on screen. */
      cubeBudget,
      onLost: () => {
        /* The GPU context went away: fall back to the 2D canvas. */
        avatar.three = null;
        glCanvas.hidden = true;
        canvas.hidden = false;
      },
    });
    if (avatar.three) {
      glCanvas.hidden = false;
      canvas.hidden = true;
    }
  }
}

/* Route an animation state to whichever avatar is live. */
function setAvatarState(name) {
  avatar.state = name;
  if (avatar.three) avatar.three.setState(name);
  const chip = $("#task-chip");
  if (chip && name !== "idle") {
    chip.textContent = name.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
  }
}

function drawAvatar() {
  if (avatar.three) return; // the 3D avatar renders itself
  const canvas = avatar.canvas;
  const ctx = canvas.getContext("2d");
  const w = canvas.width;
  const h = canvas.height;
  avatar.t += 1;

  ctx.clearRect(0, 0, w, h);
  const cx = w / 2;
  const cy = h * 0.56;
  const scale = Math.min(w, h) / 620;

  /* pedestal glow */
  const pedestal = ctx.createRadialGradient(cx, h * 0.86, 10, cx, h * 0.86, 240 * scale);
  pedestal.addColorStop(0, "rgba(53, 230, 255, 0.30)");
  pedestal.addColorStop(0.5, "rgba(139, 92, 246, 0.12)");
  pedestal.addColorStop(1, "rgba(0, 0, 0, 0)");
  ctx.fillStyle = pedestal;
  ctx.beginPath();
  ctx.ellipse(cx, h * 0.86, 250 * scale, 60 * scale, 0, 0, Math.PI * 2);
  ctx.fill();

  /* rotating rings */
  for (let r = 0; r < 3; r += 1) {
    const radius = (120 + r * 46) * scale;
    const squash = 0.28;
    ctx.save();
    ctx.translate(cx, h * 0.84);
    ctx.rotate(avatar.t * 0.004 * (r % 2 === 0 ? 1 : -1) + r);
    ctx.strokeStyle = `rgba(${r === 1 ? "139, 92, 246" : "53, 230, 255"}, ${0.5 - r * 0.12})`;
    ctx.lineWidth = 1.4 * scale;
    ctx.beginPath();
    ctx.ellipse(0, 0, radius, radius * squash, 0, 0, Math.PI * 2);
    ctx.stroke();
    /* orbit node */
    const nodeAngle = avatar.t * 0.02 + r * 2.1;
    ctx.fillStyle = "rgba(53, 230, 255, 0.9)";
    ctx.beginPath();
    ctx.arc(Math.cos(nodeAngle) * radius, Math.sin(nodeAngle) * radius * squash, 2.6 * scale, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  /* holographic bust: layered silhouette */
  const bob = Math.sin(avatar.t * 0.02) * 6 * scale;
  const bodyGrad = ctx.createLinearGradient(cx, cy - 180 * scale, cx, cy + 160 * scale);
  bodyGrad.addColorStop(0, "rgba(53, 230, 255, 0.34)");
  bodyGrad.addColorStop(0.45, "rgba(139, 92, 246, 0.26)");
  bodyGrad.addColorStop(1, "rgba(217, 70, 239, 0.10)");

  ctx.save();
  ctx.translate(0, bob);
  ctx.fillStyle = bodyGrad;
  ctx.shadowColor = "rgba(53, 230, 255, 0.55)";
  ctx.shadowBlur = 26 * scale;

  /* head */
  ctx.beginPath();
  ctx.ellipse(cx, cy - 118 * scale, 62 * scale, 76 * scale, 0, 0, Math.PI * 2);
  ctx.fill();

  /* neck + shoulders */
  ctx.beginPath();
  ctx.moveTo(cx - 34 * scale, cy - 52 * scale);
  ctx.quadraticCurveTo(cx - 30 * scale, cy - 20 * scale, cx - 120 * scale, cy + 40 * scale);
  ctx.quadraticCurveTo(cx - 150 * scale, cy + 120 * scale, cx - 150 * scale, cy + 170 * scale);
  ctx.lineTo(cx + 150 * scale, cy + 170 * scale);
  ctx.quadraticCurveTo(cx + 150 * scale, cy + 120 * scale, cx + 120 * scale, cy + 40 * scale);
  ctx.quadraticCurveTo(cx + 30 * scale, cy - 20 * scale, cx + 34 * scale, cy - 52 * scale);
  ctx.closePath();
  ctx.fill();
  ctx.restore();

  /* face hint: eyes */
  const eyeY = cy - 128 * scale + bob;
  const blink = Math.sin(avatar.t * 0.05) > 0.97 ? 0.15 : 1;
  for (const side of [-1, 1]) {
    ctx.fillStyle = "rgba(233, 250, 255, 0.95)";
    ctx.shadowColor = "rgba(53, 230, 255, 0.9)";
    ctx.shadowBlur = 12 * scale;
    ctx.beginPath();
    ctx.ellipse(cx + side * 22 * scale, eyeY, 9 * scale, 4.5 * scale * blink, 0, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.shadowBlur = 0;

  /* face hint: mouth, driven by the viseme frames while speaking */
  const mouthY = cy - 92 * scale + bob;
  const openness = avatar.mouth || 0;
  const viseme = avatar.viseme || "rest";
  let mouthW = 15 * scale;
  let mouthH = 1.6 * scale + openness * 13 * scale;
  if (viseme === "wide") mouthW = 23 * scale;
  if (viseme === "round") {
    mouthW = 9 * scale;
    mouthH = 3 * scale + openness * 11 * scale;
  }
  if (viseme === "narrow") {
    mouthW = 19 * scale;
    mouthH = 1.4 * scale + openness * 4 * scale;
  }
  if (viseme === "closed" || viseme === "rest") mouthH = 1.6 * scale;
  ctx.fillStyle = "rgba(233, 250, 255, 0.92)";
  ctx.shadowColor = "rgba(217, 70, 239, 0.85)";
  ctx.shadowBlur = 10 * scale;
  ctx.beginPath();
  ctx.ellipse(cx, mouthY, mouthW, Math.max(mouthH, 1.2 * scale), 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.shadowBlur = 0;

  /* scan lines */
  ctx.strokeStyle = "rgba(53, 230, 255, 0.05)";
  ctx.lineWidth = 1;
  const scanY = ((avatar.t * 1.4) % (h * 0.7)) + h * 0.15;
  ctx.beginPath();
  ctx.moveTo(cx - 170 * scale, scanY);
  ctx.lineTo(cx + 170 * scale, scanY);
  ctx.stroke();

  /* particle field */
  for (const p of avatar.particles) {
    p.angle += p.speed * (state.speaking ? 2.4 : 1);
    p.y -= p.drift;
    if (p.y < -0.05) p.y = 1.05;
    const px = cx + Math.cos(p.angle) * p.radius * 300 * scale;
    const py = h * 0.15 + p.y * h * 0.72 + Math.sin(p.angle * 3) * 8 * scale;
    ctx.fillStyle = `hsla(${p.hue}, 95%, 70%, ${0.35 + 0.4 * Math.sin(p.angle * 2)})`;
    ctx.beginPath();
    ctx.arc(px, py, p.size * scale, 0, Math.PI * 2);
    ctx.fill();
  }

  /* floating cubes */
  for (let i = 0; i < 5; i += 1) {
    const a = avatar.t * 0.008 + i * 1.256;
    const px = cx + Math.cos(a) * (200 + i * 26) * scale;
    const py = h * 0.3 + Math.sin(a * 1.4) * 90 * scale + i * 18 * scale;
    const size = (7 + i * 2.4) * scale;
    ctx.save();
    ctx.translate(px, py);
    ctx.rotate(a);
    ctx.strokeStyle = `rgba(${i % 2 ? "139, 92, 246" : "53, 230, 255"}, 0.55)`;
    ctx.lineWidth = 1.2 * scale;
    ctx.strokeRect(-size / 2, -size / 2, size, size);
    ctx.restore();
  }
}

/* ------------------------------------------------------------
   Canvas: waveforms (agent card + bubble)
   ------------------------------------------------------------ */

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

function setBubbleReply(text) {
  const bubble = $("#bubble");
  const holder = bubble.querySelector(".bubble-text");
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
  // The bubble stays out of the way until there is something to say.
  bubble.hidden = false;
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
        avatar.mouth = frame.openness;
        avatar.viseme = frame.viseme;
        if (avatar.three) avatar.three.setMouth(frame.openness, frame.viseme);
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
  avatar.mouth = 0;
  avatar.viseme = "rest";
  if (avatar.three) {
    avatar.three.setMouth(0, "rest");
    /* The audio finished, so the speaking state is over. */
    if (avatar.state === "speaking") setAvatarState("idle");
  }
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
    $("#mic-btn").classList.add("listening");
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
  $("#mic-btn").classList.remove("listening");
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
  setAgentSteps(["Transcribing", "Sending to the STT engine", "Waiting for text"]);
  try {
    const data = await api("/api/voice/transcribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ pcm_base64: int16ToBase64(pcm), sample_rate: sampleRate }),
    });
    pushActivity("mic", "green", `<b>Heard:</b> ${escapeHtml(String(data.text).slice(0, 60))}`);
    sendPrompt(data.text);
  } catch (err) {
    toast(err.message, true);
    setAgentSteps(["Transcription failed", err.message.slice(0, 40), "Type instead", "Ready to help!"]);
  }
}

/* Browser speech recognition, used when no server STT voice is connected. */
function startWebSpeech() {
  if (!SpeechRecognition) {
    toast("Voice input needs a connected STT voice or the Web Speech API", true);
    return;
  }
  state.listening = true;
  $("#mic-btn").classList.add("listening");
  recognition = new SpeechRecognition();
  recognition.lang = "en-US";
  recognition.interimResults = false;
  recognition.onresult = (event) => {
    const text = event.results[0][0].transcript;
    $("#prompt").value = text;
    state.listening = false;
    $("#mic-btn").classList.remove("listening");
    sendPrompt(text);
  };
  recognition.onerror = () => {
    state.listening = false;
    $("#mic-btn").classList.remove("listening");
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

$$(".tool[data-tool]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const name = btn.dataset.tool;
    if (name === "Slack") {
      openConnectors("slack");
      return;
    }
    toast(`${name} is not implemented yet — see BUILD_STATUS.md`);
  });
});

$("#add-connectors")?.addEventListener("click", () => openConnectors());

/* ------------------------------------------------------------
   Main loop
   ------------------------------------------------------------ */

function frame() {
  drawAvatar();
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
  refreshVoices();
  connectEvents();
  setInterval(refreshStatus, 8000);
  setInterval(refreshHal, 15000);
  pushActivity("⚡", "blue", "<b>XELOXY online</b> — all systems nominal");

  /* The hardware layer decides how many cubes the avatar may draw, so the
     profile is read before the 3D face is built. */
  await refreshHal();
  const profile = state.hal?.profile || state.hal;
  initAvatar(profile?.avatar_cube_budget);
}

boot();

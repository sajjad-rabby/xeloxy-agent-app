/* The voice panel surrounds the persistent nano-cube canvas. */

import { state, currentModel, chatTitle } from "../state.js";
import { escapeHtml } from "../dom.js";
import { ic } from "./icons.js";

export const narrowPanel = globalThis.matchMedia?.("(max-width: 959px)");

/* Header call controls, placed at the top right like the reference. During
   a call the same group carries mute, talk and end. */
export function callControls() {
  if (state.callConnecting) {
    return `<div class="hd-call" role="group" aria-label="Call"><button class="call-pill" data-a="call" aria-label="Connecting call" disabled>${ic("phone")}<span>Connecting…</span></button></div>`;
  }
  if (!state.callActive) {
    return `<div class="hd-call" role="group" aria-label="Call"><button class="call-pill" data-a="call" aria-label="Call">${ic("phone")}<span>Call</span></button></div>`;
  }
  return `<div class="hd-call" role="group" aria-label="Call controls">
    <span class="call-pill on" aria-live="polite"><span class="dot"></span><span>On call · ${callElapsed()}</span></span>
    <button class="call-pill live" data-a="callend" aria-label="End call">${ic("phone")}<span>End call</span></button>
  </div>`;
}

function callStatusLabel() {
  if (state.callConnecting) return "Connecting…";
  if (state.callMuted) return "Microphone muted";
  if (state.speaking) return "Speaking";
  if (state.callPhase === "transcribing") return "Hearing you…";
  if (state.callBusy || state.run || state.callPhase === "thinking") return "Thinking…";
  return "Listening";
}

/* The floating call window, like a video call: the chosen avatar fills the
   window, and the speaker, microphone and end-call buttons sit along the
   bottom. The microphone listens for the whole call. */
export function callStage() {
  if (!state.callActive && !state.callConnecting) return "";
  const style = state.avStyle === "custom" && state.avImage
    ? "custom"
    : state.avStyle === "hologram"
      ? "hologram"
      : "companion";
  const visual = style === "custom"
    ? `<img class="call-stage-img" src="${escapeHtml(state.avImage)}" alt="Avatar">`
    : style === "hologram"
      ? `<img class="call-stage-img" src="/assets/avatar/portrait.jpg" alt="Avatar">`
      : companionSvgFor("call");
  return `<section class="call-stage${state.speaking ? " speaking" : ""}${state.callConnecting ? " connecting" : ""}" aria-label="Voice call">
    <div class="call-stage-visual av-mode-${style}">${visual}</div>
    <div class="call-stage-status" aria-live="polite">${escapeHtml(callStatusLabel())}${state.callActive ? ` · ${callElapsed()}` : ""}</div>
    <div class="call-stage-controls" role="group" aria-label="Call controls">
      <button class="call-stage-btn${state.callSpeakerMuted ? " muted" : ""}" data-a="callspeaker" aria-label="${state.callSpeakerMuted ? "Turn speaker on" : "Turn speaker off"}" title="${state.callSpeakerMuted ? "Turn speaker on" : "Turn speaker off"}" aria-pressed="${!!state.callSpeakerMuted}">${ic("speaker")}</button>
      <button class="call-stage-btn${state.callMuted ? " muted" : ""}" data-a="callmute" aria-label="${state.callMuted ? "Unmute microphone" : "Mute microphone"}" title="${state.callMuted ? "Unmute microphone" : "Mute microphone"}" aria-pressed="${!!state.callMuted}">${ic("mic")}</button>
      <button class="call-stage-btn end" data-a="callend" aria-label="End call" title="End call">${ic("phone")}</button>
    </div>
  </section>`;
}

/* The screens that carry the panel. The rule lives here so the shell and
   the settings screen cannot drift apart. */
export function avatarVisible() {
  return (state.view === "chat" || state.view === "new") && state.t.showav;
}

/* Map the hologram's intensity from ink navy to sapphire and pale blue.
   Keep a little source colour for the animated accents, and leave alpha alone. */
const lightPalette = `<svg aria-hidden="true" width="0" height="0" style="position:absolute">
  <defs>
    <filter id="av-sapphire" color-interpolation-filters="sRGB">
      <feColorMatrix type="saturate" values=".12"/>
      <feComponentTransfer>
        <feFuncR type="table" tableValues=".025 .05 .11 .25 .42 .73"/>
        <feFuncG type="table" tableValues=".06 .12 .22 .41 .61 .86"/>
        <feFuncB type="table" tableValues=".13 .24 .37 .62 .83 .98"/>
      </feComponentTransfer>
    </filter>
  </defs>
</svg>`;

const TABS = [
  ["activity", "Activity", "ls"],
  ["approvals", "Approvals", "shield"],
  ["identity", "Identity", "chip"],
];

function callElapsed() {
  if (!state.callStartedAt) return "00:00";
  const secs = Math.max(0, Math.floor((Date.now() - state.callStartedAt) / 1000));
  const m = String(Math.floor(secs / 60)).padStart(2, "0");
  const s = String(secs % 60).padStart(2, "0");
  return `${m}:${s}`;
}

/* The line under the name. While a run is in flight it names the task. */
function status() {
  if (state.speaking) return ["live", "sound", state.callActive ? `On call · Speaking · ${callElapsed()}` : "Speaking"];
  if (state.listening) return ["live", "mic", state.callActive ? `On call · Listening · ${callElapsed()}` : "Listening"];
  if (state.callActive) return ["live", "phone", state.callMuted ? `On call · Muted · ${callElapsed()}` : `On call · ${callElapsed()}`];
  if (state.run) {
    const title = state.cur ? chatTitle()[0] : "";
    if (!state.streamText) return ["busy", "cl", title ? `Warming up · ${title}` : "Warming up"];
    return ["busy", "write", title ? `Working on ${title}` : "Working"];
  }
  return ["ok", "", "Connected"];
}

/* The open laptop the character works at while a run is in flight, seen
   from behind and to the side, with the screen light falling on the face. */
const laptop = `<div class="av-laptop" aria-hidden="true">
        <span class="av-glow"></span><span class="av-bit"></span><span class="av-bit"></span><span class="av-bit"></span>
        <svg viewBox="0 0 100 70"><polygon class="lid" points="30,4 88,12 82,52 26,46"/><circle class="logo" cx="56" cy="29" r="4"/><polygon class="base" points="10,50 82,53 96,64 22,63"/></svg>
      </div>`;

/* Original XELOXY studio companion mascot — cozy 3D-shaded rounded owl-bot
   with matte headphones and a cyan studio accent, distinct from any other app. */
export function companionSvgFor(key = "panel") {
  const id = (name) => `av-${name}-${key}`;
  return `<svg class="av-companion" viewBox="0 0 160 160" aria-hidden="true">
  <defs>
    <radialGradient id="${id("body")}" cx="42%" cy="32%" r="65%">
      <stop offset="0%" stop-color="#f6f9fc"/>
      <stop offset="58%" stop-color="#d8e3f0"/>
      <stop offset="100%" stop-color="#8fa3bd"/>
    </radialGradient>
    <radialGradient id="${id("visor")}" cx="50%" cy="38%" r="62%">
      <stop offset="0%" stop-color="#1e293b"/>
      <stop offset="100%" stop-color="#0b1120"/>
    </radialGradient>
    <linearGradient id="${id("band")}" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#475569"/>
      <stop offset="100%" stop-color="#1e293b"/>
    </linearGradient>
    <radialGradient id="${id("cheek")}" cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color="#38bdf8" stop-opacity=".42"/>
      <stop offset="100%" stop-color="#38bdf8" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <g class="av-mascot-body">
    <!-- Subtle ear tufts -->
    <path d="M52 46 Q46 28 62 36 Z" fill="#b8c9de"/>
    <path d="M108 46 Q114 28 98 36 Z" fill="#b8c9de"/>
    <!-- Headphone band -->
    <path d="M34 80 C34 34 126 34 126 80" fill="none" stroke="url(#${id("band")})" stroke-width="11" stroke-linecap="round"/>
    <path d="M38 78 C38 40 122 40 122 78" fill="none" stroke="rgba(255,255,255,.16)" stroke-width="2" stroke-linecap="round"/>
    <!-- Torso / cozy shoulders -->
    <ellipse cx="80" cy="138" rx="44" ry="30" fill="url(#${id("body")})"/>
    <path d="M56 122 Q80 132 104 122 Q98 148 80 150 Q62 148 56 122 Z" fill="#1e293b" opacity=".12"/>
    <!-- Rounded head -->
    <rect x="40" y="38" width="80" height="76" rx="36" fill="url(#${id("body")})"/>
    <!-- Face visor -->
    <rect x="50" y="56" width="60" height="40" rx="19" fill="url(#${id("visor")})"/>
    <!-- Soft cheek glow -->
    <circle cx="58" cy="84" r="9" fill="url(#${id("cheek")})"/>
    <circle cx="102" cy="84" r="9" fill="url(#${id("cheek")})"/>
    <!-- Glossy expressive eyes -->
    <g class="av-eyes">
      <ellipse cx="67" cy="74" rx="5.5" ry="6.5" fill="#38bdf8"/>
      <ellipse cx="93" cy="74" rx="5.5" ry="6.5" fill="#38bdf8"/>
      <circle cx="69" cy="71.5" r="2.2" fill="#e0f2fe"/>
      <circle cx="95" cy="71.5" r="2.2" fill="#e0f2fe"/>
    </g>
    <!-- Gentle smile -->
    <path d="M74 85 Q80 90 86 85" fill="none" stroke="#7dd3fc" stroke-width="2.2" stroke-linecap="round"/>
    <!-- Left & right earcups -->
    <rect x="26" y="64" width="16" height="30" rx="8" fill="url(#${id("band")})"/>
    <rect x="118" y="64" width="16" height="30" rx="8" fill="url(#${id("band")})"/>
    <rect x="30" y="72" width="4" height="14" rx="2" fill="#38bdf8" class="av-led"/>
    <rect x="126" y="72" width="4" height="14" rx="2" fill="#38bdf8" class="av-led"/>
    <!-- Arms and hands sit on the front of the body so both hands stay visible inside the circle. -->
    <path class="av-arm-l" d="M50 112 Q36 118 40 130" fill="none" stroke="#b8c9de" stroke-width="9" stroke-linecap="round"/>
    <path class="av-arm-r" d="M110 112 Q124 118 120 130" fill="none" stroke="#b8c9de" stroke-width="9" stroke-linecap="round"/>
    <ellipse class="av-paw-l" cx="43" cy="130" rx="10" ry="8" fill="#f4f8fc" stroke="#9fb2c9" stroke-width="1.4"/>
    <ellipse class="av-paw-r" cx="117" cy="130" rx="10" ry="8" fill="#f4f8fc" stroke="#9fb2c9" stroke-width="1.4"/>
  </g>
</svg>`;
}

export const companionSvg = companionSvgFor("panel");

function empty(icon, title, note) {
  return `<div class="av-empty">${ic(icon)}<b>${title}</b><span>${note}</span></div>`;
}

function dayLabel(time) {
  if (!time) return "Earlier";
  const day = new Date(time);
  const today = new Date();
  const start = (date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const diff = Math.round((start(today) - start(day)) / 86400000);
  if (diff === 0) return "Today";
  if (diff === 1) return "Yesterday";
  return day.toLocaleDateString([], { month: "short", day: "numeric" });
}

function clock(time) {
  return time ? new Date(time).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) : "";
}

/* The sessions, newest first and grouped by day. The one that is running
   now is marked and carries the words as they arrive. */
function activity() {
  const sessions = state.ws
    .flatMap((workspace) => (workspace.chats || []).map((chat) => ({ ...chat, ws: workspace.n })))
    .sort((a, b) => (b.updatedAt || b.createdAt || 0) - (a.updatedAt || a.createdAt || 0))
    .slice(0, 12);
  const liveWord = (state.streamText || "").trim().slice(-90) || "Warming up…";
  if (state.run && !sessions.some((chat) => chat.id === state.cur)) {
    sessions.unshift({ id: state.cur || "", t: chatTitle()[0], ws: chatTitle()[1], updatedAt: Date.now() });
  }
  if (!sessions.length) {
    return empty("ls", "No activity yet", "Tasks you give the agent show up here, grouped by day.");
  }

  const groups = [];
  for (const chat of sessions) {
    const label = dayLabel(chat.updatedAt || chat.createdAt);
    const group = groups.find((item) => item.label === label);
    if (group) group.items.push(chat);
    else groups.push({ label, items: [chat] });
  }

  return groups
    .map(({ label, items }) => {
      const folded = !!state.avFold[label];
      const rows = folded
        ? ""
        : `<ul class="av-list">${items
            .map((chat) => {
              const live = state.run && chat.id === (state.cur || "");
              const sub = live ? liveWord : chat.ws || "";
              return `<li><button class="av-task${live ? " live" : ""}" data-a="chat" data-v="${escapeHtml(chat.id)}"${chat.id ? "" : " disabled"}><span class="av-tile">${ic(live ? "activity" : "ck")}</span><span class="av-task-txt"><b>${escapeHtml(chat.t || "New session")}</b>${sub ? `<small>${escapeHtml(sub)}</small>` : ""}<time>${live ? "Now" : clock(chat.updatedAt || chat.createdAt)}</time></span></button></li>`;
            })
            .join("")}</ul>`;
      return `<section class="av-day"><button class="av-day-h" data-a="avfold" data-v="${escapeHtml(label)}" aria-expanded="${!folded}"><b>${escapeHtml(label)}</b>${ic("down")}</button>${rows}</section>`;
    })
    .join("");
}

function approvals() {
  if (!state.approvals.length) {
    return empty("shield", "Nothing to approve", "Requests for shell, files or network wait here. Nothing is allowed automatically.");
  }
  return `<ul class="av-list">${state.approvals
    .map((item) => {
      const id = escapeHtml(item.id);
      const abandoned = item.state === "abandoned";
      const detail = [item.detail, item.project, abandoned && "Run ended"].filter(Boolean).join(" · ");
      const actions = abandoned
        ? `<button class="ol" data-a="apprd" data-v="${id}">Dismiss</button>`
        : `<button class="pb" data-a="appr" data-v="${id}" data-answer="once">Allow once</button><button class="ol er" data-a="appr" data-v="${id}" data-answer="reject">Reject</button>`;
      return `<li class="av-req"><b>${escapeHtml(item.summary || item.capability || "Permission request")}</b>${detail ? `<p>${escapeHtml(detail)}</p>` : ""}<div class="av-req-actions">${actions}</div></li>`;
    })
    .join("")}</ul>`;
}

function identity() {
  const brain = state.voiceSelection?.brain;
  const rows = [
    ["Profile", state.profileName || "Local profile"],
    ["Chat model", currentModel()?.n || (state.routing === "auto_route" ? "Chosen per task" : "Not chosen")],
    ["Voice model", brain?.display_name || brain?.id || "Chosen by the app"],
    ["Engine", state.activeEngine || state.engine || "Auto"],
    ["Camera", state.camOn ? "On" : "Off"],
  ];
  return `<dl class="av-id">${rows
    .map(([label, value]) => `<div><dt>${label}</dt><dd>${escapeHtml(String(value))}</dd></div>`)
    .join("")}</dl><button class="av-link" data-a="sub" data-v="voice">Voice settings ${ic("ch")}</button>`;
}

/* The panel stays in the page even when the screen in front of it does not
   show it. A canvas that leaves the document loses its WebGL context, and
   the face would be rebuilt every time the person moved to another screen.
   The panel is hidden instead, which takes it out of the layout in exactly
   the way the reference's absent panel does. */
export function avatarPanel(visible = true) {
  const layout = narrowPanel?.matches
    ? (state.avFloating ? "floating" : "min")
    : (state.avOpen ? "" : "min");
  const tab = TABS.some(([id]) => id === state.avTab) ? state.avTab : "activity";
  const [tone, icon, label] = status();
  const pending = state.approvals.length;
  const body = { activity, approvals, identity }[tab]();
  const working = state.run && !state.speaking ? " working" : "";
  const onCall = state.callActive ? " on-call" : "";
  const style = state.avStyle === "custom" && state.avImage
    ? "custom"
    : state.avStyle === "hologram"
      ? "hologram"
      : "companion";
  const visual = style === "custom"
    ? `<img class="av-custom-img" src="${escapeHtml(state.avImage)}" alt="Custom avatar">`
    : style === "companion"
      ? companionSvg
      : "";

  return `<aside class="av ${layout}${working}${onCall} av-mode-${style}" aria-label="Voice"${visible ? "" : " hidden"}>
    ${lightPalette}
    <div class="av-bar">
      <button data-a="cam" aria-label="Camera" title="Camera" aria-pressed="${!!state.camOn}">${ic("cm")}</button>
      <button data-a="avt" aria-label="Minimize" title="Minimize">${ic("ch")}</button>
    </div>
    <div class="av-stage">
      <div class="av-ring">
        <canvas id="av"${style === "hologram" ? "" : " hidden"}></canvas>
        <div class="avatar-fallback" id="avatar-fallback" hidden></div>
        ${visual}
        ${laptop}
      </div>
      <button class="av-opt" data-a="avmenu" aria-label="Avatar options" title="Avatar options" aria-haspopup="menu" aria-expanded="${state.pop?.t === "avmenu"}">${ic("write")}</button>
    </div>
    <button class="av-expand" data-a="avt" aria-label="Open voice panel" title="Open voice panel"></button>
    <div class="av-who">
      <b>XELOXY</b>
      <span class="av-status ${tone}" title="${escapeHtml(label)}">${icon ? ic(icon) : "<i></i>"}<span>${escapeHtml(label)}</span></span>
    </div>
    <div class="av-tabs" role="tablist" aria-label="Voice panel">
      ${TABS.map(
        ([id, name, tabIcon]) =>
          `<button role="tab" data-a="avtab" data-v="${id}" aria-selected="${tab === id}" aria-label="${name}" title="${name}">${ic(tabIcon)}${id === "approvals" && pending ? `<span class="av-badge">${pending}</span>` : ""}</button>`,
      ).join("")}
    </div>
    <div class="av-body" role="tabpanel">${body}</div>
  </aside>`;
}

/* The avatar picker modal: switch between the built-in companion, the 3D
   hologram, or upload any custom image from this device. */
export function avatarModal() {
  const style = state.avStyle === "custom" && state.avImage
    ? "custom"
    : state.avStyle === "hologram"
      ? "hologram"
      : "companion";
  const preview = style === "custom"
    ? `<img class="av-custom-img" src="${escapeHtml(state.avImage)}" alt="Custom avatar preview">`
    : style === "companion"
      ? companionSvgFor("preview")
      : `<div class="av-holo-badge">${ic("chip")}<span>3D</span></div>`;

  return `<div class="md av-md" style="width:min(460px,94vw)">
    <div class="row"><b style="font-size:16px">Change avatar</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div>
    <p class="mu sm" style="margin:6px 0 0">Pick a built-in look or upload any image from this device. It stays on this machine.</p>
    <div class="av-md-preview">
      <div class="av-ring">${preview}</div>
    </div>
    <div class="av-md-choices${state.avImage ? " has-custom" : ""}" role="radiogroup" aria-label="Avatar style">
      <button class="av-choice${style === "companion" ? " on" : ""}" role="radio" aria-checked="${style === "companion"}" data-a="avstyle" data-v="companion">
        <span class="av-choice-thumb">${companionSvgFor("choice")}</span>
        <b>Studio Companion</b>
        <span class="mu sm">Original XELOXY mascot</span>
      </button>
      <button class="av-choice${style === "hologram" ? " on" : ""}" role="radio" aria-checked="${style === "hologram"}" data-a="avstyle" data-v="hologram">
        <span class="av-choice-thumb av-holo-thumb">${ic("chip")}</span>
        <b>3D Hologram</b>
        <span class="mu sm">Nano-cube WebGL face</span>
      </button>
      ${state.avImage ? `<button class="av-choice${style === "custom" ? " on" : ""}" role="radio" aria-checked="${style === "custom"}" data-a="avstyle" data-v="custom">
        <span class="av-choice-thumb"><img class="av-custom-img" src="${escapeHtml(state.avImage)}" alt=""></span>
        <b>Custom image</b>
        <span class="mu sm">Your uploaded picture</span>
      </button>` : ""}
    </div>
    <div class="av-md-upload">
      <button class="pb" data-a="avpick">${ic("pl")} Upload custom image</button>
      ${state.avImage ? `<button class="ol er" data-a="avclear">Remove custom image</button>` : ""}
    </div>
    <div class="row" style="margin-top:16px"><span class="sp"></span><button class="pb" data-a="avdone">Done</button></div>
  </div>`;
}

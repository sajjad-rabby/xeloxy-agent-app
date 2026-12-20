/* The skills screen: a grid view and a list view of the same real skills,
   plus the add modal. There is no separate detail view. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";

const FILTERS = ["All", "Enabled", "Built in", "Mine", "Workspace"];

/* Preview-only skills. Shown only when the profile has none, so the person
   can see the layout without inventing catalog entries in the store. */
const SAMPLES = [
  {
    n: "release-checklist",
    d: "Walk through build, test and release notes before shipping.",
    src: "Built in",
    scope: "All workspaces",
    on: true,
    used: 12,
  },
  {
    n: "pr-review-notes",
    d: "Summarize a pull request with risks, tests and follow-ups.",
    src: "Mine",
    scope: "All workspaces",
    on: true,
    used: 4,
  },
  {
    n: "bug-repro-steps",
    d: "Capture clear reproduction steps and environment details.",
    src: "Built in",
    scope: "All workspaces",
    on: false,
    used: 0,
  },
];

function matchesFilter(skill) {
  if (state.skF === "All") return true;
  if (state.skF === "Enabled") return !!skill.on;
  if (state.skF === "Built in") return skill.src === "Built in";
  if (state.skF === "Mine") return skill.src === "Mine";
  if (state.skF === "Workspace") return String(skill.src).startsWith("Workspace");
  return true;
}

function monogram(name) {
  const letters = String(name || "?")
    .replace(/[^a-zA-Z0-9]+/g, " ")
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((part) => part[0] || "")
    .join("")
    .toUpperCase();
  return letters || "?";
}

/* The controls every skill row or card carries. Both views show the same
   operations, so switching the view never hides an action. */
function skillActions(skill, { sample = false } = {}) {
  if (sample) {
    return `<button class="ol" data-a="skadd">Create similar</button>`;
  }
  const approve = skill.needsReview
    ? `<button class="ol" data-a="skapprove" data-v="${escapeHtml(skill.id)}">Approve</button>`
    : "";
  return `<button class="tg ${skill.on ? "on" : ""}" data-a="skon" data-v="${escapeHtml(skill.id)}" role="switch" aria-checked="${!!skill.on}" aria-label="Enable this skill"><i></i></button>${approve}`;
}

function skillMeta(skill) {
  const review = skill.needsReview
    ? `<span class="chip sm" style="color:var(--wn)">Needs review</span>`
    : "";
  const perms = skill.perms?.length
    ? `<span class="chip sm">${escapeHtml(skill.perms.join(", "))}</span>`
    : "";
  return `${skill.d ? `<p class="sk-desc">${escapeHtml(skill.d)}</p>` : ""}<div class="row sk-tags">${[
    `<span class="chip sm">${escapeHtml(skill.src)}</span>`,
    `<span class="chip sm">${escapeHtml(skill.scope)}</span>`,
    review,
    perms,
    skill.used ? `<span class="chip sm">Used ${escapeHtml(String(skill.used))}</span>` : "",
  ].join("")}</div>`;
}

function skillCard(skill, { sample = false } = {}) {
  return `<article class="cd pad sk-card${sample ? " is-sample" : ""}">
    <div class="row sk-card-top">
      <span class="sk-mark" aria-hidden="true">${escapeHtml(monogram(skill.n))}</span>
      <div class="sk-card-copy"><b>${escapeHtml(skill.n)}</b>${skillMeta(skill)}</div>
      <div class="row sk-card-actions">${skillActions(skill, { sample })}</div>
    </div>
  </article>`;
}

function skillRow(skill, { sample = false } = {}) {
  return `<div class="sr sk-row${sample ? " is-sample" : ""}">
    <span class="sk-mark" aria-hidden="true">${escapeHtml(monogram(skill.n))}</span>
    <div class="sk-card-copy"><b>${escapeHtml(skill.n)}</b>${skillMeta(skill)}</div>
    <div class="row sk-card-actions">${skillActions(skill, { sample })}</div>
  </div>`;
}

export function skills() {
  const query = state.skq.toLowerCase();
  const real = state.skills.filter(
    (skill) => matchesFilter(skill) && `${skill.n}${skill.d}`.toLowerCase().includes(query),
  );
  const usingSamples = !state.skills.length;
  const list = usingSamples
    ? SAMPLES.filter(
        (skill) => matchesFilter(skill) && `${skill.n}${skill.d}`.toLowerCase().includes(query),
      )
    : real;

  const enabled = (usingSamples ? SAMPLES : state.skills).filter((skill) => skill.on).length;
  const total = usingSamples ? SAMPLES.length : state.skills.length;

  let content;
  if (!list.length) {
    content = `<div class="page-empty compact"><b>No skills match</b><p>Try another filter or clear the search.</p></div>`;
  } else if (state.skView === "list") {
    content = `<div class="cd sk-list">${list.map((skill) => skillRow(skill, { sample: usingSamples })).join("")}</div>`;
  } else {
    content = `<div class="sk-grid">${list.map((skill) => skillCard(skill, { sample: usingSamples })).join("")}</div>`;
  }

  const toggle = `<span class="row sk-view" role="group" aria-label="Skills layout">
    <button class="ol ib" data-a="skview" data-v="grid" aria-pressed="${state.skView === "grid"}" title="Grid view">${ic("gr")}</button>
    <button class="ol ib" data-a="skview" data-v="list" aria-pressed="${state.skView === "list"}" title="List view">${ic("ls")}</button>
  </span>`;

  const banner = usingSamples
    ? `<div class="page-sample-banner"><span class="chip sm">Sample preview</span><span class="mu sm">Example skills only — add one to replace them.</span></div>`
    : "";

  return `<div class="hd"><b>Skills</b><span class="sp"></span>${toggle}<button class="pb" data-a="skadd">${ic("pl")} Add skill</button></div>
<div class="body page sk-page"><div class="wrap sk-wrap">
<p class="page-lead">Reusable instructions the agent can load when a task matches. A skill never grants itself permissions.</p>
<dl class="page-stats">
  <div><dt>Available</dt><dd>${total}</dd></div>
  <div><dt>Enabled</dt><dd>${enabled}</dd></div>
  <div><dt>Showing</dt><dd>${list.length}</dd></div>
</dl>
${banner}
<div class="sk-toolbar row">
${FILTERS.map(
  (filter) =>
    `<button class="chip${state.skF === filter ? " on" : ""}" data-a="skf" data-v="${filter}" aria-pressed="${state.skF === filter}">${filter}</button>`,
).join("")}
<span class="sp"></span>
<input class="in sk-search" data-a="skq" placeholder="Search skills" value="${escapeHtml(state.skq)}" aria-label="Search skills">
</div>
${content}
</div></div>`;
}

export function skillModal() {
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Add skill</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div class="mu sm" style="margin-top:10px">Name</div><input class="in" id="sn" placeholder="e.g. Weekly report"><div class="mu sm" style="margin-top:10px">When should the agent use it?</div><input class="in" id="sd" placeholder="One sentence"><div class="mu sm" style="margin-top:10px">Instructions</div><textarea class="in" id="si" style="min-height:90px" placeholder="What the agent should do"></textarea><div class="mu sm" style="margin-top:10px">Available in</div><select class="in" id="ss"><option>All workspaces</option>${state.ws.map((workspace) => `<option>${escapeHtml(workspace.n)}</option>`).join("")}</select><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="sksave">Create skill</button></div></div>`;
}

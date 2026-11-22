/* The skills screen: a grid view and a list view of the same real skills,
   plus the add modal. There is no separate detail view. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";

const FILTERS = ["All", "Enabled", "Built in", "Mine", "Workspace"];

function matchesFilter(skill) {
  if (state.skF === "All") return true;
  if (state.skF === "Enabled") return !!skill.on;
  if (state.skF === "Built in") return skill.src === "Built in";
  if (state.skF === "Mine") return skill.src === "Mine";
  if (state.skF === "Workspace") return String(skill.src).startsWith("Workspace");
  return true;
}

/* The controls every skill row or card carries. Both views show the same
   operations, so switching the view never hides an action. */
function skillActions(skill) {
  const remove = skill.src === "Built in" ? "" : `<button class="ol er" data-a="skdel" data-v="${skill.id}">Remove</button>`;
  /* A skill that has not been reviewed is not used. The person approves it
     here, and until they do the screen says so. */
  const approve = skill.needsReview
    ? `<button class="ol" data-a="skapprove" data-v="${skill.id}">Approve</button>`
    : "";
  return `<button class="tg ${skill.on ? "on" : ""}" data-a="skon" data-v="${skill.id}" role="switch" aria-checked="${!!skill.on}" aria-label="Enable this skill"><i></i></button>${approve}${remove}`;
}

function skillMeta(skill) {
  const review = skill.needsReview
    ? `<span class="chip sm" style="color:var(--wn)">Needs review</span>`
    : "";
  const perms = skill.perms?.length
    ? `<span class="chip sm">${escapeHtml(skill.perms.join(", "))}</span>`
    : "";
  return `<div class="mu sm" style="margin:6px 0">${escapeHtml(skill.d)}</div><div class="row" style="gap:6px;flex-wrap:wrap"><span class="chip sm">${escapeHtml(skill.src)}</span><span class="chip sm">${escapeHtml(skill.scope)}</span>${review}${perms}${skill.used ? `<span class="chip sm">Used ${skill.used}</span>` : ""}</div>`;
}

export function skills() {
  const query = state.skq.toLowerCase();
  const list = state.skills.filter(
    (skill) => matchesFilter(skill) && `${skill.n}${skill.d}`.toLowerCase().includes(query),
  );

  const content = !list.length
    ? '<div class="cd pad mu" style="text-align:center">No skills match.</div>'
    : state.skView === "list"
      ? `<div class="cd">${list
          .map(
            (skill) =>
              `<div class="sr sk-row"><div style="flex:1"><b>${escapeHtml(skill.n)}</b>${skillMeta(skill)}</div><div class="row" style="gap:6px">${skillActions(skill)}</div></div>`,
          )
          .join("")}</div>`
      : `<div class="g2">${list
          .map(
            (skill) =>
              `<div class="cd pad"><div class="row"><b style="flex:1">${escapeHtml(skill.n)}</b>${skillActions(skill)}</div>${skillMeta(skill)}</div>`,
          )
          .join("")}</div>`;

  const toggle = `<span class="row" style="gap:4px"><button class="ol ib" data-a="skview" data-v="grid" aria-pressed="${state.skView === "grid"}" title="Grid view" style="${state.skView === "grid" ? "color:var(--ac)" : ""}">${ic("gr")}</button><button class="ol ib" data-a="skview" data-v="list" aria-pressed="${state.skView === "list"}" title="List view" style="${state.skView === "list" ? "color:var(--ac)" : ""}">${ic("ls")}</button></span>`;

  return `<div class="hd"><b>Skills</b><span class="sp"></span>${toggle}<button class="pb" data-a="skadd">Add skill</button></div><div class="body"><div class="wrap" style="max-width:980px"><div class="mu" style="margin-bottom:12px">Reusable instructions the agent can load when a task matches. A skill never grants itself permissions.</div><div class="row" style="margin-bottom:14px;flex-wrap:wrap">${FILTERS.map(
    (filter) => `<button class="chip" data-a="skf" data-v="${filter}" aria-pressed="${state.skF === filter}" style="${state.skF === filter ? "background:var(--hv)" : ""}">${filter}</button>`,
  ).join("")}<span class="sp"></span><input class="in" style="width:220px" data-a="skq" placeholder="Search skills" value="${escapeHtml(state.skq)}"></div>${content}</div></div>`;
}

export function skillModal() {
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Add skill</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div class="mu sm" style="margin-top:10px">Name</div><input class="in" id="sn" placeholder="e.g. Weekly report"><div class="mu sm" style="margin-top:10px">When should the agent use it?</div><input class="in" id="sd" placeholder="One sentence"><div class="mu sm" style="margin-top:10px">Instructions</div><textarea class="in" id="si" style="min-height:90px" placeholder="What the agent should do"></textarea><div class="mu sm" style="margin-top:10px">Available in</div><select class="in" id="ss"><option>All workspaces</option>${state.ws.map((workspace) => `<option>${escapeHtml(workspace.n)}</option>`).join("")}</select><div class="row" style="margin-top:16px"><button class="ol" data-a="skimp">Import from a folder…</button><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="sksave">Create skill</button></div></div>`;
}

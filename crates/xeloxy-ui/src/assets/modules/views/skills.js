/* The skills screen: the list, the detail view and the add modal. */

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

export function skills() {
  if (state.skSel) {
    const skill = state.skills.find((item) => String(item.id) === String(state.skSel));
    if (skill) {
      const editable = skill.src === "Built in" ? "" : `<button class="ol" data-a="T" data-v="Opens SKILL.md in the editor">Edit</button><button class="ol er" data-a="skdel" data-v="${skill.id}">Remove</button>`;
      return `<div class="hd"><button data-a="skback">${ic("bk")} Skills</button><span class="sp"></span>${editable}</div><div class="body"><div class="wrap"><div class="row"><h1 style="margin:0;flex:1">${escapeHtml(skill.n)}</h1><button class="tg ${skill.on ? "on" : ""}" data-a="skon" data-v="${skill.id}" role="switch" aria-checked="${!!skill.on}" aria-label="Enable this skill"><i></i></button></div><p class="mu">${escapeHtml(skill.d)}</p><div class="cd pad">${row("Source", 0, escapeHtml(skill.src))}${row("Available in", 0, escapeHtml(skill.scope))}${row("Tools it may ask for", "Each use still goes through the approval gate", escapeHtml(skill.tools.join(", ")) || "None")}${row("Used in chats", 0, skill.used)}</div><h3>Instructions (SKILL.md)</h3><pre>${escapeHtml(skill.body)}</pre></div></div>`;
    }
    state.skSel = 0;
  }

  const query = state.skq.toLowerCase();
  const list = state.skills.filter(
    (skill) => matchesFilter(skill) && `${skill.n}${skill.d}`.toLowerCase().includes(query),
  );

  const cards = list.length
    ? `<div class="g2">${list
        .map(
          (skill) =>
            `<div class="cd pad"><div class="row"><button style="flex:1;text-align:left;padding:2px" data-a="sksel" data-v="${skill.id}"><b>${escapeHtml(skill.n)}</b></button><button class="tg ${skill.on ? "on" : ""}" data-a="skon" data-v="${skill.id}" role="switch" aria-checked="${!!skill.on}" aria-label="Enable this skill"><i></i></button></div><div class="mu sm" style="margin:6px 0">${escapeHtml(skill.d)}</div><span class="chip sm">${escapeHtml(skill.src)}</span></div>`,
        )
        .join("")}</div>`
    : '<div class="cd pad mu" style="text-align:center">No skills match.</div>';

  return `<div class="hd"><b>Skills</b><span class="sp"></span><button class="pb" data-a="skadd">Add skill</button></div><div class="body"><div class="wrap" style="max-width:980px"><div class="mu" style="margin-bottom:12px">Reusable instructions the agent can load when a task matches. A skill never grants itself permissions.</div><div class="row" style="margin-bottom:14px;flex-wrap:wrap">${FILTERS.map(
    (filter) => `<button class="chip" data-a="skf" data-v="${filter}" aria-pressed="${state.skF === filter}" style="${state.skF === filter ? "background:var(--hv)" : ""}">${filter}</button>`,
  ).join("")}<span class="sp"></span><input class="in" style="width:220px" data-a="skq" placeholder="Search skills" value="${escapeHtml(state.skq)}"></div>${cards}</div></div>`;
}

export function skillModal() {
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Add skill</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div class="mu sm" style="margin-top:10px">Name</div><input class="in" id="sn" placeholder="e.g. Weekly report"><div class="mu sm" style="margin-top:10px">When should the agent use it?</div><input class="in" id="sd" placeholder="One sentence"><div class="mu sm" style="margin-top:10px">Instructions</div><textarea class="in" id="si" style="min-height:90px" placeholder="What the agent should do"></textarea><div class="mu sm" style="margin-top:10px">Available in</div><select class="in" id="ss"><option>All workspaces</option>${state.ws.map((workspace) => `<option>${escapeHtml(workspace.n)}</option>`).join("")}</select><div class="row" style="margin-top:16px"><button class="ol" data-a="skimp">Import from a folder…</button><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="sksave">Create skill</button></div></div>`;
}

/* A labelled row, the shape the reference uses throughout. */
export function row(title, description, control) {
  return `<div class="sr"><div><b>${title}</b><div class="mu sm">${description || ""}</div></div>${control || ""}</div>`;
}

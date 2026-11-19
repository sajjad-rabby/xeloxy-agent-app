/* The application shell: the sidebar and the frame the views sit in. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";
import { avatarPanel } from "../components/avatar-panel.js";

const NAV = [
  ["new", "New session", "pl"],
  ["dash", "Dashboard", "gr"],
  ["auto", "Automations", "cl"],
  ["board", "Board", "bd"],
  ["skills", "Skills", "sk"],
  ["tools", "Tools & MCP", "pg"],
];

function chatRow(chat) {
  const active = chat.id === state.cur && state.view === "chat";
  return `<div class="row ch"><button class="it" data-a="chat" data-v="${chat.id}" style="padding:6px 8px"><span class="${active ? "" : "mu"}">${escapeHtml(chat.t)}</span></button><button data-a="cm" data-v="${chat.id}" aria-label="Chat menu">${ic("dt")}</button></div>`;
}

/* The sidebar. */
export function side() {
  const pinned = state.ws
    .flatMap((workspace) => workspace.chats || [])
    .filter((chat) => state.pins.includes(chat.id));

  const workspaces = state.ws
    .map((workspace) => {
      const chats = (workspace.chats || []).filter((chat) => !state.pins.includes(chat.id));
      const rows = workspace.open
        ? chats.length
          ? chats.map((chat) => chatRow(chat)).join("")
          : '<div class="ch mu sm" style="padding:6px">No chats yet</div>'
        : "";
      return `<div class="row wr"><button class="it" data-a="ws" data-v="${workspace.key}" aria-expanded="${workspace.open}"><span class="dot" style="background:${workspace.c}"></span><span class="lb">${escapeHtml(workspace.n)}</span><span class="sp"></span><span style="transform:rotate(${workspace.open ? 90 : 0}deg)">${ic("ch")}</span></button><button class="hv" data-a="wn" data-v="${workspace.key}" aria-label="New session in ${escapeHtml(workspace.n)}">${ic("pl")}</button><button class="hv" data-a="wm" data-v="${workspace.key}" aria-label="Workspace menu">${ic("dt")}</button></div>${rows}`;
    })
    .join("");

  return `<aside class="sd"><div class="row" style="padding:4px 6px 10px"><span class="logo">X</span><b class="lb">XELOXY</b><span class="sp"></span><button data-a="T" data-v="Search sessions (Ctrl+Shift+F)" aria-label="Search">${ic("q")}</button><button data-a="T" data-v="Notifications" aria-label="Notifications">${ic("bell")}</button></div>
${NAV.map((n) => `<button class="it ${state.view === n[0] ? "on" : ""}" data-a="nav" data-v="${n[0]}">${ic(n[2])}<span class="lb">${n[1]}</span>${n[0] === "new" ? '<span class="sp"></span><span class="mu sm lb">Ctrl+N</span>' : ""}</button>`).join("")}
${pinned.length ? `<div class="grp">Pinned</div>${pinned.map((chat) => chatRow(chat)).join("")}` : ""}
<div class="grp">Workspaces<span class="sp"></span><button data-a="wsAdd" aria-label="Add workspace">${ic("pl")}</button></div>
${workspaces}
<span class="sp"></span><div class="row" style="padding:8px;border-top:1px solid var(--ln)"><span class="logo" style="border-radius:50%">${escapeHtml((state.profileName || "L")[0].toUpperCase())}</span><div class="lb"><b>${escapeHtml(state.profileName || "Local profile")}</b><div class="mu sm">Local profile</div></div><span class="sp"></span><button data-a="acct" aria-label="Account menu">${ic("dt")}</button></div></aside>`;
}

/* The frame: sidebar, the view, and the avatar panel where the reference puts it. */
export function shell(inner) {
  const withAvatar = (state.view === "chat" || state.view === "new") && state.t.showav;
  return `<div class="app" id="shell">${side()}<main class="main">${inner}</main>${withAvatar ? avatarPanel() : ""}</div>`;
}

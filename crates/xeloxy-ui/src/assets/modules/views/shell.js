/* The application shell: the sidebar and the frame the views sit in.

   The sidebar has three regions. The top holds the header and the main
   navigation, the middle holds the pinned sessions and the workspaces and
   scrolls on its own, and the bottom holds the profile. Only the middle
   scrolls, so the profile never moves when the list is long.

   The sidebar can be dragged wider or narrower with the separator on its
   right edge. The width belongs to the profile, so it comes back the way it
   was left. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";
import { avatarPanel, avatarVisible } from "../components/avatar-panel.js";

const NAV = [
  ["new", "New session", "pl"],
  ["dash", "Dashboard", "gr"],
  ["auto", "Automations", "cl"],
  ["board", "Board", "bd"],
  ["skills", "Skills", "sk"],
  ["tools", "Tools & MCP", "pg"],
];

/* A session row.
   The three-dot button is gone: the row carries a pin and a delete icon
   that appear on hover, and the right-click menu carries the same actions.
   The title stays on one line however long it is. */
function chatRow(chat) {
  const active = chat.id === state.cur && state.view === "chat";
  const pinned = state.pins.includes(chat.id);
  const pinLabel = pinned ? "Unpin session" : "Pin session";
  return `<div class="row ch"><button class="it" data-a="chat" data-v="${chat.id}" style="padding:6px 8px"><span class="ch-t ${active ? "" : "mu"}" title="${escapeHtml(chat.t)}">${escapeHtml(chat.t)}</span></button><button class="hv" data-a="chpin" data-v="${chat.id}" aria-label="${pinLabel}" title="${pinLabel}">${ic(pinned ? "unpin" : "pin")}</button><button class="hv" data-a="chdel" data-v="${chat.id}" aria-label="Delete session" title="Delete session">${ic("trash")}</button></div>`;
}

/* The sidebar. */
export function side() {
  const matches = (chat) =>
    !state.sessionSearch || (chat.t || "").toLowerCase().includes(state.sessionSearch);
  const pinned = state.ws
    .flatMap((workspace) => workspace.chats || [])
    .filter((chat) => state.pins.includes(chat.id) && matches(chat));

  /* Conversations that have not been given a folder stay visible in their
     own group. The profile root is where they run, but it is not a
     workspace the person chose. */
  const unbound = state.ws.find((workspace) => workspace.unbound);
  const unboundChats = (unbound?.chats || []).filter(
    (chat) => !state.pins.includes(chat.id) && matches(chat),
  );
  const unboundRows = unboundChats.length
    ? `<div class="grp">No workspace</div>${unboundChats.map((chat) => chatRow(chat)).join("")}`
    : "";

  const workspaces = state.ws
    .filter((workspace) => !workspace.unbound)
    .map((workspace) => {
      const chats = (workspace.chats || []).filter(
        (chat) => !state.pins.includes(chat.id) && matches(chat),
      );
      const rows = workspace.open
        ? chats.length
          ? chats.map((chat) => chatRow(chat)).join("")
          : '<div class="ch mu sm" style="padding:6px">No chats yet</div>'
        : "";
      return `<div class="row wr"><button class="it" data-a="ws" data-v="${workspace.key}" aria-expanded="${workspace.open}" aria-label="${escapeHtml(workspace.n)}"><span class="dot" style="background:${workspace.c}"></span><span class="lb" title="${escapeHtml(workspace.n)}">${escapeHtml(workspace.n)}</span><span class="sp"></span><span style="transform:rotate(${workspace.open ? 90 : 0}deg)">${ic("ch")}</span></button><button class="hv" data-a="wn" data-v="${workspace.key}" aria-label="New session in ${escapeHtml(workspace.n)}">${ic("pl")}</button><button class="hv" data-a="wm" data-v="${workspace.key}" aria-label="Workspace menu">${ic("dt")}</button></div>${rows}`;
    })
    .join("");

  const [create, ...primary] = NAV;
  const navBtn = ([view, label, icon], extras = "") =>
    `<button class="it ${state.view === view ? "on" : ""}" data-a="nav" data-v="${view}" aria-label="${label}" title="${label}" ${state.view === view ? 'aria-current="page"' : ""}>${ic(icon)}<span class="lb">${label}</span>${extras}</button>`;

  return `<aside class="sd">
<div class="sd-top">
<div class="row sd-brand"><span class="logo">${ic("mark")}</span><b class="lb">XELOXY</b><span class="sp"></span><button class="ib" data-a="search" aria-label="Search">${ic("q")}</button><button class="ib" data-a="T" data-v="Notifications" aria-label="Notifications">${ic("bell")}</button></div>
${navBtn(create, '<span class="sp"></span><kbd class="lb">Ctrl+N</kbd>')}
<nav class="sd-nav" aria-label="Main">${primary.map((item) => navBtn(item)).join("")}</nav>
</div>
<div class="sd-mid">${pinned.length ? `<div class="grp">Pinned</div>${pinned.map((chat) => chatRow(chat)).join("")}` : ""}
${unboundRows}
<div class="grp">Workspaces<span class="sp"></span>${workspaces ? `<button class="ib" data-a="wsAdd" aria-label="Add workspace">${ic("pl")}</button>` : ""}</div>
${workspaces || `<button class="it add-folder" data-a="wsAdd" aria-label="Add workspace" title="Add workspace">${ic("folder")}<span class="lb">Add workspace</span>${ic("pl")}</button>`}</div>
<div class="sd-bot"><div class="row"><span class="logo">${escapeHtml((state.profileName || "L")[0].toUpperCase())}</span><div class="lb"><b>${escapeHtml(state.profileName || "Local profile")}</b><div class="mu sm">Local profile</div></div><span class="sp"></span><button class="ib" data-a="acct" aria-label="Account menu">${ic("dt")}</button></div></div>
<div class="sd-rz" data-rz="1" role="separator" aria-orientation="vertical" tabindex="0" aria-label="Resize the sidebar" aria-valuemin="180" aria-valuemax="480" aria-valuenow="${state.sidebarWidth}"></div></aside>`;
}

/* The frame: sidebar, the view, and the avatar panel where the reference puts it.
   The panel is always in the frame. It is hidden on the screens that do not
   show it, so the canvas keeps its WebGL context while the person moves
   between screens. */
export function shell(inner) {
  return `<div class="app" id="shell">${side()}<main class="main">${inner}</main>${avatarPanel(avatarVisible())}</div>`;
}

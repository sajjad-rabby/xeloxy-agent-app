/* The floating menus: the account menu, the session menu and the workspace
   menu. Their placement is the reference's. */

import { state } from "../state.js";
import { ic } from "./icons.js";

export function accountMenu() {
  return `<div class="pop fx" style="left:12px;bottom:64px;width:220px"><button class="pr" data-a="sub2"><span>${ic("gear")}</span>Settings</button><button class="pr" data-a="logout"><span>${ic("lo")}</span>Log out</button></div>`;
}

export function sessionMenu() {
  const pinned = state.pins.includes(state.pop.id);
  return `<div class="pop fx" style="left:${Math.min(state.pop.x, window.innerWidth - 200)}px;top:${Math.min(state.pop.y, window.innerHeight - 130)}px;min-width:190px"><button class="pr" data-a="pin">${pinned ? "Unpin session" : "Pin session"}</button><button class="pr" data-a="ren">Rename session</button><hr style="border:0;border-top:1px solid var(--ln);margin:4px 0"><button class="pr" data-a="dm">Delete session</button></div>`;
}

export function workspaceMenu() {
  return `<div class="pop fx" style="left:${state.pop.x}px;top:${state.pop.y}px;min-width:200px"><button class="pr" data-a="wren">Rename</button><button class="pr" data-a="wopen">Open files</button><button class="pr er" data-a="wrm">Remove from list</button></div>`;
}

/* The avatar's options, opened from the button on the character. */
export function avatarMenu() {
  const width = typeof window === "undefined" ? 1280 : window.innerWidth;
  const height = typeof window === "undefined" ? 800 : window.innerHeight;
  const left = Math.max(8, Math.min(state.pop.x - 220, width - 228));
  const top = Math.min(state.pop.y + 6, height - 230);
  const item = (value, label, icon, on) =>
    `<button class="pr" data-a="avm" data-v="${value}" role="menuitem"><span>${ic(icon)}</span><span style="flex:1">${label}</span>${on ? ic("ck") : ""}</button>`;
  return `<div class="pop fx" style="left:${left}px;top:${top}px;width:220px" role="menu" aria-label="Avatar options">${item("change", "Change avatar", "write", false)}${item("speakout", "Speak replies out loud", "sound", state.t.speakout)}${item("cam", state.camOn ? "Turn the camera off" : "Turn the camera on", "cm", false)}${item("min", "Minimize the panel", "down", false)}<hr style="border:0;border-top:1px solid var(--ln);margin:4px 0">${item("settings", "Voice & avatar settings", "gear", false)}${item("hide", "Hide the avatar", "unpin", false)}</div>`;
}

/* Board list menu. Rename and delete stay separate so clearing a name is
   never the way to remove a column. */
export function listMenu() {
  const width = typeof window === "undefined" ? 1280 : window.innerWidth;
  const height = typeof window === "undefined" ? 800 : window.innerHeight;
  const left = Math.min(state.pop.x, width - 200);
  const top = Math.min(state.pop.y, height - 160);
  return `<div class="pop fx" style="left:${left}px;top:${top}px;min-width:190px" role="menu" aria-label="List menu"><button class="pr" data-a="lrename" role="menuitem">Rename</button><button class="pr" data-a="ladd" role="menuitem">Add a card</button><hr style="border:0;border-top:1px solid var(--ln);margin:4px 0"><button class="pr er" data-a="ldel" role="menuitem">Delete list</button></div>`;
}

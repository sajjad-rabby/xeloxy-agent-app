/* The floating menus: the account menu, the session menu and the workspace
   menu. Their placement is the reference's. */

import { state } from "../state.js";
import { ic } from "./icons.js";

export function accountMenu() {
  return `<div class="pop fx" style="left:12px;bottom:64px;width:220px"><button class="pr" data-a="sub2"><span>${ic("gear")}</span>Settings</button><button class="pr" data-a="T" data-v="Locks the profile and returns to sign-in"><span>${ic("lo")}</span>Log out</button></div>`;
}

export function sessionMenu() {
  const pinned = state.pins.includes(state.pop.id);
  return `<div class="pop fx" style="left:${Math.min(state.pop.x, window.innerWidth - 200)}px;top:${Math.min(state.pop.y, window.innerHeight - 130)}px;min-width:190px"><button class="pr" data-a="pin">${pinned ? "Unpin session" : "Pin session"}</button><button class="pr" data-a="ren">Rename session</button><hr style="border:0;border-top:1px solid var(--ln);margin:4px 0"><button class="pr" data-a="dm">Delete session</button></div>`;
}

export function workspaceMenu() {
  return `<div class="pop fx" style="left:${state.pop.x}px;top:${state.pop.y}px;min-width:200px"><button class="pr" data-a="wren">Rename</button><button class="pr" data-a="wopen">Open files</button><button class="pr er" data-a="wrm">Remove from list</button></div>`;
}

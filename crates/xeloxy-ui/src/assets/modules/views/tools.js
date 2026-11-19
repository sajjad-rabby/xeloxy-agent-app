/* Tools & MCP: the server table, the filters, the add modal and the detail
   view. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";

function statusClass(status) {
  return status === "ok" ? "ok" : status === "auth" ? "wn" : "er";
}

function table() {
  return `<div class="cd"><table class="tb"><tr><th>Name</th><th>Kind</th><th>What it does</th><th></th></tr>${state.mcp
    .map(
      (server) =>
        `<tr><td><b>${escapeHtml(server.n)}</b></td><td class="mu">${escapeHtml(server.f)}</td><td class="${statusClass(server.s)}">● ${escapeHtml(server.d)}</td><td style="text-align:right">${
          server.s === "auth"
            ? `<button class="ol" data-a="mcpd" data-v="${server.id}">Sign in needed</button>`
            : server.s === "fail"
              ? `<button class="ol" data-a="mcpd" data-v="${server.id}">Issue</button>`
              : `<button class="ol" data-a="mcpd" data-v="${server.id}">Details</button>`
        }</td></tr>`,
    )
    .join("")}</table></div>`;
}

export function tools() {
  if (state.mcpSel) {
    const server = state.mcp.find((item) => item.id === state.mcpSel);
    if (server) {
      return `<div class="hd"><button data-a="mcpb">${ic("bk")} Tools & MCP</button></div><div class="body"><div class="wrap"><h1>${escapeHtml(server.n)} <span class="chip sm">Connector</span></h1><div class="cd pad">${row("Type", 0, escapeHtml(server.f))}${row("Authentication", 0, server.s === "auth" ? "OAuth required" : "None")}${row("Status", 0, escapeHtml(server.d))}${row("Permissions", "Safe defaults: no shell, no file writes, each call asked first", '<button class="ol" data-a="T" data-v="Opens the permissions editor">Edit</button>')}</div><div class="row" style="margin-top:16px">${server.s === "auth" ? '<button class="pb" data-a="T" data-v="Starts the sign-in flow">Sign in</button>' : ""}${server.s === "fail" ? '<button class="pb" data-a="T" data-v="Retries the connection">Retry</button>' : ""}<button class="ol er" data-a="mcpr" data-v="${server.id}">Remove</button></div></div></div>`;
    }
    state.mcpSel = 0;
  }

  const needsSignIn = state.mcp.filter((server) => server.s === "auth").length;

  return `<div class="hd"><b>Tools & MCP</b><span class="sp"></span><button class="pb" data-a="mcpa">Add MCP server</button></div><div class="body"><div class="wrap" style="max-width:980px"><div class="row" style="margin-bottom:14px"><span class="chip">All</span><span class="chip wn">● Needs sign-in ${needsSignIn}</span><span class="sp"></span><input class="in" style="width:220px" placeholder="Filter by name"><button data-a="T" data-v="Refreshed" aria-label="Refresh">${ic("cl")}</button></div><div class="mu sm" style="margin-bottom:6px">On this computer</div>${table()}
<details class="cd pad" style="margin-top:18px"><summary><b>MCP settings</b> <span class="mu">Add and manage servers by hand</span></summary><div class="row" style="margin-top:12px"><button class="ol" data-a="mcpa">+ Add MCP server</button></div><p class="mu sm">Servers are stored in your XELOXY profile. New servers start with no shell, no file writes and no network grants.</p></details></div></div>`;
}

export function mcpModal() {
  const remote = state.mcpType === "remote";
  return `<div class="md"><div class="row"><b style="font-size:16px">Add MCP server</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><label class="lb2 mu sm">Name</label><input class="in" id="mn" placeholder="e.g. files"><div class="mu sm" style="margin:12px 0 6px">Type</div><div class="row"><button class="chip" data-a="mt" data-v="remote" style="${remote ? "background:var(--hv)" : ""}">Remote server (URL)</button><button class="chip" data-a="mt" data-v="local" style="${remote ? "" : "background:var(--hv)"}">Local process (command)</button></div>
<div class="mu sm" style="margin:12px 0 6px">${remote ? "Server URL" : "Command"}</div><input class="in" id="mu" placeholder="${remote ? "https://example.com/mcp" : "npx -y @modelcontextprotocol/server-filesystem"}">${!remote && state.t.kiri ? '<label class="row" style="margin-top:10px"><input type="checkbox"> Run in a Kiri container (isolated)</label>' : ""}${remote ? `<button class="cd pad" style="width:100%;margin-top:12px;text-align:left" data-a="mo"><b>OAuth on this device</b> <span class="mu" style="float:right">${state.oauth ? "−" : "+"}</span></button>${state.oauth ? '<div class="cd pad" style="margin-top:6px"><input class="in" placeholder="Client ID"><input class="in" style="margin-top:8px" type="password" placeholder="Client secret (stored in the vault)"><input class="in" style="margin-top:8px" placeholder="Scopes (optional)"><p class="mu sm">Credentials stay in the protected vault on this device.</p></div>' : ""}` : ""}
<div class="row" style="margin-top:18px"><button class="ol" data-a="T" data-v="Tests the connection">Test connection</button><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="ms">Add server</button></div></div>`;
}

/* A labelled row, the shape the reference uses throughout. */
export function row(title, description, control) {
  return `<div class="sr"><div><b>${title}</b><div class="mu sm">${description || ""}</div></div>${control || ""}</div>`;
}

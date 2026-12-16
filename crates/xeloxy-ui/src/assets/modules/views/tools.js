/* Tools & MCP: the server table, the filters, the add modal and the detail
   view. The local PE disassembler is the second section inside this view. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";
import {
  DISASSEMBLER_PAGE_SIZES,
  disassemblerAddress,
  disassemblerCanRun,
  disassemblerFileSize,
  disassemblerInstructionRows,
  disassemblerOffset,
  disassemblerPage,
  disassemblerTruncationNote,
} from "../disassembler.js";

function statusClass(status) {
  return status === "ok" ? "ok" : status === "auth" ? "wn" : "er";
}

function table() {
  /* The filter narrows the list by name. It is kept in the store so a
     redraw does not throw away what was typed. */
  const needle = (state.mcpFilter || "").trim().toLowerCase();
  const rows = state.mcp.filter((server) => !needle || server.n.toLowerCase().includes(needle));
  if (!rows.length) {
    return `<div class="cd"><table class="tb"><tr><th>Name</th><th>Kind</th><th>What it does</th><th></th></tr><tr><td colspan="4" class="mu">${needle ? `No server is called “${escapeHtml(state.mcpFilter.trim())}”.` : "No MCP server is set up yet."}</td></tr></table></div>`;
  }
  return `<div class="cd"><table class="tb"><tr><th>Name</th><th>Kind</th><th>What it does</th><th></th></tr>${rows
    .map(
      (server) =>
        `<tr><td><b>${escapeHtml(server.n)}</b></td><td class="mu">${escapeHtml(server.f)}</td><td class="${statusClass(server.s)}">● ${escapeHtml(server.d)}</td><td style="text-align:right">${
          server.s === "auth"
            ? `<button class="ol" data-a="mcpd" data-v="${escapeHtml(server.id)}">Sign in needed</button>`
            : server.s === "fail"
              ? `<button class="ol" data-a="mcpd" data-v="${escapeHtml(server.id)}">Issue</button>`
              : `<button class="ol" data-a="mcpd" data-v="${escapeHtml(server.id)}">Details</button>`
        }</td></tr>`,
    )
    .join("")}</table></div>`;
}

/* The MCP section of Tools & MCP. */
function mcpOverview() {
  const needsSignIn = state.mcp.filter((server) => server.s === "auth").length;

  /* The connectors the backend sees, labelled by kind. Native OAuth and
     MCP servers are shown separately so one is not mistaken for the other. */
  const connectors = state.connectors?.connectors || [];
  const connectorRows = connectors.length
    ? connectors
        .map((c) => {
          const kind = c.kind === "native_oauth" ? "Native OAuth" : "MCP server";
          const health = c.health || "unknown";
          const cls = health === "healthy" ? "ok" : health === "unhealthy" ? "er" : "wn";
          return `<div class="sr"><div style="flex:1"><b>${escapeHtml(c.name || c.id)}</b><div class="mu sm">${kind} · <span class="${cls}">● ${escapeHtml(health)}</span>${c.detail ? ` · ${escapeHtml(c.detail)}` : ""}</div></div></div>`;
        })
        .join("")
    : '<div class="mu sm">No connectors are connected yet.</div>';

  return `<div class="row" style="margin-bottom:14px"><span class="chip">All</span><span class="chip wn">● Needs sign-in ${needsSignIn}</span><span class="sp"></span><input class="in" data-a="mcpfilter" style="width:220px" placeholder="Filter by name" value="${escapeHtml(state.mcpFilter || "")}"><button class="ib" data-a="mcprf" aria-label="Refresh">${ic("cl")}</button></div><div class="mu sm" style="margin-bottom:6px">On this computer</div>${table()}
 <details class="cd pad" style="margin-top:18px"><summary><b>Connected integrations</b> <span class="mu">Native OAuth and MCP servers the app sees</span></summary><div style="margin-top:8px">${connectorRows}</div></details>
 <details class="cd pad" style="margin-top:18px"><summary><b>MCP settings</b> <span class="mu">Add and manage servers by hand</span></summary><div class="row" style="margin-top:12px"><button class="ol" data-a="mcpa">+ Add MCP server</button></div><p class="mu sm">Servers are stored in your XELOXY profile. New servers start with no shell, no file writes and no network grants.</p></details>`;
}

/* The bound workspaces the disassembler may read. */
function disassemblerWorkspaces() {
  return state.ws.filter((workspace) => !workspace.unbound && workspace.path);
}

/* The file name at the end of a relative path. */
function fileName(path) {
  const parts = String(path || "").split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || "Selected file";
}

/* The PE header and section table. */
function disassemblerHeader(result) {
  const header = result.header || {};
  const sections = Array.isArray(header.sections) ? header.sections : [];
  const sectionRows = sections.length
    ? sections
        .map(
          (section) =>
            `<tr><td><b>${escapeHtml(section.name || "")}</b></td><td class="mono tnum">${escapeHtml(disassemblerAddress(section.virtual_address))}</td><td class="mono tnum">${escapeHtml(disassemblerAddress(section.virtual_size))}</td><td>${section.executable ? "Yes" : "No"}</td></tr>`,
        )
        .join("")
    : '<tr><td colspan="4" class="mu">No sections were reported.</td></tr>';
  const entryPoint =
    header.entry_point_rva == null ? "Not reported" : disassemblerAddress(header.entry_point_rva);
  const imageBase = header.image_base == null ? "Not reported" : disassemblerAddress(header.image_base);

  return `<div class="cd pad disasm-meta"><div class="disasm-facts"><div><span>Format</span><b>${escapeHtml(String(result.format || "unknown").toUpperCase())}</b></div><div><span>Architecture</span><b>${escapeHtml(result.architecture || "unknown")}</b></div><div><span>File size</span><b>${escapeHtml(disassemblerFileSize(result.file_size))}</b></div><div><span>Entry point</span><b class="mono">${escapeHtml(entryPoint)}</b></div><div><span>Image base</span><b class="mono">${escapeHtml(imageBase)}</b></div><div class="disasm-hash"><span>SHA-256</span><b class="mono">${escapeHtml(result.sha256 || "")}</b></div></div><div class="disasm-sections"><div class="row" style="margin-bottom:var(--s-3)"><b>Sections</b><span class="mu sm">${sections.length} section${sections.length === 1 ? "" : "s"}</span></div><div class="disasm-table-wrap"><table class="tb disasm-table"><caption class="sr-only">PE sections</caption><thead><tr><th scope="col">Name</th><th scope="col">VA</th><th scope="col">Size</th><th scope="col">Executable</th></tr></thead><tbody>${sectionRows}</tbody></table></div></div></div>`;
}

/* The decoded instruction table and its pagination. */
function disassemblerInstructions(result) {
  const page = disassemblerPage(result, state.disasm.page, state.disasm.pageSize);
  const rows = disassemblerInstructionRows(result, state.disasm.page, state.disasm.pageSize);
  const canPrev = page.page > 0;
  const canNext = page.page + 1 < page.pageCount;

  return `<div class="cd disasm-instructions" aria-busy="false"><div class="disasm-table-wrap"><table class="tb disasm-table disasm-instruction-table"><caption class="sr-only">Decoded instructions</caption><thead><tr><th scope="col">Address</th><th scope="col">Offset</th><th scope="col">Bytes</th><th scope="col">Mnemonic</th><th scope="col">Operands</th><th scope="col">Size</th></tr></thead><tbody>${rows}</tbody></table></div><div class="disasm-pagination"><div class="row"><button class="ol" data-a="disasmPage" data-v="-1" aria-label="Previous instruction page" ${canPrev ? "" : "disabled"}>Previous</button><span class="disasm-page">Page ${page.page + 1} of ${page.pageCount}</span><button class="ol" data-a="disasmPage" data-v="1" aria-label="Next instruction page" ${canNext ? "" : "disabled"}>Next</button></div><label class="row disasm-page-size"><span class="mu sm">Rows</span><select class="in" id="disasm-page-size" data-a="disasmSetPageSize" aria-label="Instructions per page">${DISASSEMBLER_PAGE_SIZES.map((size) => `<option value="${size}" ${size === Number(state.disasm.pageSize) ? "selected" : ""}>${size}</option>`).join("")}</select></label>${disassemblerTruncationNote(result)}</div></div>`;
}

/* The workspace picker and relative path field. */
function disassemblerPicker(disassembler) {
  const workspaces = disassemblerWorkspaces();
  const options = workspaces.length
    ? `<option value="" ${disassembler.folder ? "" : "selected"}>Choose a workspace</option>${workspaces
        .map(
          (workspace) =>
            `<option value="${escapeHtml(workspace.key)}" ${workspace.path === disassembler.folder ? "selected" : ""}>${escapeHtml(workspace.n)}</option>`,
        )
        .join("")}`
    : '<option value="">No bound workspace</option>';
  const canRun = disassemblerCanRun(disassembler);

  return `<div class="cd pad disasm-picker"><div class="disasm-field"><label for="disasm-workspace">Workspace</label><select class="in" id="disasm-workspace" data-a="disasmSetFolder" aria-label="Workspace folder" ${workspaces.length && !disassembler.loading ? "" : "disabled"}>${options}</select></div><div class="disasm-field"><label for="disasm-path">File path relative to workspace</label><div class="row"><input class="in" id="disasm-path" data-a="disasmSetPath" aria-label="File path relative to workspace" placeholder="relative\\path\\to\\program.exe" value="${escapeHtml(disassembler.path || "")}" ${disassembler.folder && !disassembler.loading ? "" : "disabled"}><button class="pb" id="disasm-run" data-a="disasmRun" aria-label="Disassemble" ${canRun ? "" : "disabled"}>${disassembler.loading ? "Disassembling…" : "Disassemble"}</button><button class="ol" data-a="disasmClear" aria-label="Clear disassembler target" ${disassembler.loading ? "disabled" : ""}>Clear</button></div></div></div>`;
}

/* The complete local disassembler section. */
function disassemblerPanel() {
  const disassembler = state.disasm;
  const result = disassembler.result;
  const error = disassembler.error
    ? `<div class="disasm-error" role="alert"><b>Disassembly stopped</b><div>${escapeHtml(disassembler.error)}</div></div>`
    : "";
  const loading = disassembler.loading
    ? '<div class="cd pad disasm-empty" role="status" aria-live="polite"><b>Reading and decoding the file…</b><p class="mu sm">The local decoder is working. No file is executed.</p></div>'
    : "";

  return `<div class="disasm-intro"><div><h1>Local disassembler</h1><p>Read a PE executable from a bound workspace. Nothing is executed, and no file leaves this computer.</p></div><span class="chip sm">PE/COFF only · x86 and x64</span></div>${error}${disassemblerPicker(disassembler)}${loading}${result ? `<div class="disasm-result"><div class="row disasm-result-title"><div><b>${escapeHtml(fileName(disassembler.path))}</b><span class="mu sm">${escapeHtml(result.returned_instructions ?? result.instructions.length)} instruction${(result.returned_instructions ?? result.instructions.length) === 1 ? "" : "s"} decoded</span></div></div>${disassemblerHeader(result)}${disassemblerInstructions(result)}</div>` : `<div class="cd pad disasm-empty"><b>No file has been disassembled yet.</b><p class="mu sm">Choose a workspace, enter a relative file path, and run the local decoder.</p></div>`}`;
}
export function tools() {
  if (state.toolsSub !== "disasm" && state.mcpSel) {
    const server = state.mcp.find((item) => item.id === state.mcpSel);
    if (server) {
      const address = server.url || [server.command, ...(server.commandArgs || [])].filter(Boolean).join(" ");
      const permissions = server.permissionLabels.length
        ? server.permissionLabels.join(", ")
        : "None";
      const origins = server.allowedOrigins.length
        ? server.allowedOrigins.join(", ")
        : server.allowedHost || "None";
      return `<div class="hd"><button class="hb" data-a="mcpb">${ic("bk")} Tools & MCP</button></div><div class="body"><div class="wrap"><h1>${escapeHtml(server.n)} <span class="chip sm">Connector</span></h1><div class="cd pad">${row("Type", 0, escapeHtml(server.f))}${row("Address", 0, escapeHtml(address) || "Not set")}${row("Authentication", 0, server.s === "auth" ? "OAuth required" : server.hasToken ? `Token in the vault${server.tokenHint ? ` (${escapeHtml(server.tokenHint)})` : ""}` : "None")}${row("Status", 0, escapeHtml(server.d))}${server.reason ? row("Why", 0, escapeHtml(server.reason)) : ""}${server.problem ? row("Problem", 0, escapeHtml(server.problem)) : ""}${row("Permissions", escapeHtml(permissions), '<button class="ol" data-a="mcpe" data-v="' + escapeHtml(server.id) + '">Edit</button>')}${row("Network", escapeHtml(server.networkPolicyLabel || "No network access"), '<button class="ol" data-a="mcpe" data-v="' + escapeHtml(server.id) + '">Edit</button>')}${row("Allowed origins", escapeHtml(origins), "")}</div><div class="row" style="margin-top:16px">${server.s === "auth" ? `<button class="pb" data-a="mcpsignin" data-v="${escapeHtml(server.id)}">Sign in</button>` : ""}${server.s === "fail" ? `<button class="pb" data-a="mcpretry" data-v="${escapeHtml(server.id)}">Retry</button>` : ""}<button class="ol er" data-a="mcpr" data-v="${escapeHtml(server.id)}">Remove</button></div></div></div>`;
    }
    state.mcpSel = 0;
  }

  const disassembler = state.toolsSub === "disasm";
  return `<div class="hd"><b>Tools & MCP</b><span class="sp"></span>${disassembler ? "" : '<button class="pb" data-a="mcpa">Add MCP server</button>'}</div><div class="body"><div class="wrap" style="max-width:1120px"><nav class="tool-tabs" aria-label="Tools sections"><button class="tool-tab ${disassembler ? "" : "on"}" data-a="toolsSub" data-v="mcp" aria-pressed="${disassembler ? "false" : "true"}">MCP servers</button><button class="tool-tab ${disassembler ? "on" : ""}" data-a="toolsSub" data-v="disasm" aria-pressed="${disassembler ? "true" : "false"}">Disassembler</button></nav>${disassembler ? disassemblerPanel() : mcpOverview()}</div></div>`;
}

export function mcpModal() {
  const remote = state.mcpType === "remote";
  const draft = state.mcpDraft || { name: "", url: "" };
  return `<div class="md"><div class="row"><b style="font-size:16px">Add MCP server</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><label class="lb2 mu sm">Name</label><input class="in" id="mn" data-a="mn" placeholder="e.g. files" value="${escapeHtml(draft.name)}"><div class="mu sm" style="margin:12px 0 6px">Type</div><div class="row"><button class="chip" data-a="mt" data-v="remote" style="${remote ? "background:var(--hv)" : ""}">Remote server (URL)</button><button class="chip" data-a="mt" data-v="local" style="${remote ? "" : "background:var(--hv)"}">Local process (command)</button></div>
 <div class="mu sm" style="margin:12px 0 6px">${remote ? "Server URL" : "Command"}</div><input class="in" id="mu" data-a="mu" placeholder="${remote ? "https://example.com/mcp" : "npx -y @modelcontextprotocol/server-filesystem"}" value="${escapeHtml(draft.url)}">${remote ? `<button class="cd pad" style="width:100%;margin-top:12px;text-align:left" data-a="mo"><b>OAuth on this device</b> <span class="mu" style="float:right">${state.mcpOAuth ? "−" : "+"}</span></button>${state.mcpOAuth ? `<div class="cd pad" style="margin-top:6px"><input class="in" id="mci" data-a="mci" placeholder="Client ID" value="${escapeHtml(state.mcpOAuthDraft.clientId)}"><input class="in" id="mcs" data-a="mcs" type="password" placeholder="Client secret (stored in the vault)" value="${escapeHtml(state.mcpOAuthDraft.clientSecret)}"><input class="in" id="mcp-scope" data-a="mcpscope" placeholder="Scopes (optional)" value="${escapeHtml(state.mcpOAuthDraft.scope)}"><p class="mu sm">Credentials stay in the protected vault on this device.</p></div>` : ""}<p class="mu sm" style="margin:12px 0 0">A remote server that needs a sign-in gets one after it is added: open its Details screen and press Sign in. The sign-in page opens in your own browser and the token goes to the vault on this device.</p>` : ""}
<div class="row" style="margin-top:18px"><button class="ol" data-a="mcptest">Test connection</button><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="ms">Add server</button></div></div>`;
}

/* A labelled row, the shape the reference uses throughout. */
export function row(title, description, control) {
  return `<div class="sr"><div><b>${title}</b><div class="mu sm">${description || ""}</div></div>${control || ""}</div>`;
}

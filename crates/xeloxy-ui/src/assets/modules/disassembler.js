/* Local PE disassembler helpers.
 *
 * This module has no browser dependency. The view asks it for plain data
 * and markup-safe values, which keeps pagination and error rules testable
 * without a browser.
 */

import { escapeHtml } from "./dom.js";

/* The page sizes offered by the instruction table. */
export const DISASSEMBLER_PAGE_SIZES = [25, 50, 100, 250, 500];

/* Resolve the workspace key shown by the picker to its bound folder. */
export function disassemblerWorkspaceFolder(workspaces, key) {
  if (key === null || key === undefined || key === "") return "";
  const workspace = (workspaces || []).find(
    (item) => item && !item.unbound && item.path && String(item.key) === String(key),
  );
  return workspace ? workspace.path : "";
}

/* Whether the current target can be sent to the local decoder. */
export function disassemblerCanRun(disasm) {
  return Boolean(
    disasm?.folder && String(disasm.path || "").trim() && !disasm.loading,
  );
}

/* The number of pages needed for a number of instructions. */
export function disassemblerPageCount(total, pageSize) {
  const count = Math.max(0, Number(total) || 0);
  const size = Math.max(1, Number(pageSize) || 100);
  return Math.max(1, Math.ceil(count / size));
}

/* The instructions shown on one page. The page is clamped to the result so
   a stale page number can never read past the end of the array. */
export function disassemblerPage(result, page, pageSize) {
  const instructions = result?.instructions || [];
  const size = Math.max(1, Number(pageSize) || 100);
  const pages = disassemblerPageCount(instructions.length, size);
  const current = Math.min(Math.max(0, Number(page) || 0), pages - 1);
  const start = current * size;
  return {
    page: current,
    pageCount: pages,
    start,
    end: Math.min(instructions.length, start + size),
    instructions: instructions.slice(start, start + size),
  };
}

/* A virtual address in the form engineers expect to read. */
export function disassemblerAddress(value) {
  return disassemblerHex(value, 16);
}

/* A file offset in the form engineers expect to read. */
export function disassemblerOffset(value) {
  return disassemblerHex(value, 8);
}

/* Hexadecimal with a fixed width. */
function disassemblerHex(value, width) {
  try {
    const number = BigInt(value ?? 0);
    return `0x${number.toString(16).toUpperCase().padStart(width, "0")}`;
  } catch {
    return "0x" + "0".repeat(width);
  }
}

/* Instruction bytes as grouped hexadecimal. */
export function disassemblerBytes(value) {
  const bytes = Array.isArray(value) ? value : [];
  return bytes
    .map((byte) => (Number(byte) & 0xff).toString(16).toUpperCase().padStart(2, "0"))
    .join(" ");
}

/* A short file-size label for the results summary. */
export function disassemblerFileSize(value) {
  const bytes = Math.max(0, Number(value) || 0);
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} bytes`;
}

/* A plain-language error for a failed local request. Backend messages are
   not copied into the banner because they may contain a path or a stack. */
export function disassemblerErrorMessage(error) {
  const status = Number(error?.status) || 0;
  if (status === 0) return "The local server could not be reached.";
  if (status === 403) return "That file is outside your workspace or cannot be read.";
  if (status === 413) return "That file is too large to disassemble.";
  if (status === 400) {
    return "That file could not be disassembled: the file is malformed or is not a supported PE executable.";
  }
  if (status >= 500) return "That file could not be disassembled: the local decoder could not finish.";
  return "That file could not be disassembled.";
}

/* Run one disassembly against the stored state.
 *
 * The request callback is injected so the rules can be tested without a
 * browser or a backend. `onChange` is called once when loading starts and
 * once when the request finishes. */
export async function executeDisassembly(disasm, request, onChange = () => {}) {
  if (disasm.loading) return { requested: false, error: disasm.error || "" };
  const folder = String(disasm.folder || "").trim();
  const path = String(disasm.path || "").trim();
  if (!folder || !path) {
    disasm.error = "Choose a workspace and enter a file path.";
    onChange(disasm);
    return { requested: false, error: disasm.error };
  }

  disasm.loading = true;
  disasm.error = "";
  disasm.result = null;
  disasm.page = 0;
  onChange(disasm);

  try {
    const answer = await request(folder, path);
    const result = answer?.ok === true ? answer.result : null;
    if (!result || !Array.isArray(result.instructions)) {
      disasm.error = "The local disassembler returned no result.";
      return { requested: true, error: disasm.error };
    }
    disasm.result = result;
    disasm.page = 0;
    disasm.error = "";
    return { requested: true, result };
  } catch (error) {
    disasm.result = null;
    disasm.page = 0;
    disasm.error = disassemblerErrorMessage(error);
    return { requested: true, error: disasm.error };
  } finally {
    disasm.loading = false;
    onChange(disasm);
  }
}

/* One table row per instruction. Every backend string is escaped before it
   reaches the markup. */
export function disassemblerInstructionRows(result, page = 0, pageSize = 100) {
  const visible = disassemblerPage(result, page, pageSize);
  if (!visible.instructions.length) {
    return '<tr><td colspan="6" class="mu">No instructions were decoded.</td></tr>';
  }
  return visible.instructions
    .map(
      (instruction) =>
        `<tr><td class="mono tnum">${escapeHtml(disassemblerAddress(instruction.address))}</td><td class="mono tnum">${escapeHtml(disassemblerOffset(instruction.offset))}</td><td class="mono disasm-bytes">${escapeHtml(disassemblerBytes(instruction.bytes))}</td><td class="mono disasm-mnemonic"><b>${escapeHtml(instruction.mnemonic || "")}</b></td><td class="mono disasm-operands">${escapeHtml(instruction.operands || "")}</td><td class="mono tnum">${escapeHtml(instruction.size ?? 0)}</td></tr>`,
    )
    .join("");
}

/* The note shown when the backend stopped at one of its safety limits. */
export function disassemblerTruncationNote(result) {
  if (!result?.truncated) return "";
  const reason = String(result.reason || "").trim();
  return `<div class="disasm-limit" role="note"><span><b>More instructions available (truncated by limit).</b>${reason ? ` ${escapeHtml(reason)}` : ""}</span></div>`;
}

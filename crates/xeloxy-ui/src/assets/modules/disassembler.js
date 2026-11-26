/* Local PE disassembler helpers.
 *
 * This module has no DOM dependency. The view asks it for plain data and
 * markup-safe values, which keeps the pagination and path rules testable
 * without a browser.
 */

/** The file kinds the local disassembler accepts. */
const EXECUTABLE_EXTENSIONS = new Set([".exe", ".dll"]);

/** Normalize the API answer into the result the view reads. */
export function normalizeDisassembly(answer) {
  const result = answer?.result || answer;
  if (!result || !Array.isArray(result.instructions)) return null;
  return {
    format: result.format || "unknown",
    architecture: result.architecture || "unknown",
    fileSize: Number(result.file_size) || 0,
    sha256: String(result.sha256 || ""),
    header: result.header || null,
    instructions: result.instructions.map((instruction) => ({
      address: Number(instruction.address) || 0,
      offset: Number(instruction.offset) || 0,
      bytes: Array.isArray(instruction.bytes) ? instruction.bytes : [],
      mnemonic: String(instruction.mnemonic || ""),
      operands: String(instruction.operands || ""),
      size: Number(instruction.size) || 0,
    })),
    truncated: !!result.truncated,
    reason: String(result.reason || ""),
    totalInstructions: Number(result.total_instructions) || result.instructions.length,
    returnedInstructions:
      Number(result.returned_instructions) || result.instructions.length,
  };
}

/** Flatten a workspace tree and keep the PE files the view can inspect. */
export function executableFiles(tree) {
  const files = [];
  const visit = (node) => {
    if (!node) return;
    if (node.kind === "file") {
      const path = String(node.path || "");
      const dot = path.lastIndexOf(".");
      const extension = dot >= 0 ? path.slice(dot).toLowerCase() : "";
      if (EXECUTABLE_EXTENSIONS.has(extension)) {
        files.push({ path, name: String(node.name || path), size: Number(node.size) || 0 });
      }
    }
    for (const child of node.children || []) visit(child);
  };
  visit(tree);
  return files.sort((left, right) => left.path.localeCompare(right.path));
}

/** The number of pages needed for a number of instructions. */
export function disassemblerPageCount(total, pageSize) {
  const count = Math.max(0, Number(total) || 0);
  const size = Math.max(1, Number(pageSize) || 100);
  return Math.max(1, Math.ceil(count / size));
}

/** The instructions shown on one page. */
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

/** A virtual address in the form engineers expect to read. */
export function disassemblerAddress(value) {
  const address = Number(value) || 0;
  return `0x${address.toString(16).toUpperCase().padStart(16, "0")}`;
}

/** A file offset in the form engineers expect to read. */
export function disassemblerOffset(value) {
  const offset = Number(value) || 0;
  return `0x${offset.toString(16).toUpperCase().padStart(8, "0")}`;
}

/** Instruction bytes as grouped hexadecimal. */
export function disassemblerBytes(value) {
  const bytes = Array.isArray(value) ? value : [];
  return bytes.map((byte) => Number(byte).toString(16).toUpperCase().padStart(2, "0")).join(" ");
}

/** A short file-size label for the results summary. */
export function disassemblerFileSize(value) {
  const bytes = Math.max(0, Number(value) || 0);
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} bytes`;
}

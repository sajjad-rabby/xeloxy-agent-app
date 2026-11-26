# XELOXY Local Disassembler MVP — Implementation Specification (Part 3 of 4)

## 9. File selection

The disassembler sub-view opens inside `Tools & MCP`. To choose a target file:

1. Person selects a bound workspace folder (existing workspace list; no new picker).
2. The UI lists files under that folder (existing `/api/workspace/tree` with depth/entry caps).
3. Person picks a `.exe` or `.dll`; the UI posts `/api/disassemble` with `{ folder, path }`.

No new native file picker is introduced. The existing picker is folder-only and stays that way; the disassembler reuses the workspace tree. A file outside the bound workspace cannot be requested: `authorised_folder` rejects it, and `WorkspaceGuard` resolves `path` against the root, refusing `..`, absolute paths, and symlink escapes.

## 10. Permission behavior

The disassembly path runs under `PermissionSet::read_only()`:
- `FsRead` — Allow (inside workspace).
- `FsReadExternal` — Deny (a file outside the workspace is refused).
- `FsWrite`, `FsDelete`, `Shell`, `Network`, `Install`, etc. — Deny.

No new capability is added to `Capability`. No approval flow is triggered by default because `FsRead` is allowed outright in `read_only()`.

If a future variant wants to read outside the workspace, it would require `FsReadExternal` → `NeedsApproval` → `ApprovalHub::ask` with an `ApprovalPrompt { capability: FsReadExternal, ... }`. That is out of MVP scope; the spec records it only as a clearly-marked extension point, not as something to build.

## 11. Audit flow

Every disassemble call is recorded with `AuditLog` (`AuditKind::ToolCall`, action `"disassemble"`, capability `"fs_read"`, outcome `"allow"`/`"deny"`), detail carrying only redacted-safe fields: `folder` (redacted path), `file_name` (not full path), `file_size`, `sha256`, `format`, `architecture`, `returned_instructions`, `truncated`. The `Redactor` scrubs secrets before writing, consistent with all other audit entries.

The event bus (`AppEvent`) carries only lifecycle/status: a `Status { message }` event such as "Disassembly started" / "Disassembly finished". No instruction bytes or addresses are published on the bus.

Next piece: `Tools & MCP` sub-view, frontend state/actions/pagination/errors/accessibility.
# XELOXY Local Disassembler MVP — Implementation Specification (Part 4 of 4)

## 12. `Tools & MCP` sub-view

The disassembler is a sub-view of the existing `Tools & MCP` top-level item (`state.view === "tools"`), reached by a new sub-mode `state.toolsSub = "disasm"`. No new top-level navigation item is added.

The sub-view renders:
- A workspace picker (reuse existing bound-workspace list) to select the folder.
- A file input showing the chosen target path (relative to folder), plus a "Choose file" button that sets the path manually and a "Disassemble" button.
- A results panel: format, architecture, file size, SHA-256, entry point, section table (name, VA, size, executable flag), and an instruction table.
- Instruction table columns: Address, Offset, Bytes, Mnemonic, Operands, Size. Rows are escaped; bytes shown as hex groups.
- Pagination controls: page size selector (default 100 instructions per page), prev/next, page indicator "N of M", and a "Load more" affordance when truncated.
- Error banner: plain-language message, no stack traces, no file contents, no paths outside the workspace name.

## 13. Frontend state (additions to `state.js`)

```js
toolsSub: null,            // null | "disasm"
disasm: {
  folder: "",              // bound workspace folder
  path: "",                // file relative to folder
  result: null,            // DisassembleResult JSON
  page: 0,                 // current page index
  pageSize: 100,           // instructions per page
  loading: false,
  error: "",
},
```

## 14. Frontend actions (additions to `actions.js`)

- `toolsSub("disasm")` — sets `state.view = "tools"`, `state.toolsSub = "disasm"`, clears error/result.
- `disasmPickFolder()` — posts `/api/workspace/pick-folder`; on success sets `state.disasm.folder`.
- `disasmSetPath(value)` — sets `state.disasm.path` (kept across redraws).
- `async disasmRun()` — validates folder+path non-empty, sets loading, posts `/api/disassemble` with `{ folder, path }`, stores result, resets page to 0, clears error, sets loading false. On ApiError sets `state.disasm.error` and leaves result null.
- `disasmPage(delta)` / `disasmSetPageSize(n)` — adjust paging; no new network call (result already in memory, bounded to 50k instructions).
- `disasmClear()` — clears result/error/path.

The "Disassemble" button is disabled while loading or when folder/path empty. A single in-flight request guard prevents overlapping calls.

## 15. Pagination

Backend returns up to 50k instructions in one response (limit from Part 8). Frontend pages client-side over that array: `slice(page*pageSize, (page+1)*pageSize)`. If `result.truncated`, show a "More instructions available (truncated by limit)" note; no "load more" endpoint in MVP because the bounded response is already capped. This keeps interactions simple and avoids streaming complexity.

## 16. Errors and accessibility

- Errors: `state.disasm.error` shown in a banner with `role="alert"`, plain language ("That file could not be disassembled: ..."). Network failures map to "The local server could not be reached." 403 maps to "That file is outside your workspace or cannot be read." 413 maps to "That file is too large to disassemble."
- Every table uses `<table>` with `<thead>`/`<th scope="col">`; buttons use `data-a` dispatch consistent with the rest of the app; the file input and buttons carry `aria-label`.
- Focus returns to the "Disassemble" button after a run completes; toasts follow the existing `render.js` toast convention.

## 17. Non-interactive boundary

No event-bus payload carries instructions. No `AppEvent` variant is added for disassembly. The bus may carry a generic `Status` line only if the backend chooses; that is optional and out of MVP scope.

End of specification. Next: test strategy and release gating (implementation plan), delivered as a separate small piece.
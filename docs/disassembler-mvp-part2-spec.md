# XELOXY Local Disassembler MVP — Implementation Specification (Part 2 of 4)

## 6. Data model (`xeloxy-disasm::model`)

All types derive `Serialize`/`Deserialize` and are JSON-stable. Nothing here is persisted to `redb`; results live only in HTTP responses.

```rust
pub struct DisassembleRequest {
    pub folder: String,        // bound workspace folder
    pub path: String,          // file relative to folder
}

pub enum Format { Pe, Unknown }

pub struct HeaderInfo {
    pub machine: String,       // e.g. "x86", "x64"
    pub entry_point_rva: Option<u64>,
    pub image_base: Option<u64>,
    pub sections: Vec<SectionInfo>,
}

pub struct SectionInfo {
    pub name: String,
    pub virtual_address: u64,
    pub virtual_size: u64,
    pub raw_offset: u64,
    pub raw_size: u64,
    pub executable: bool,
}

pub struct Instruction {
    pub address: u64,          // virtual address
    pub offset: u64,           // file offset of the bytes
    pub bytes: Vec<u8>,        // raw bytes (bounded length)
    pub mnemonic: String,
    pub operands: String,
    pub size: u16,
}

pub struct DisassembleResult {
    pub format: Format,
    pub architecture: String,
    pub file_size: u64,
    pub sha256: String,
    pub header: Option<HeaderInfo>,
    pub instructions: Vec<Instruction>,
    pub truncated: bool,
    pub reason: Option<String>,
    pub total_instructions: usize,
    pub returned_instructions: usize,
}
```

## 7. API contracts (`xeloxy-ui` routes, Axum)

Two routes added to `crates/xeloxy-ui/src/lib.rs` router:

### `POST /api/disassemble`

Body: `{ folder, path }`.
- Canonicalizes `folder` against bound workspaces (`authorised_folder`, reuses `workspace_api` pattern).
- Reads file bytes via `FileService::new(&root, PermissionSet::read_only())` → `FsRead` only; `FsReadExternal` is denied.
- Runs `disassemble(bytes)` inside `celoxy-disasm` with bounds from Part 8.
- Returns `200 { ok: true, result: DisassembleResult }` or `400 { ok: false, error }`.

### `GET /api/disassemble/capabilities`

No body. Returns `{ ok: true, formats: ["pe"], architectures: ["x86","x64"], max_bytes: N, max_instructions: M }`. Lets the UI enable the view only when the crate is compiled in.

Errors map through a shared `DisasmError` → HTTP status: `400` malformed/unsupported, `403` outside workspace or denied, `413` too large, `500` internal. No instruction payloads on the event bus (Part 4 decision: bus carries lifecycle/status only).

## 8. Safety limits (`xeloxy-disasm::limits`)

| Limit | Value | Enforced where |
|---|---|---|
| Max file size read into memory | 32 MiB | `FileService.read` already caps viewer at 512 KiB; disasm raises to 32 MiB but rejects larger with `413` |
| Max instructions returned per request | 50_000 | decode loop |
| Max bytes decoded per request | 16 MiB | decode loop |
| Per-instruction byte cap | 16 bytes | instruction serialization |
| Decode wall-clock budget | 5 seconds | `std::time::Instant` check each iteration; returns partial + `truncated=true` |
| Stack/heap recursion | none | iterative decode only, no recursion |

On any limit hit: stop, return what was decoded, set `truncated: true`, `reason` describes the limit. Never throw; always degrade gracefully.

Next piece: file selection, permission, approval, audit flow.
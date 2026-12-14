# XELOXY Local Disassembler MVP — Implementation Specification (Part 1 of 4)

## 1. Purpose

A read-only, local-only interactive disassembler MVP for XELOXY, grounded exclusively in the XELOXY repository. It inspects an executable on disk and renders its disassembly in the existing `Tools & MCP` view. No binary is executed. No external analysis tools (`dumpbin`, `objdump`, IDA, Ghidra, Capstone binaries, etc.) are used. Nothing is installed and nothing is implemented during this specification phase.

## 2. MVP boundary (ratified)

- **Supported formats:** PE/COFF (.exe, .dll) only.
- **Supported architectures:** x86 and x64.
- **Explicitly deferred:** ELF, Mach-O, ARM/ARM64, .NET metadata, symbol servers, remote debugging.
- **Read-only:** only `FsRead` is ever required. The crate never writes to disk and never spawns a process.
- **Placement:** a sub-view inside the existing `Tools & MCP` top-level navigation item; no new navigation, no MCP involvement in native analysis.

## 3. Crate layout

A single new workspace crate: `crates/xeloxy-disasm`.

```
crates/xeloxy-disasm/
  Cargo.toml
  src/
    lib.rs            # public API surface
    model.rs          # result data model (serde)
    pe.rs             # PE/COFF parsing via `object`
    decode.rs         # x86/x64 decoding via `iced-x86`
    limits.rs         # byte/budget/timeout guards
    error.rs          # DisasmError + XeloxyError mapping
    tests/            # unit + malformed-input + fixture tests
  fixtures/           # tiny PE binaries committed for tests
```

No other crate is modified except:
- root `Cargo.toml`: add `xeloxy-disasm` to `[workspace].members` and `[workspace.dependencies]`.
- `crates/xeloxy-ui/src/lib.rs`: add a `disasm_api` module and two Axum routes.

## 4. Dependency contract

- `object` 0.41.0 — pure-Rust unified object-file parser; `Apache-2.0 OR MIT`; supports PE/COFF. Already validated. Adds sections, symbols, entry point, architecture.
- `iced-x86` 1.22.0 — pure-Rust MIT-licensed x86/x64 decoder with Intel-style formatting. Already validated. Decodes bytes into instructions.
- `sha2`, `blake3`, `tempfile` — already in the workspace; reused for file hashing and scratch. No new transitive crates beyond what `object`/`iced-x86` already pull.
- **Not added:** `goblin`, `capstone`, `yara`, or any C-dependent crate. No C toolchain required.

## 5. Non-goals (explicit)

- No decompilation, no control-flow graph, no function recovery beyond symbol names.
- No execution, emulation, or sandboxing of the inspected binary.
- No network access for symbol lookup.
- No durable analysis-session model; analysis results live in bounded HTTP responses only.
- No changes to the research material or any upstream implementation of another agent application.

Next piece: API contracts, data model, and limits.
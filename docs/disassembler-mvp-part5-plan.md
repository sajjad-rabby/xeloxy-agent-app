# XELOXY Local Disassembler MVP — Test Strategy, Release Gating & Implementation Plan (Part 5 of 4)

## 18. Test strategy (no repository changes during this phase)

### Unit tests — `crates/xeloxy-disasm/src/tests/`
- PE parsing: valid PE32/PE32+ header, machine type (x86=x86, x64=x64), entry point RVA, image base, section table (name, VA, raw offset, size, executable flag), import directory presence.
- Malformed inputs: empty file, truncated DOS header, bad PE signature, bad COFF magic, section table claiming bytes beyond file size, zero-sized section, non-PE file (text file renamed .exe). Each must return a `DisasmError`, never a panic.
- Decode: a small known x86/x64 byte sequence decodes to expected mnemonics/operands/addresses; an undecodable byte stream stops gracefully without crashing (returns decoded prefix + truncated).
- Limits: file > 32 MiB rejected; decode beyond 50k instructions or 16 MiB returns partial + `truncated=true`; per-instruction byte cap respected.
- Fuzzing target: `disassemble(bytes)` on random byte slices of length 0–4096 must never panic (cargo fuzz-style property; can be run as a unit test with arbitrary input generator).

### Fixtures
- Commit tiny hand-built PE32 and PE32+ binaries under `crates/xeloxy-disasm/fixtures/` (generated once, checked in). Used by unit tests and by the UI smoke test. Fixtures contain only harmless code (e.g. a function that returns a constant); nothing executes them.

### Integration tests — `crates/xeloxy-ui/src/tests.rs` pattern
- Reuse `AppState::bootstrap_with_vault` + `crate::router(state)` then hit `/api/disassemble` with an axum test client.
- Valid fixture → `200 { ok: true, result }` with correct format/architecture/size/sha256/section count.
- Path outside bound workspace → `403` (WorkspaceGuard / authorised_folder rejection).
- Missing/unknown file → `400`.
- Non-PE file → `400` unsupported format.
- Locked profile → API refused (existing `refuse_while_locked` middleware covers it; assert a disassemble call returns locked status while `state.locked` is true).
- Capabilities endpoint → `200 { formats: ["pe"], architectures: ["x86","x64"], ... }`.

### Frontend smoke tests
- JS-level: `disasmRun` with empty folder/path disables button and sends no request; `disasmRun` with valid input stores `state.disasm.result` and resets page to 0; pagination slice bounds correct; truncated flag renders note.
- These are covered by existing unit/test conventions; no browser automation required for MVP.

### Dependency / license gate
- `cargo tree` on `xeloxy-disasm`: no C toolchain crates, no `capstone`/`goblin`/`yara`.
- License review: `object` (`Apache-2.0 OR MIT`), `iced-x86` (`MIT`) — both compatible with workspace MIT license. Record in `THIRD_PARTY_NOTICES.md`.

### No network, no execution
- Tests never spawn `dumpbin`/`objdump`/etc. Tests never execute fixture binaries. Tests never open network sockets. `celoxy-disasm` declares no `network` capability usage; `PermissionSet::read_only()` denies `Network`.

## 19. Release gating

Before the disassembler may ship in a release:
1. `cargo build --release` and `cargo test --workspace` pass (660 existing tests + new disasm tests).
2. `cargo clippy --workspace -- -D warnings` clean.
3. `cargo tree` confirms no forbidden crates and no C toolchain dependency.
4. License/notice check passes for `object` and `iced-x86`.
5. Security review confirms: `FsRead`-only path, no new `Capability`, no `ApprovalHub` call required in MVP, audit entries redacted, no instruction payloads on event bus.
6. UI conventions check: new `data-a` actions follow existing naming; accessibility (table headers, aria-labels, role="alert" error banner) present; no new top-level navigation.
7. The spec is read-only: this phase produces only docs under `docs/` and no source changes. Implementation is a separate, later phase.

## 20. Implementation plan (read-only this phase; execute later)

| Step | Work | Repo files touched |
|---|---|---|
| 1 | Add `xeloxy-disasm` crate to workspace (`Cargo.toml` members + dependencies). | root `Cargo.toml` |
| 2 | Create `crates/xeloxy-disasm/` with `lib.rs`, `model.rs`, `pe.rs`, `decode.rs`, `limits.rs`, `error.rs`. | new crate |
| 3 | Add `disasm_api` module + `/api/disassemble` and `/api/disassemble/capabilities` routes to UI router. | `crates/xeloxy-ui/src/lib.rs` + new `disasm_api.rs` |
| 4 | Wire `state.disasm`, actions, and `toolsSub="disasm"` sub-view rendering into `tools.js`. | `crates/xeloxy-ui/src/assets/modules/{state.js,actions.js,views/tools.js}` |
| 5 | Add unit + integration tests + fixtures. | `crates/xeloxy-disasm/src/tests/`, `crates/xeloxy-disasm/fixtures/`, `crates/xeloxy-ui/src/tests.rs` |
| 6 | License/notice update. | `THIRD_PARTY_NOTICES.md` |

All steps preserve local-only operation, Rust-first architecture, `PermissionSet`/`ApprovalHub`/`AuditLog` enforcement, the redb task model, and existing UI conventions. No external analysis tools are ever invoked. Nothing is executed. Nothing is installed during this specification phase.

Deliverable location: `E:\Xeloxy Agent APP\docs\disassembler-mvp-part{1..5}.md`. No source files were modified and no packages installed during this phase.
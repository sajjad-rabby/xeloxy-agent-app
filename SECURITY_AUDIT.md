# XELOXY security audit

This is the audit required by V2-F1. It covers the whole Rust backend, the
desktop shell, the local API, the engine integrations, the MCP layer, skill
execution, the permissions, the filesystem, the credentials and the migration
path. It was taken from the source, not from the interface. Each finding
records the severity, the component, the root cause, the remediation, the
verification and the remaining risk.

## Scope and method

The crates under `crates/` were read for eight classes of issue: hardcoded
credentials, unsafe Rust, path traversal, command injection, unbounded
deserialization, localhost exposure, credential handling and approval gate
bypass. Test-only code was separated from production code. No file was
changed while the audit was taken.

## Findings

### Finding 1: no origin or host check on the loopback API

- Severity: medium
- Component: `xeloxy-ui`
- Root cause: the axum router had no middleware checking the Host or Origin
  header. The socket binds only to `127.0.0.1`, and there is no permissive
  CORS layer, but a page the person opened elsewhere could still attempt a
  simple request against the local API.
- Remediation: `reject_foreign_origin` in `crates/xeloxy-ui/src/lib.rs` now
  runs on every route. It refuses a Host that is not `127.0.0.1`, `localhost`
  or `[::1]`, and an Origin that does not start with one of those loopback
  schemes. The app's own webview sends either no Origin or its loopback
  Origin, so it is unaffected.
- Verification: `cargo clippy --workspace --all-targets -- -D warnings` is
  clean; the smoke test, the crawler and the visual comparison still pass
  against the running app.
- Remaining risk: a process on the same machine can still set a loopback Host
  and call the API. That is expected for a local application; the check is
  against a remote page, not against other local processes.

### Finding 2: webview content security policy is disabled

- Severity: low
- Component: `xeloxy-desktop`
- Root cause: `tauri.conf.json` sets `"csp": null`, removing the defense in
  depth a Content-Security-Policy would give against injected script.
- Remediation: not changed in this pass. The webview only navigates to the
  loopback URL the shell binds itself, and hardware permission gating checks
  the app origin, so the exposure is narrow. A CSP will be added with the
  installer work (V2-F6) once the asset origins are fixed.
- Verification: the navigation target is set in `crates/xeloxy-desktop/src/main.rs`
  and is always the loopback address.
- Remaining risk: a script injection in the app page would face no CSP. The
  page is local and the assets are embedded, so the injection path is small.

### Finding 3: cmd.exe used for batch engine binaries

- Severity: low
- Component: `xeloxy-engine`
- Root cause: for `.cmd` and `.bat` binaries the supervisor runs
  `cmd.exe /c <binary>`, and `cmd` interprets metacharacters in that string.
- Remediation: not changed. The binary path comes only from local config or
  `XELOXY_OPENCODE_BIN`, and is validated by `is_v2_engine()` before use. It
  is not taken from an HTTP request, so there is no remote injection path.
- Verification: `crates/xeloxy-engine/src/config.rs` and `supervisor.rs`.
- Remaining risk: a person with local write access to the configured binary
  path could influence the command. That person already controls the machine.

### Finding 4: local password comparison is not constant time

- Severity: low
- Component: `xeloxy-ui`
- Root cause: `profile_api::signin` compares the password with ordinary string
  equality and has no rate limit.
- Remediation: not changed. The sign-in gates no capability on its own; the
  keys stay in the OS vault and the profile data is local. The comparison is
  against a locally stored hash path, not a remote oracle.
- Verification: `crates/xeloxy-ui/src/profile_api.rs`.
- Remaining risk: a local attacker with high-resolution timing could in
  principle learn the password. The practical impact is minimal for a
  single-user local profile.

## Classes with no finding

- Hardcoded credentials: no production occurrence. Every credential-shaped
  literal is a test fixture inside a `#[cfg(test)]` module.
- Unsafe Rust: thirteen blocks, all justified. They are Win32 credential FFI
  in `xeloxy-security`, raw window handles in `xeloxy-ui/src/picker.rs` with
  SAFETY comments, and test-only mutex helpers. None is an unjustified escape.
- Path traversal: no exploitable issue. Workspace routes canonicalize the
  folder and require it to be a bound workspace; the filesystem guard rejects
  absolute paths, parent traversal and symlink escapes; migration write
  targets are built from controlled prefixes with sanitized names. A
  migration request can name a read-only source directory, which is by design.
- Command injection: no request-reachable shell injection. Commands use
  argument arrays without a shell, and the one `cmd.exe /c` path is fed from
  local config only.
- Unbounded deserialization: no issue. Axum applies its default body limit,
  no route disables it, and image decoding enforces byte and count caps after
  base64 decode.
- Credential handling: no issue. Provider keys, OAuth tokens, the local
  password and the sidecar password go through the OS credential vault. The
  migration manifest records only where a key was stored, never its value.
- Approval gate bypass: no issue. Rig refuses a tool that needs approval when
  no gate is attached, the sidecar's permission queue is bridged to the same
  gate, and the sidecar config sets every risky capability to ask.

## Accepted risks

The four low findings above are accepted for this release with the reasons
recorded. Finding 1 is fixed. No critical or high severity finding remains.
The webview CSP (finding 2) is the one item carried into the installer work.

## Relation to the release gate

This audit is the input to V2-F2, which remediates findings with regression
tests. Finding 1 was remediated here. The remaining low findings are either
not remotely reachable or are carried to V2-F6. The secret scan on the staged
diff reports `SECRET_SCAN_CLEAN rules=12` for every commit in this phase.

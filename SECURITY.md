# Security policy

XELOXY is a local-first desktop agent workbench for Windows. It holds
provider keys, runs an agent that can touch the filesystem, and drives the
machine through a native helper. A vulnerability in it is therefore a
vulnerability in someone's local session.

This document says how to report a problem, what the threat model is, and
what the current posture is. It is the same posture the
[security audit](docs/history/SECURITY_AUDIT-2026-11-20.md) records, written
for a reader who wants to know before they install.

---

## Reporting a vulnerability

**Do not open a public issue.** This repository is private, but a report in
an issue tracker is still a report in a tracker.

Use GitHub's private reporting for this repository:

**Security → Report a vulnerability** on `sajjad-rabby/xeloxy-agent-app`.

If private advisory reporting is not available to you, contact the
maintainer directly through the same private channel that was used to grant
you repository access, and ask for a private channel in return.

Please report privately first. Do not open a pull request, an issue, a
discussion, a social post or a log paste containing the detail.

### What to include

| | |
| --- | --- |
| What you did | The steps, in order, from a clean profile. |
| What you expected | The behaviour the product promises. |
| What happened | The behaviour you saw, including the exact text. |
| The build | The version, and where it was installed from. |
| The machine | The Windows version. The CPU, GPU and model provider are useful context. |
| Proof | A capture or a log, with secrets removed. |

### What happens next

| | |
| --- | --- |
| Acknowledgement | Within three working days. |
| First assessment | Within ten working days: confirmed, needs more information, or not a vulnerability. |
| Fix | A regression test goes in with the fix, not after it. |
| Credit | You are named in the advisory unless you ask not to be. |

A good report is worth more than a quick one. A report that includes the
steps, the version and a clean reproduction is usually fixed on the first
pass.

### What is not a vulnerability

- The app is local-first and the local API is loopback-only. Another process
  on the same account can reach it; that is the design of a local app and it
  is not a vulnerability on its own.
- Provider branding is drawn locally and deterministically. A provider's own
  logo not appearing is cosmetic.
- The local profile password gates the interface, not the vault. A password
  that is "guessable" is still the user's choice, and the vault is a separate
  boundary.
- A model answering badly, choosing a bad tool, or refusing to answer is not
  a security defect. The tool gate, not the model, is the boundary.
- An unsigned setup showing SmartScreen warnings is recorded as a known
  limitation, not a vulnerability. See
  [Windows code signing options](docs/WINDOWS_CODE_SIGNING_OPTIONS.md).

---

## The threat model

XELOXY runs as one user process on one Windows machine. It is trusted to act
on behalf of that user. It is not trusted with anything the user does not
already have.

| In scope | Out of scope |
| --- | --- |
| A malicious or compromised model | The model behaving badly on its own |
| A malicious MCP server or tool | The model choosing a tool badly |
| A hostile web page attacking the local API | Another local user on the same account |
| A tampered release artifact | The user's own account compromise |
| A traversal or injection through a route | Denial of service by the owner |
| A credential leaking into a log or a profile file | The OS credential store itself |
| A helper outliving its lease | A malware already running as the user |

The rules that follow from that:

- **The model is the untrusted input.** Every tool call is judged by a
  capability, gated by one approval rule, and written to the audit log
  *before* the tool runs. A tool that needs a person and has no gate attached
  is refused.
- **A remote page is the untrusted input.** The local API binds to
  `127.0.0.1` and refuses a foreign `Host` or `Origin`.
- **A release artifact is untrusted input.** The setup's payload is checked
  against `checksums.txt` before it is packed and again when it is read.
- **The provider key is the crown jewel.** It lives in the Windows Credential
  Manager and is read by the vault alone.

---

## What the product does today

### Credentials

- Provider keys, OAuth tokens, the local profile password and the sidecar
  server password go through the OS credential vault. The engine's password
  reaches the child process only as an environment variable of that process;
  it is never written to a file, never placed in a URL and never logged.
- Engine runtime bearer values travel on a separate redacted
  `EngineConfig.runtime_env` channel and are not mixed into the ordinary
  configuration path.
- The migration manifest records *where* a key was stored, never its value.
- No credential is placed in the setup, the application configuration, the
  repository or a plugin's output.

### The local API

- The server binds to `127.0.0.1` only.
- `reject_foreign_origin` runs on every route. A `Host` that is not
  `127.0.0.1`, `localhost` or `[::1]`, or an `Origin` that does not start with
  one of those loopback schemes, is refused. The app's own webview sends
  either no `Origin` or its loopback `Origin`, so it is unaffected.
- Axum's default body limit applies. No route disables it.
- The desktop IPC commands are a separate channel from the Axum routes, and
  they are restricted to the exact webview label `main`. They answer in typed
  DTOs and never carry a native identity or a credential.

### The native helper

- One helper process per native lease. A lease is released only after the
  child's termination is confirmed; `AdapterCleanupResult` carries both
  `terminated` and `cleanup_confirmed`, and the lease is released only when
  both are true.
- The helper keeps exactly one source PNG per observation. A zoom crops those
  exact pixels and never re-captures, so a zoom cannot race the screen.
- Broker images live in a separate bounded store — 8 MiB per image and
  64 MiB in total — keyed by `ImageId`. `claim_image` is fenced, so two
  callers cannot take the same image.
- The computer bridge uses a per-launch bearer token on its own channel.

### The engines

- The OpenCode sidecar is started with a working directory that comes from
  the request, never from a constant.
- The sidecar is the V2 build or it is not started. The V1 compatibility shim
  is gone.
- The sidecar's own configuration sets every risky capability to ask, and the
  sidecar's permission queue is bridged to the same approval gate Rig uses.
- Both engines share one prompt module, so the identity and the tool list are
  the same in either.

### The filesystem

- Workspace routes canonicalize the folder and require it to be a bound
  workspace.
- The filesystem guard rejects absolute paths, parent traversal and symlink
  escapes.
- Migration write targets are built from controlled prefixes with sanitized
  names.
- Commands run as argument arrays without a shell. The one `cmd.exe /c` path
  exists for `.cmd` and `.bat` engine binaries, is fed from local
  configuration only, and the path is validated before use.

### The installer

- The setup requests `user` execution level. It writes to the user's folders
  and to HKCU, and never asks for administrator rights.
- The program folder and the profile folder are separate. An upgrade keeps
  the profile; an uninstall removes the program files, the shortcuts and the
  registration, and leaves the person's data alone.
- An ordinary install opens no debugging port. Port 9222 stays closed unless
  the remote debugging argument is supplied deliberately.
- A published version is immutable. The NSIS build refuses to overwrite a
  published setup, and a partial output is removed rather than left behind.

### The provider marks

Provider branding is local-only and deterministic. A known provider gets its
licensed local mark, an unknown local provider gets the local-runtime mark,
and an unknown remote provider gets a deterministic accessible monogram.
Nothing is fetched from a remote asset host to draw a provider's name.

---

## Known limitations

These are recorded honestly, with the reason and the plan.

| | | |
| --- | --- | --- |
| No code signature on the setup | The setup is unsigned, so SmartScreen warns and the file has no publisher chain. | Recorded in [Windows code signing options](docs/WINDOWS_CODE_SIGNING_OPTIONS.md). The artifacts are published with a SHA-256 sidecar instead. |
| No webview Content Security Policy | `tauri.conf.json` sets `csp: null`, so a script injection in the app page would face no CSP. | The webview only ever navigates to the loopback URL the shell binds itself, and the assets are embedded. A CSP goes in with the work that fixes the asset origins. |
| The local password comparison is not constant time | `profile_api::signin` uses ordinary string equality and has no rate limit. | The sign-in gates no capability on its own; the keys stay in the OS vault and the data is local. The impact for a single-user local profile is minimal. |
| `cmd.exe` for batch engine binaries | A `.cmd` or `.bat` engine binary is run through `cmd.exe /c`, which interprets metacharacters. | The path comes only from local configuration or `XELOXY_OPENCODE_BIN`, never from a request, and is validated before use. |

The full audit, with severities, remediations, verification and remaining
risk, is in
[the security audit](docs/history/SECURITY_AUDIT-2026-11-20.md).

---

## Supported versions

| Version | Supported | Notes |
| --- | --- | --- |
| `0.1.1` | Yes | The current development line. |
| `0.1.0` | Security fixes only | The published release. Its artifacts are immutable. |

A security fix is a new version. A published artifact is never edited in
place, because an artifact that changes after it was published is an artifact
that cannot be verified.

---

## For people who are about to install

The setup is unsigned. If you did not build it yourself, compare the
SHA-256 against the published sidecar before you run it:

```powershell
Get-FileHash .\XELOXY-Setup-<version>-x64.exe -Algorithm SHA256
Get-Content .\XELOXY-Setup-<version>-x64.exe.sha256
```

The two must agree. The profile is created in your own folder and nothing is
written outside it.

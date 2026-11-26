# Final consolidated report

This is the closure report for the XELOXY 0.1.0 Gumroad release. It states
what was built, what was verified, what was published and what remains open.

## 1. Release identity and source

| | |
| --- | --- |
| Product | XELOXY 0.1.0 |
| Publisher | Symcora |
| Windows identity | `com.xeloxy.desktop` |
| Branch | `wip/phase0-2026-11-07` |
| Commit at release build | `5e09539bffac4aeb3653e29799047833e713e94a` |
| Release source diff SHA-256 | `0b58711d5777f4c12650692de1660b578c65e8747430bb8206a8ddc829631a41` |
| Application release folder | `E:\XELOXY-Rust\release\0.1.0` |
| Customer setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.0-x64.exe` |
| Distribution | Gumroad product `58qyfyoDxE0RXPGeQQoGaA==` |
| Landing page | `https://nerdalpha.gumroad.com/l/xeloxy-agent-app` |
| Publication status | Published as XELOXY at $0 |

The release binaries include reviewed working-tree source changes that have not
been committed. No automatic commit or push was made.

## 2. Build gates

The final gates passed: formatting clean, Clippy clean with `-D warnings`,
1,126 tests passing with none failing and two ignored, a clean release build,
`cargo audit` with zero vulnerabilities and eight accepted warnings, the bill of
materials checked against the lock file (900 packages and 34 direct
dependencies), the secret scan clean with 12 rules, and all release checksums
verified.

The final work implemented the authoritative workspace lifecycle. The named
`/api/settings/workspaces` endpoint is authoritative and `/api/workspaces`
remains a compatibility delegate. Registration, rename, removal, stable UUIDs
and canonical paths persist. The one-time workspace migration backs up the
closed `tasks.redb` before changing it, avoiding the Windows sharing violation
that occurs when an open Redb file is copied.

## 3. Customer installer

| | |
| --- | --- |
| Framework | NSIS 3.13 with Modern UI 2 |
| Setup size | 95,241,129 bytes |
| Setup SHA-256 | `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722` |
| Checksum sidecar | `XELOXY-Setup-0.1.0-x64.exe.sha256` |
| Identity | XELOXY 0.1.0, Symcora, `com.xeloxy.desktop` |

The wizard has a welcome page, an informational notice, component selection, a
program-folder page, a separate user-data-folder page, extraction progress and
a completion page. NSIS owns the wizard, shortcuts, Installed Apps entry and
uninstaller. The tested Rust installer CLI owns the file work, manifest, engine
deployment and profile pointer. The install is per user and needs no
administrator rights.

The payload is the four verified release files, including OpenCode V2 2.0.26.
The build checks every hash before packing. WebView2 is detected and reported;
it is not downloaded. No unrelated tool is installed. No service, task or
startup entry is created.

The setup and all three XELOXY executables are unsigned. The bundled OpenCode
engine retains its upstream Anomaly Innovations Authenticode signature. The
customer notice explains **Unknown publisher** separately from SmartScreen
and tells the customer to verify the SHA-256 before proceeding.

## 4. Test evidence

The final setup was installed into a fresh isolated directory with a temporary
profile. The install exited successfully. All four deployed payload hashes
matched `checksums.txt`; the profile pointer was correct; the registry held
`XELOXY / 0.1.0 / Symcora`; and the Start Menu shortcut was present.

The installed desktop application passed 18 of 18 workspace checks: register,
stable ID, canonical path, persistence, rail entry, file tree, UI rename, UI
remove, session binding/history, and no uncaught JavaScript exception.

The installed application restored two provider credentials and reached
`model_ready` with the bundled OpenCode 2.0.26 engine. A real chat through the
installed WebView returned `SMOKE OK` in 922 ms through the NVIDIA-backed Rig
engine. The API and the closed `tasks.redb` both showed the persisted user
message and assistant reply. A normal window close stopped the application and
its OpenCode sidecar without an orphan or shutdown error.

The migration reproduction backed up the closed pre-migration `tasks.redb` to
`E:\XELOXY-Rust\profile-migration-repro\config\backups\tasks-1795520300622.redb`
with SHA-256
`aa29f1a577362dc64f46cc7db07b8ffd30ee2a68570e59e3198f10b51f0bd09a`,
then set `workspaces_migrated=true`. The ordinary launch exposed no port 9222
and logged no shutdown error. The temporary reproduction profile and logs
were removed after the hash evidence was recorded.

An earlier OpenCode automatic-routing request hit a Gemini free-tier quota
error and persisted no assistant reply. It is recorded as a failed attempt,
not as a pass.

## 5. Gumroad delivery

Gumroad is the storefront and delivery channel. The setup is a complete
installer, not a bootstrapper. The wizard has no licence key prompt, by owner
approval, because Gumroad already delivers only to purchasers. The customer
receives the setup and its SHA-256 sidecar together.

A separate `gumroad-check` helper verifies keys through the official API with
`increment_uses_count=false`, refuses refunded, disputed and inactive
subscriptions, reads the key from standard input and has five passing tests.
It is a developer tool, not part of the customer setup.

The product is published as XELOXY at $0. The live page shows both customer
files as EXE and SHA256, the unsigned/SmartScreen wording, the avatar-rights
disclosure and no licence-key prompt. The setup and sidecar were downloaded
from Gumroad's signed seller URLs: the remote setup matched the local
95,241,129-byte file and SHA-256 exactly, and the 93-byte remote sidecar
contained the exact expected hash and filename. This verifies the published
bytes; it is not a live customer purchase or customer-library download.

After the evidence was recorded, the final isolated installation was
uninstalled with exit code 0, its registry and shortcut residue was removed,
and the disposable QA profiles, logs, staging copies and scratch downloads
were deleted. The QA-only local-password credential was removed after no real
profile referenced it; provider and MCP credentials were preserved.

## 6. Disclosures and remaining items

- **Unsigned installer.** The unsigned state is accepted for this Gumroad
  release. Windows may show **Unknown publisher** and/or SmartScreen. The
  customer is told to verify the setup hash before choosing **More info →
  Run anyway**. No public signature, SmartScreen reputation, Store release or
  warning-free first download is claimed.
- **Avatar portrait rights.** The original portrait is included unchanged.
  Redistribution rights are not verified or cleared by the application
  licence, dependency licences, SBOM or notices. The Gumroad release notes
  disclose this; no clearance is claimed. Written confirmation from the rights
  holder remains outstanding.
- **User-dependent tests.** A live customer purchase/download, a clean
  Windows machine, WebView2 missing, camera and microphone hardware, Arc
  A380, Slack live authentication and a Kiri container test need the person or
  other hardware.
- **User decisions.** A background reminder service and startup entry, and
  removal of the historical NVIDIA fixture in Git history, still need
  explicit approval.

## 7. Gate decision

The engineering gates are green, the final customer setup is verified, the
installed application is working, the Gumroad publication and its two files
were read back and independently downloaded, and the unsigned-warning and
avatar-rights disclosures are accurate. XELOXY 0.1.0 is published for Gumroad
distribution on that basis. This report does not claim a public signature,
SmartScreen reputation, cleared portrait rights, or completion of the untested
checks.

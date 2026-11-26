# Final release report

This is the closure record for the XELOXY 0.1.0 Gumroad release. It states the
exact source state, build evidence, artifact hashes, installed-build evidence,
accepted distribution disclosures and the checks that were not exercised.

## The release

| | |
| --- | --- |
| Product | XELOXY |
| Version | 0.1.0 |
| Publisher | Symcora |
| Windows identity | `com.xeloxy.desktop` |
| Repository | `E:\Xeloxy Agent APP` |
| Branch | `wip/phase0-2026-11-07` |
| Commit at release build | `5e09539bffac4aeb3653e29799047833e713e94a` |
| Release source diff SHA-256 | `0b58711d5777f4c12650692de1660b578c65e8747430bb8206a8ddc829631a41` |
| Application release folder | `E:\XELOXY-Rust\release\0.1.0` |
| Customer setup | `E:\XELOXY-Rust\release\XELOXY-Setup-0.1.0-x64.exe` |
| Distribution | Gumroad product `58qyfyoDxE0RXPGeQQoGaA==` |
| Landing page | `https://nerdalpha.gumroad.com/l/xeloxy-agent-app` |
| Publication status | Published as XELOXY at $0 |

The release binaries include reviewed working-tree source changes that have not
been committed. No commit or push was made automatically.

## Artifacts

### Application payload

| File | Size | SHA-256 |
| --- | ---: | --- |
| `xeloxy.exe` | 27,346,944 | `b829d4fffb8f624f893fd513da45a5353c8e85dbadba8ba560d9cca705595d61` |
| `xeloxy-desktop.exe` | 34,070,528 | `626351f915733def7a15f79d2c4bb834adcab05432a20ba781c62d4eb3f7aa2e` |
| `xeloxy-installer.exe` | 1,150,464 | `70d2980d28b77c4a6dadcddf25388c3e450fcb37b921fdaaa220bae42d8cbe4b` |
| `engine/opencode2.exe` | 212,567,080 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |

All four hashes were recomputed from the release folder and match
`checksums.txt`. The engine is the Windows x64 build from
`@opencode/cli-windows-x64@2.0.26`, version 2.0.26.

### Customer setup

| File | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.0-x64.exe` | 95,241,129 | `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722` |
| `XELOXY-Setup-0.1.0-x64.exe.sha256` | 93 | checksum sidecar for the setup |

The sidecar contains the setup's exact SHA-256 and filename. The setup is the
complete per-user installer; it contains all four application payload files
and does not fetch the application after a licence check.

## Published Gumroad artifacts

Gumroad product `58qyfyoDxE0RXPGeQQoGaA==` is published as XELOXY at $0 on
`https://nerdalpha.gumroad.com/l/xeloxy-agent-app`. The setup and sidecar are
attached to the same rich-content page, titled **Installation and release
notes**. The page has no `licenseKey` node and no visible licence-key prompt.

The seller read-back confirmed both filenames, their sizes and their file IDs.
The attach request included an explicit description for each file; the
current seller read-back does not expose those description fields, so they are
not claimed as independently read back. The live landing page does show the
two files as EXE and SHA256, the unsigned/SmartScreen wording and the
avatar-rights disclosure.

Both files were then downloaded from Gumroad's signed seller URLs. The remote
setup was 95,241,129 bytes and its SHA-256 was
`1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722`, exactly
matching the local setup. The remote sidecar was 93 bytes and contained:

```text
1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722  XELOXY-Setup-0.1.0-x64.exe
```

This verifies the bytes served by Gumroad. It is not a live customer purchase
or a customer-library download; that remains untested.

## Gates on the release source

| Gate | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | 1,126 passed, 0 failed, 2 ignored |
| `cargo build --release --workspace` | clean |
| `cargo audit` | zero vulnerabilities; eight accepted warnings |
| `python tools/security/make-sbom.py --check` | 900 packages, 34 direct dependencies; files match the lock file |
| Secret scan | `SECRET_SCAN_CLEAN rules=12` |
| Release payload checksums | all four verified |
| Final setup checksum | verified and recorded in the sidecar |

The local audit's eight accepted warnings were already accepted and unchanged:
seven unmaintained crates and one unsound crate that cannot be reached past
the pinned version of its parent.

## What the release added and fixed

The final release work implemented workspace registration as an authoritative
lifecycle rather than a UI-only list:

- `/api/settings/workspaces` is authoritative; `/api/workspaces` remains a
  compatibility delegate.
- Registration, rename and removal persist a stable UUID, display name and
  canonical folder path.
- The frontend uses the named endpoint and updates the rail and file tree
  after a lifecycle change.
- The one-time workspace migration backs up `tasks.redb` while the database is
  closed, then changes the store. This avoids the Windows sharing violation
  caused by copying an open Redb file.
- Regression tests cover the Windows lifecycle and migration-backup paths.

## Installed-build verification

### NSIS setup

The final setup was installed silently into a fresh isolated directory with a
separate profile. The install exited successfully. All four deployed files
had the exact payload hashes above; the profile pointer named the isolated
profile; the registry held `XELOXY / 0.1.0 / Symcora`; and the Start Menu
shortcut was present.

### Workspace lifecycle

The installed desktop application passed 18 of 18 workspace checks: register,
stable ID, canonical path, persistence, rail entry, file tree, UI rename, UI
remove, session binding and history, with no uncaught JavaScript exception.

### Real installed chat

The installed WebView sent exactly one successful smoke request through the
explicit Rig route with `nvidia-nim/nemotron-3.5-lightning`. The engine replied
`SMOKE OK` in 922 ms. The response reported `engine: rig`, no fallback,
`transport: nvidia-nim`, and the expected model. The session API showed two
persisted messages with one assistant reply, and the closed `tasks.redb`
contained the conversation title, prompt, reply and session ID.

An earlier OpenCode automatic-routing request hit a Gemini free-tier quota
error and persisted no assistant reply. It is retained as a failed attempt and
is not counted as a pass.

### Shutdown and migration

A normal window close stopped the desktop application and its OpenCode sidecar,
closed CDP, and left no `os error 33`, panic or failed shutdown in the logs.
The migration reproduction copied the closed pre-migration `tasks.redb` to
`E:\XELOXY-Rust\profile-migration-repro\config\backups\tasks-1795520300622.redb`
with SHA-256
`aa29f1a577362dc64f46cc7db07b8ffd30ee2a68570e59e3198f10b51f0bd09a`.
It then set `workspaces_migrated=true`. The ordinary launch exposed no port
9222 and logged no shutdown error. The temporary reproduction profile and
logs were removed after the hash evidence was recorded.

## Signing and asset disclosure

The setup and all three XELOXY executables are `NotSigned`. The bundled
OpenCode engine retains its upstream Anomaly Innovations Authenticode
signature. The unsigned state is accepted for this Gumroad release. The
customer notice explains **Unknown publisher** separately from SmartScreen
and tells the customer to verify the SHA-256 before proceeding.

The original avatar portrait is included unchanged. Its redistribution rights
are not verified or cleared by the application licence, the dependency
licences, the SBOM or the notices. The Gumroad release notes disclose this;
no clearance is claimed.

## Local release cleanup

The final isolated test installation was uninstalled silently with exit code
0. The HKCU uninstall entry and both Start Menu shortcuts were then confirmed
absent. The disposable installer, profile, workspace and migration test
folders, their logs, generated staging copies and scratch downloads were
removed. The `XELOXY/profile/local-password` credential was deleted only after
all profile vault indexes showed it belonged to disposable QA profiles;
`XELOXY/provider/NVIDIA_API_KEY` and the `XELOXY/mcp/*` entries were preserved.
The release artifacts, backups, secrets, real profiles and source evidence
were left in place.

The GitHub credentials were validated only in memory after whitespace and
line-ending normalization. Both candidates authenticated as `sajjad-rabby`;
the private `sajjad-rabby/xeloxy-agent-app` repository returned as private
with push permission. No credential was printed, committed or pushed.

## Not tested

- A live customer purchase and download through Gumroad.
- A clean Windows machine with no WebView2 runtime.
- A dependency download failure or an offline install.
- An installation path with spaces or on another drive.
- A genuinely non-administrator account.
- Physical webcam and microphone hardware.
- Arc A380 hardware validation.
- A live Kiri container test.
- Live Slack authentication.

## Accepted limitations

- The OpenCode engine path can hit the free usage limit of OpenCode Zen and
  answer with `AI.Error.QuotaExceeded`. The Rig path uses the provider key
  directly and is not affected.
- The local API has no separate authentication. It listens on loopback, checks
  the host and origin exactly, and sits behind the profile lock. The reasoning
  is in `docs/FINAL_SECURITY_AUDIT.md`.
- The two engine paths do not share the same tool set. The approval gate sits
  inside the tool-running path, so the first tool call asks.

## Gate decision

The engineering gates are green, the final customer setup is verified, the
installed application is working, the Gumroad publication and its two files
were read back and independently downloaded, and the unsigned-warning and
avatar-rights disclosures are accurate. XELOXY 0.1.0 is published for Gumroad
distribution on that basis. This report does not claim a public signature,
SmartScreen reputation, cleared portrait rights, or completion of the untested
checks.

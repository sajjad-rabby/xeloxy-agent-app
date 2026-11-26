# Final installer test report

This is the evidence for the NSIS customer setup published with XELOXY 0.1.0.
It records the exact build, what was run, and what was not tested.

## The build under test

| | |
| --- | --- |
| Commit at release build | `5e09539bffac4aeb3653e29799047833e713e94a` |
| Branch | `wip/phase0-2026-11-07` |
| Setup | `XELOXY-Setup-0.1.0-x64.exe` |
| Setup size | 95,241,129 bytes |
| Setup SHA-256 | `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722` |
| Sidecar | `XELOXY-Setup-0.1.0-x64.exe.sha256` |
| Engine | OpenCode V2 2.0.26, Windows x64 |
| Engine SHA-256 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |

The application payload is the four verified files in
`E:\XELOXY-Rust\release\0.1.0`. The NSIS build verifies every payload hash
against `checksums.txt` before packing. The setup and all three XELOXY
executables are `NotSigned`; the bundled OpenCode engine retains its upstream
Anomaly Innovations Authenticode signature.

## Tested

### Fresh install of the final setup

The final setup was run silently into a new isolated directory with a separate
profile. It exited with code 0. The install produced:

- all four payload files with the exact SHA-256 values in `checksums.txt`;
- the correct `profile-path.txt` pointer;
- `install-manifest.json` for version 0.1.0;
- the registry identity `XELOXY / 0.1.0 / Symcora`;
- the Start Menu shortcut.

The profile and program directories were fresh, so the result was not carried
over from an earlier install.

### Installed workspace lifecycle

The installed desktop application passed 18 of 18 checks through the real
WebView. The evidence covers:

- registration through `/api/settings/workspaces`;
- stable workspace ID and canonical folder path;
- persistence in the named settings registry;
- the workspace in the canonical session registry and installed sidebar rail;
- the read-only file tree for the registered folder;
- rename through the sidebar and persistence of the new name;
- removal through the sidebar and removal from the named registry;
- loss of file-tree authorization after removal;
- preservation of the bound conversation;
- no uncaught JavaScript exception.

### Installed first launch and engine readiness

The installed build restored two provider credentials and reached
`model_ready` with the bundled OpenCode 2.0.26 binary. The app used the engine
from the isolated installation rather than an engine on `PATH`.

### Real installed chat

A chat was sent through the installed WebView using the explicit Rig route and
`nvidia-nim/nemotron-3.5-lightning`. The engine replied `SMOKE OK` in 922 ms.
The response reported `engine: rig`, no fallback and `transport: nvidia-nim`.
The session API showed two persisted messages with one assistant reply, and
the closed `tasks.redb` contained the title, prompt, reply and session ID.

An earlier OpenCode automatic-routing request hit a Gemini free-tier quota
error and persisted no assistant reply. It is recorded as a failed attempt and
is not counted as a pass.

### Shutdown

A normal Windows close event stopped the desktop application and its OpenCode
sidecar. CDP closed, no application or engine process remained, and the logs
contained no `os error 33`, panic or failed shutdown.

### Migration backup and ordinary launch

The closed pre-migration `tasks.redb` was copied into a fresh isolated profile
with `workspaces_migrated=false`. The launch backed up the file before changing
it. The backup was:

| | |
| --- | --- |
| Path | `E:\XELOXY-Rust\profile-migration-repro\config\backups\tasks-1795520300622.redb` (temporary; removed after verification) |
| Size | 1,589,248 bytes |
| SHA-256 | `aa29f1a577362dc64f46cc7db07b8ffd30ee2a68570e59e3198f10b51f0bd09a` |

The backup contains the `Smoke test` transcript and `SMOKE OK`. The launch
then set `workspaces_migrated=true`, exposed no port 9222, and logged no
shutdown error.

### Cleanup after evidence was recorded

The final isolated installation was uninstalled silently with exit code 0.
The HKCU uninstall entry and both Start Menu shortcuts were confirmed absent,
and the disposable program folder was removed. The temporary profiles,
workspace proof, migration reproduction, logs, generated staging copies and
scratch downloads were also removed. The QA-only
`XELOXY/profile/local-password` credential was deleted only after every
profile vault index showed that it belonged to disposable QA state; the
provider and MCP credentials were preserved.

The final setup itself remains in `E:\XELOXY-Rust\release` with its sidecar.
The published copy was downloaded from Gumroad after this test and matched
the setup's size and SHA-256 exactly.

## Not tested

- A clean Windows machine with no WebView2 runtime. WebView2 is installed on
  this machine, so the missing-runtime path was not exercised.
- A dependency download failure or an offline install. The setup carries the
  complete payload.
- A live customer purchase and download through Gumroad.
- An installation path with spaces, or a path on another drive.
- A genuinely non-administrator account. The install ran as the current user
  and writes to HKCU and the selected folders.
- The optional Desktop shortcut.
- Physical webcam and microphone hardware.
- Arc A380 hardware validation, Kiri, and live Slack authentication.

## Accepted distribution disclosures

The setup is unsigned. Windows may show **Unknown publisher** because it has
no Authenticode publisher signature, and it may separately show **Windows
protected your PC** or SmartScreen because the downloaded file has no trusted
signature or established reputation. The customer notice directs the customer
to verify the SHA-256 before choosing **More info → Run anyway**. No public
signature or SmartScreen reputation is claimed.

The original avatar portrait is included unchanged. Its redistribution rights
are not verified or cleared by the application licence, the dependency
licences, the SBOM or the notices. The Gumroad release notes disclose this;
no clearance is claimed.

## Where the evidence lives

The release folder `E:\XELOXY-Rust\release\0.1.0` holds `checksums.txt` and
`RELEASE.md`. The customer setup and its checksum sidecar are in
`E:\XELOXY-Rust\release`. The gate results are in
`docs/FINAL_RELEASE_REPORT.md` and `docs/BUILD_STATUS.md`.

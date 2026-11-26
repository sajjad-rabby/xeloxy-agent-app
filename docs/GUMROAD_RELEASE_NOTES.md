# XELOXY 0.1.0 — Gumroad release notes

## What you are downloading

XELOXY 0.1.0 is a local-first AI agent desktop application for Windows x64. The setup is a complete, per-user installer. It contains the XELOXY desktop application and the bundled OpenCode V2 2.0.26 engine; it does not download the application after a licence check.

The installer does not ask for a licence key. Access to these downloads is gated by the Gumroad purchase and library.

## Files

| File | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.0-x64.exe` | 95,241,129 bytes | `1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722` |
| `XELOXY-Setup-0.1.0-x64.exe.sha256` | 93 bytes | checksum sidecar for the setup |

The `.sha256` file contains:

```text
1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722  XELOXY-Setup-0.1.0-x64.exe
```

Verify the setup before running it. In PowerShell:

```powershell
Get-FileHash .\XELOXY-Setup-0.1.0-x64.exe -Algorithm SHA256
```

The result must match the value above and the sidecar. Stop if it does not.

## Important: this installer is unsigned

The XELOXY setup and XELOXY executables have no Authenticode signature. Windows may therefore show two different messages:

- **Unknown publisher** means the file has no trusted publisher signature.
- **Windows protected your PC** or a SmartScreen message means the downloaded file has no trusted signature or established Windows reputation.

If the SHA-256 matches, you may choose **More info → Run anyway**. If the hash does not match, do not run the file. XELOXY does not claim a public code-signing certificate, SmartScreen reputation, Microsoft Store distribution, or a warning-free first download.

## Requirements

- Windows x64.
- A compatible Microsoft Edge WebView2 Runtime.
- No administrator rights: the setup is per user.
- No GitHub account, repository access, or GitHub token.
- No Python, Rust, Git, Docker, or Ollama installation by the setup.

Provider credentials are entered in XELOXY and stored in the Windows Credential Manager. Conversations, settings, skills and other profile data stay in the separate profile folder chosen during installation; uninstalling the program does not remove that data unless you explicitly request removal.

## Install

1. Download the setup and its `.sha256` sidecar from your Gumroad library.
2. Verify the setup's SHA-256.
3. Run `XELOXY-Setup-0.1.0-x64.exe`.
4. Choose the program folder and the separate profile folder.
5. Start XELOXY and connect the provider you want to use.

The setup installs the application and bundled engine, adds an Installed Apps entry, and can add Start Menu and optional Desktop shortcuts. It does not install a background service, scheduled task or startup entry.

## Verified release evidence

- Formatting, Clippy with `-D warnings`, the full workspace suite, the release build, the local dependency audit, the SBOM freshness check and the secret scan passed.
- The workspace suite result was 1,126 passed, 0 failed and 2 ignored.
- A fresh isolated installation of the final setup deployed all four payload files with the exact recorded SHA-256 values, the correct profile pointer, Windows identity `XELOXY / 0.1.0 / Symcora`, and the Start Menu shortcut.
- Installed-workspace QA passed 18 of 18 checks: registration, stable ID, canonical path, persistence, rail and file-tree access, UI rename/remove, session binding/history, and no uncaught JavaScript exception.
- An installed WebView chat returned `SMOKE OK` in 922 ms through the NVIDIA-backed Rig engine; the API and the closed `tasks.redb` both showed the persisted user message and assistant reply.
- A normal window close stopped the desktop application and its OpenCode sidecar. The migration reproduction made a closed-store backup before changing the store, set `workspaces_migrated=true`, and left the CDP port 9222 closed on an ordinary launch.

An earlier OpenCode automatic-routing request hit a Gemini free-tier quota error and was not counted as a successful chat test.

## Asset-rights disclosure

The original XELOXY avatar portrait is included unchanged. Its redistribution rights are not verified or cleared by this release, and no software licence or third-party notice grants those rights. This notice is a disclosure, not a rights clearance.

## Not exercised in release QA

A live customer purchase/download, a clean Windows machine without WebView2, physical webcam and microphone hardware, Arc A380 hardware, Kiri, and live Slack authentication were not exercised. They are recorded as not tested rather than passed.

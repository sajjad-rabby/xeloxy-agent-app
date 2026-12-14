# Distribution

This records how XELOXY is delivered, and the disclosures that travel with the
release.

## The channel

GitHub Releases is the delivery channel. The setup and its checksum sidecar
are attached to the `v0.1.1` release of
[`sajjad-rabby/xeloxy-agent-app`](https://github.com/sajjad-rabby/xeloxy-agent-app/releases),
and the release notes are the installation instructions.

The source repository is public and open source under the MIT licence, so the
source and the binaries are published from the same place. There is no
storefront, no account and no purchase step. The release notes and the
release page both carry the checksum and the unsigned-installer warning.

The setup is a complete installer. It contains the application, the engine and
the runtime files. It is not a small bootstrapper that downloads the
application after a licence check, and it is not described as one. The wizard
does not ask for a licence key.

The person receives two files:

| File | Purpose |
| --- | --- |
| `XELOXY-Setup-0.1.1-x64.exe` | Complete Windows x64 setup |
| `XELOXY-Setup-0.1.1-x64.exe.sha256` | Checksum sidecar for the setup |

Both files are attached to the same GitHub release. The release page shows
them as EXE and SHA256, and its **Installation and release notes** section
contains the checksum and installation guidance.

## What the person needs

- Windows x64 with a compatible WebView2 runtime.
- No administrator rights. The install is per user.
- No GitHub account, no GitHub token and no repository access.
- No developer tools. Ollama, Python, Git, Docker and Rust are not installed
  by the setup.

## Identity

The product is XELOXY 0.1.1, published by Symcora. The AppUserModelID is
`com.xeloxy.desktop`. The setup writes an Installed Apps entry, a Start Menu
group and an optional Desktop shortcut. Uninstall removes the program and
keeps the user data.

## Unsigned-installer disclosure

The setup and all three XELOXY executables are unsigned. This is the accepted
distribution state for this release, not a code-signing claim and not a
release blocker.

Windows may show two separate warnings:

- **Unknown publisher** means the file has no Authenticode publisher
  signature.
- **Windows protected your PC** or SmartScreen means the downloaded file has
  no trusted signature or established Windows reputation.

The setup's notice and the release notes tell the person to compare the
setup's SHA-256 with the separate `.sha256` download before choosing
**More info → Run anyway**. If the hashes differ, they are told not to
continue. No publicly trusted certificate, SmartScreen reputation, Store
distribution or warning-free first download is claimed.

## Avatar-rights disclosure

The original portrait remains unchanged and is included in the release. Its
redistribution rights are not verified or cleared by the application licence,
the dependency licences, the SBOM or the third-party notices. The release
notes disclose this and make no clearance claim. A written statement from the
rights holder remains outstanding.

## User-dependent items

A clean Windows machine, a WebView2 missing-runtime test, camera and
microphone hardware, Arc A380 validation, Slack live authentication and a Kiri
container test all need the person or a different machine. They are recorded
as not tested, not as passed.

## What is not claimed

This release does not claim a publicly trusted signature, SmartScreen
reputation, a warning-free first download, or cleared avatar rights. The
engineering gates are green, the final setup is verified, and the release is
published on GitHub Releases with the disclosures above. The takeover controls
have not been driven against a running Windows application; that is recorded in
[`RELEASE_STATUS.md`](RELEASE_STATUS.md) as not exercised, not as passed.

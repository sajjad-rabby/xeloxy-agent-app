# Commercial distribution

This records how XELOXY 0.1.0 is sold and delivered, and the disclosures that
travel with the release.

## The channel

Gumroad is the storefront and the delivery channel. XELOXY 0.1.0 is published
there as a $0 product at
`https://nerdalpha.gumroad.com/l/xeloxy-agent-app`. The customer buys the
product there and downloads the setup from their Gumroad library. The product
id is recorded in `docs/GUMROAD_LICENSE_INTEGRATION.md`.

The setup is a complete installer. It contains the application, the engine and
the runtime files. It is not a small bootstrapper that downloads the
application after a licence check, and it is not described as one. Gumroad
gates the download, so the wizard does not ask for a licence key. The owner
approved that decision.

The customer receives two files:

| File | Purpose |
| --- | --- |
| `XELOXY-Setup-0.1.0-x64.exe` | Complete Windows x64 setup |
| `XELOXY-Setup-0.1.0-x64.exe.sha256` | Checksum sidecar for the setup |

Both files are attached to the same published Gumroad product. The live page
shows them as EXE and SHA256, and its **Installation and release notes**
section contains the checksum and installation guidance. The published setup
was downloaded again from Gumroad's signed seller URL and matched the local
file's 95,241,129-byte size and SHA-256 exactly. The published sidecar was 93
bytes and contained the exact expected hash and setup filename. No live
customer purchase or customer-library download was performed.

## What the customer needs

- Windows x64 with a compatible WebView2 runtime.
- No administrator rights. The install is per user.
- No GitHub account, no GitHub token and no repository access.
- No developer tools. Ollama, Python, Git, Docker and Rust are not installed
  by the setup.

## Identity

The product is XELOXY 0.1.0, published by Symcora. The AppUserModelID is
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

The setup's notice and the Gumroad release notes tell the customer to compare
the setup's SHA-256 with the separate `.sha256` download before choosing
**More info → Run anyway**. If the hashes differ, the customer is told not to
continue. No publicly trusted certificate, SmartScreen reputation, Store
distribution or warning-free first download is claimed.

## Avatar-rights disclosure

The original portrait remains unchanged and is included in the release. Its
redistribution rights are not verified or cleared by the application licence,
the dependency licences, the SBOM or the third-party notices. The Gumroad
release notes disclose this and make no clearance claim. A written statement
from the rights holder remains outstanding.

## User-dependent items

A live customer purchase and download, a clean Windows machine, a WebView2
missing-runtime test, camera and microphone hardware, Arc A380 validation,
Slack live authentication and a Kiri container test all need the person or a
different machine. They are recorded as not tested, not as passed.

## What is not claimed

This release does not claim a publicly trusted signature, SmartScreen
reputation, a warning-free first download, a protected public binary URL, or
cleared avatar rights. The engineering gates are green, the final setup is
verified, the published files were downloaded and hash-checked, and the release
is published for Gumroad distribution with the disclosures above.

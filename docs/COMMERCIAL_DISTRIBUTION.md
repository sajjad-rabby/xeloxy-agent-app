# Commercial distribution

This records how XELOXY is sold and delivered, and the limits that remain
before it can be called commercially ready.

## The channel

Gumroad is the storefront and the delivery channel. The customer buys the
product there and downloads the setup from their Gumroad library. The product
id is recorded in `docs/GUMROAD_LICENSE_INTEGRATION.md`.

The setup is a complete installer. It contains the application, the engine and
the runtime files. It is not a small bootstrapper that downloads the
application after a licence check, and it is not described as one. Gumroad
already gates the download, so the wizard does not ask for a licence key. The
owner approved that decision.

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

## Open blockers

Two blockers prevent a commercial release:

- **Code signing.** The setup is unsigned. There is no free way to remove the
  SmartScreen warning for a Gumroad download while the source is private.
  The options and the reasons are in `docs/WINDOWS_CODE_SIGNING_OPTIONS.md`.
  No SmartScreen reputation or Store signing is claimed.
- **Avatar portrait rights.** The redistribution rights for the original
  portrait are unverified. The asset is unchanged and must not ship publicly
  until the rights are confirmed. See `docs/AVATAR_ASSET_RIGHTS.md`.

## User-dependent items

A live customer purchase and download, a clean Windows machine, a WebView2
missing-runtime test, camera and microphone hardware, Arc A380 validation,
Slack live authentication and a Kiri container test all need the person or a
different machine. They are recorded as not tested or blocked, not as passed.

## What is not claimed

This release does not claim commercial readiness, a publicly trusted
signature, a warning-free first download, a protected public binary URL, or
cleared avatar rights. The engineering gates are green and the installed
application works, but the two blockers above remain open.

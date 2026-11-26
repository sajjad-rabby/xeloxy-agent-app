# Licence note

This note separates four things that are often confused: the licences of the
software XELOXY depends on, the licences of the assets it carries, the
permissions needed to redistribute the product commercially, and the rights
that are still unresolved. It does not grant any right that is not already
held.

## Third-party software

The Rust dependency graph is recorded in `docs/sbom.cdx.json` and
`docs/THIRD_PARTY_NOTICES.md`. The bill of materials was generated from
`cargo metadata --locked` on the release source state and holds 900 packages
with 34 direct dependencies. The notices group those packages by licence.
The largest groups are MIT or Apache-2.0, MIT, Apache-2.0, and Apache-2.0 or
MIT. Smaller groups include Unicode-3.0, BSD-3-Clause, Zlib, ISC, MPL-2.0,
Unlicense and a few others. Each package keeps the licence its authors gave
it. Nothing in this note changes those terms.

The notices are regenerated whenever the lock file changes, and a check mode
says whether the files still match the lock file. The check was clean for the
release source state after `cookie` moved from 0.18.2 to 0.18.3.

The frontend assets are vendored or embedded. They are reviewed separately
from the Rust graph and are not covered by the generated notices.

## The engine that ships with the release

The release carries the Windows x64 build of OpenCode V2 2.0.26 from the npm
package `@opencode/cli-windows-x64@2.0.26`. It is a separate program with its
own licence terms. Those terms govern the engine, not XELOXY. The engine is
shipped as a verified binary with a recorded SHA-256, and the installer names
it in the profile configuration. No OpenCode V1 build and no sidecar from
another application are shipped.

The bundled engine retains its upstream Anomaly Innovations Authenticode
signature. The XELOXY setup and XELOXY executables do not carry that or any
other publisher signature.

## WebView2

The application uses the Microsoft WebView2 Runtime already present on the
machine. The runtime is not bundled in this release. Its own licence and
redistribution terms apply to it, and they are not granted by this note.

## Assets

The nano-cube avatar renderer and the original portrait are part of the
application. The renderer is code and is kept as it is. The portrait is an
asset with its own rights question, which is recorded in
`docs/AVATAR_ASSET_RIGHTS.md`. The portrait must not be removed or replaced
to make that question go away.

The approved visual baselines in `docs/visual/v2e-type` are development
evidence. They are not shipped as product assets and are not used to hide a
difference in the application.

## Commercial redistribution

The product is distributed through Gumroad. The customer receives the
complete setup and a SHA-256 checksum sidecar; Gumroad's purchase and library
gate the download. The private GitHub repository is for source control only.
The developer's GitHub token is never placed in the installer, the
application or a customer configuration, and customers do not need repository
access to install XELOXY.

Code signing is not a release blocker for this Gumroad distribution. The
unsigned setup and its **Unknown publisher** and SmartScreen disclosures are
described in `docs/WINDOWS_CODE_SIGNING_OPTIONS.md` and in the customer
notice. No public signature or SmartScreen reputation is claimed.

## Unresolved rights

- The avatar portrait redistribution rights are unresolved. The portrait stays
  unchanged and the Gumroad release notes disclose the unresolved position.
- The licence of the original portrait is not the same as the licence of the
  application, and one does not grant the other.
- The historical NVIDIA-shaped fixture in the Git history is a separate
  decision. Removing it rewrites history and needs the person's approval.
- No claim is made that the dependency licences grant a right to redistribute
  the portrait or any other asset.

## What is not claimed

This note does not claim that the installer is signed, that SmartScreen
reputation exists, that a public binary URL is protected, or that any
unresolved right has been cleared. The release status and the disclosures are
in `docs/RELEASE_STATUS.md`, `docs/FINAL_RELEASE_REPORT.md` and
`docs/GUMROAD_RELEASE_NOTES.md`.

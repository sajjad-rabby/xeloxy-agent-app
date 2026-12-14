# Windows code signing options

This records what was investigated for the professional installer, what each
option actually does, and why the release ships unsigned. It is written from
the Microsoft guidance and the published terms of the signing programs, not
from an assumption that a free certificate exists.

## What Windows checks

Windows marks a file downloaded from the internet with the Mark of the Web and
checks two things when it runs: whether the file has a valid Authenticode
signature from a trusted certificate authority, and whether that publisher or
that exact file has built up reputation with SmartScreen.

Those checks produce distinct messages:

- **Unknown publisher** means there is no Authenticode publisher signature
  that identifies a trusted signer.
- **Windows protected your PC** or a SmartScreen message means the downloaded
  file has no trusted signature or established Windows reputation.

A file with no signature starts with no reputation and can receive the
SmartScreen screen. A self-signed file is treated the same way for public
users because the certificate is not trusted by Windows.

A signature alone does not remove every warning. A newly signed file can
still warn until reputation builds. Reputation carries between releases only
when the same publisher identity is used. Extended Validation certificates
stopped giving an instant SmartScreen bypass in 2024, so paying the EV premium
for that reason is no longer justified.

## The options

| Option | Cost | Result | Fits this project |
| --- | --- | --- | --- |
| Microsoft Store, MSIX | Free for individual developers since September 2025 | Store re-signs the package, no SmartScreen warning | Only if the app is submitted to and distributed by the Store |
| SignPath Foundation | Free | OV-level signing, publisher shown as SignPath Foundation | **Yes.** The repository is public and the licence is MIT, which are the two conditions it asks for. Applying is the next step, not an assumption |
| Azure Artifact Signing | About $9.99 per month | Own publisher name, reputation builds over time | No. Paid, and individuals are limited to the USA and Canada |
| Traditional OV certificate | $150 to $300 per year | Own publisher name, reputation builds over time | No. Paid, and the private key now has to live on an HSM or token |
| EV certificate | $400 or more per year | No SmartScreen advantage over OV any more | No. Paid with no benefit for this problem |
| Self-signed certificate | Free | Still blocked for public users unless they manually trust the certificate | No. Testing only |
| No signature | Free | Unknown publisher and/or SmartScreen warning | This is the accepted state for the current release |

## The honest conclusion

There is no completely free way to distribute a Windows installer with no
SmartScreen warning other than the Microsoft Store, because the Store signs
the package with its own certificate. That route means Store submission and
review, and it does not fit this release.

SignPath Foundation is free and removes the warning once reputation builds.
It requires a public repository and an OSI-approved open-source licence, and
the repository now satisfies both: it is public and the licence is MIT. It
still has to be applied for, and it still takes time to build reputation, so
the current release ships unsigned.

A self-signed certificate was considered and rejected. It would let local
testing use a signed binary, but it would not help a customer and could be
mistaken for a publicly trusted signature. No self-signed certificate is
presented as trusted anywhere in this project.

## What the installer does about it

The installer is a professional per-user application. A per-user install
writes to the user's own folders and the HKCU registry, so it does not ask
for administrator rights. It cannot, however, remove the trust and
reputation checks on the downloaded setup itself.

The setup's notice and the release notes therefore tell the person plainly
that:

1. **Unknown publisher** means the file is not Authenticode-signed.
2. **Windows protected your PC** or SmartScreen means the file has no trusted
   signature or established reputation.
3. The setup's SHA-256 must match the separate `.sha256` download before the
   customer chooses **More info → Run anyway**.
4. A hash mismatch means the customer must not continue.

Hiding either warning would be worse than explaining it.

## The signing-ready procedure

When a publicly trusted certificate becomes available, the build should:

1. Sign `xeloxy.exe`, `xeloxy-desktop.exe` and the engine before packaging, so
   every executable that runs carries the same publisher identity.
2. Sign the final setup executable after NSIS has built it.
3. Use a timestamping service so the signature survives certificate expiry.
4. Keep the same publisher identity for every release so reputation carries
   over.
5. Verify with `Get-AuthenticodeSignature` that the status is `Valid` before
   publishing.

If the project is submitted to the Microsoft Store, an MSIX package is the
first option to build. SignPath Foundation is the first free option to apply
for. Neither is done in this release.

## What is not claimed

This release does not claim a publicly trusted signature, an established
SmartScreen reputation, Store distribution, or a warning-free first download.
The setup and all three XELOXY executables were checked and are `NotSigned`.
The bundled OpenCode engine retains its upstream Anomaly Innovations
Authenticode signature.

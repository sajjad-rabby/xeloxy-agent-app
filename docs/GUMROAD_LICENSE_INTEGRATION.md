# Gumroad licence integration

This records how Gumroad fits into XELOXY distribution, what was built, and
what was deliberately left out. The decision to leave the licence prompt out
of the setup wizard was approved by the product owner.

## The product

| | |
| --- | --- |
| Platform | Gumroad |
| Product id | `58qyfyoDxE0RXPGeQQoGaA==` |
| Display name | XELOXY |
| Status | Published at $0 |
| Landing page | `https://nerdalpha.gumroad.com/l/xeloxy-agent-app` |
| Verification endpoint | `https://api.gumroad.com/v2/licenses/verify` |
| Use count | `increment_uses_count=false` for routine checks |
| Price | $0 |

The product id is a public identifier, not a credential. No Gumroad seller
credentials are stored in the repository, the installer or the application.

## The chosen architecture

Gumroad is the storefront and the delivery channel. A customer buys the
product on Gumroad and receives the setup executable and checksum sidecar
from their Gumroad library. Only purchasers can download them, so the
download itself is the access control.

The setup is therefore a **complete installer**, not a small bootstrapper. It
contains the application, the engine and the runtime files it needs. It does
not download the application payload after a licence check, and it is not
described as doing so. Claiming otherwise would be false.

Because Gumroad has already verified the purchase before the files are
delivered, the setup wizard does not ask for a licence key. Adding a second
gate would ask the customer to type something they have already proved, and
it would need a network connection at install time for no benefit.

## The published files

| File | Purpose |
| --- | --- |
| `XELOXY-Setup-0.1.0-x64.exe` | Complete Windows x64 setup |
| `XELOXY-Setup-0.1.0-x64.exe.sha256` | Checksum sidecar for the setup |

The setup SHA-256 is
`1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722`.
The sidecar contains that value and the setup filename. The customer notes
tell the customer to verify the hash before proceeding through either Windows
warning.

Both files are attached to the same published product. After publication, the
files were downloaded from Gumroad's signed seller URLs. The remote setup was
95,241,129 bytes and matched the recorded SHA-256 exactly. The remote sidecar
was 93 bytes and contained:

```text
1eddcf35ddb888ae521914c94e445cb8d656c03a6863ca6e6471c4e45796d722  XELOXY-Setup-0.1.0-x64.exe
```

The live page shows two files as EXE and SHA256, the unsigned/SmartScreen
wording and the avatar-rights disclosure. No licence-key prompt is visible.
This verifies the published bytes; it is not a live customer purchase or a
customer-library download.

## The verification helper

A small Rust binary, `gumroad-check`, is built from
`crates/xeloxy-installer/src/bin/gumroad-check.rs`. It is a developer and
release tool, not part of the customer setup. It:

- reads the licence key from standard input, so the key never appears in a
  process list, a command line, a log or a shell history;
- posts the product id, the key and `increment_uses_count=false` to Gumroad's
  official verification endpoint;
- refuses a response that is not successful, that has no purchase, or whose
  purchase is refunded or disputed;
- refuses a subscription whose status is not active;
- exits zero for a valid licence, one for an invalid one and two for a
  service or network error;
- prints only a status line, never the key or the API response.

Five tests cover the decision logic: a valid purchase, a refund, a dispute, a
cancelled subscription and a failed response. The helper is not called by the
setup wizard in this release.

## What was investigated and not assumed

Gumroad's licence verification endpoint confirms whether a key is valid. It
does not return a protected download URL for the product file. No undocumented
endpoint is used, and no claim is made that a successful verification can
fetch the application payload. If a supported protected download flow is
introduced later, it must be documented and tested before it is used.

## If a licence prompt is wanted later

The helper is ready to be called from a custom NSIS page. That change would
need:

1. a custom page that collects the key into a hidden field;
2. a call that pipes the key to `gumroad-check` on standard input;
3. a clear error path when Gumroad is unreachable, with a retry;
4. a decision about offline installs, which would have to be blocked or
   explicitly allowed;
5. a live test with a real key and with refunded, disputed and invalid keys.

None of that is in this release, because the owner approved the simpler
Gumroad-delivered flow.

## What is not claimed

This release does not claim an online bootstrapper, a protected public binary
URL, or a licence check inside the installer. Customers do not need GitHub
access or a GitHub token. The developer's token is used only for private
source control and is never placed in the installer or the application.

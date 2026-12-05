# Contributing to XELOXY

XELOXY is a Rust-first agent workbench for Windows: a local HTTP server, a
WebView2 desktop shell, two agent engines, a credential vault, a permission
model and a holographic avatar. Most of the work is Rust; the browser
interface is a small module tree under `crates/xeloxy-ui/src/assets/`.

This repository is private. It is the source of truth for the product, the
installer and the release artifacts.

---

## Before you start

| | |
| --- | --- |
| Toolchain | `rust-toolchain.toml` pins stable MSVC. Nothing else needs installing. |
| Layout | The three trees in [`docs/DEVELOPMENT_LAYOUT.md`](docs/DEVELOPMENT_LAYOUT.md). |
| Secrets | Credentials live in the OS vault and in `E:\XELOXY-Rust\secrets`. They never enter the repository. |
| Branches | `main` is the released line. `wip/phase0-2026-11-07` is the working line. |

On this machine the toolchain is reused from `E:\Rust`:

```powershell
$env:RUSTUP_HOME = "E:\Rust\rustup"
$env:CARGO_HOME   = "E:\Rust\cargo"
$env:Path         = "E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"
```

`cargo --offline` is used wherever the dependency set allows it.

---

## The four gates

Nothing is committed until all four pass. They take a few minutes in total.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node --test tools/ui-smoke/*.test.mjs
```

| Gate | What it protects |
| --- | --- |
| `fmt` | The file is formatted the way the rest of the tree is. |
| `clippy` | No new lint. Warnings are errors. |
| `cargo test` | The whole workspace: about 1,350 tests across 21 crates. |
| `ui-smoke` | The interface itself, driven in the real WebView2 shell. |

### The interface needs the shell running

The UI smoke suite is not a unit test. It drives the **running desktop
shell** over the Chrome DevTools Protocol, because the failures this app has
actually had are quiet ones: a JavaScript error stops a module so no button
works, a renamed element id makes a render a silent no-op, and a control that
is in the markup but has no handler still looks finished in the source. None
of those show up in a Rust test.

```powershell
$env:XELOXY_HOME = "E:\Xeloxy Agent APP\.local\profiles\profile-smoke"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
$env:WEBVIEW2_USER_DATA_FOLDER = "E:\Xeloxy Agent APP\.local\cache\webview2-smoke"
& "target\release\xeloxy-desktop.exe"
```

Then, in another shell:

```powershell
$env:XELOXY_SMOKE_PASSWORD = "the local profile password"   # only if the profile has one
node tools/ui-smoke/smoke.js
```

The script prints one line per check and exits non-zero when one fails, so it
gates a commit. It needs a provider that can answer for the chat check; it
says so plainly when there is none.

---

## How the code is arranged

```text
crates/      the Rust workspace (21 crates)
plugins/     the OpenCode computer plugin (TypeScript)
installer/   the NSIS setup sources, branding and licence
packaging/   the release staging and verification scripts
tools/       the UI smoke suite, the capture tool and the audits
docs/        the documentation, the audits and the release records
research/    the written analysis of the two reference applications
```

### The rules the code follows

- **The backend owns the truth.** The interface never invents a state: the
  engine state, the provider state and the MCP state are read from the
  backend and shown as they are.
- **A capability decides, not a screen.** Every tool call is judged by a
  capability, gated by one approval rule and written to the audit log before
  the tool runs.
- **Nothing leaves the machine by default.** The local API binds to
  `127.0.0.1` and refuses a foreign `Origin`. The computer bridge uses a
  per-launch bearer token on its own channel.
- **A secret is never in the repository, a profile file, a log line or a
  plugin's output.** Keys go to the Windows Credential Manager through the
  vault, and the vault is the only thing that reads them.
- **Comments explain why, not what.** The code says what it does. A comment
  earns its place by recording a decision, a constraint or a trap.

### The browser interface

`crates/xeloxy-ui/src/assets/` is a small ES module tree:

```text
app.js               the entry point: boot and the events
modules/state.js     the store
modules/render.js    the draw
modules/actions.js   what a control does
modules/views/       one module per screen
modules/components/  the composer, the avatar panel, the menus
```

The whole interface is drawn from the store into `#root`. A control carries a
`data-a` action, and `modules/actions.js` owns what each action does. When a
new screen is added, it gets a module in `modules/views/` and a route in
`modules/render.js` — not a second draw path.

**One trap worth knowing:** an action that awaits something before it
changes the screen has to draw the screen itself. The click is drawn before
the wait, so an action that changes the view after an `await` and does not
call `render()` leaves a dead button. The account menu's **Settings** entry
was exactly that bug; the smoke check *"the settings open as a hub of cards"*
now keeps it fixed.

---

## Screenshots

The screenshots in `docs/screenshots/` are captures of the **current**
interface, taken from the release build. They are regenerated with:

```powershell
node tools/ui-capture/capture.js --port 9222 --out docs/screenshots
```

The tool needs the shell running with the debugging port open, the same way
the smoke suite does. It prints the text of every screen beside the file it
wrote, so a capture can be checked without looking at it.

---

## Releasing

A release is a folder of immutable artifacts and a setup beside it. The
order is fixed and each step refuses to run on unverified input:

```text
packaging/windows/build-release.ps1         ->  E:\XELOXY-Rust\release\<version>\
packaging/windows/verify-release-layout.ps1 ->  the release resolves and matches its checksums
installer/nsis/build.ps1                    ->  E:\XELOXY-Rust\release\XELOXY-Setup-<version>-x64.exe
packaging/windows/write-setup-checksum.ps1  ->  the .sha256 sidecar
packaging/windows/verify-installer.ps1      ->  install, upgrade, uninstall, profile survives
```

Two rules:

- **A published version is immutable.** `release/0.1.0` is published
  evidence and is never edited. A correction is a new version.
- **The setup is never overwritten.** The NSIS build refuses to write over a
  published setup, and a partial output is removed rather than left behind.

The version lives in one place: `Cargo.toml`. `installer/nsis/build.ps1`
takes `-Version` and defaults to the local `0.1.1`.

---

## Commit messages

One line, in the imperative, about the change and not the process:

```text
Give both engines the machine: native Rig tools, one identity, a real camera consent
Prove the release is exactly what was published, and pack it correctly
```

A commit that changes behaviour says what was broken and how it is known to
be fixed. The evidence — a test, a check, a capture — goes in the commit
message or in the document it changes, not in a separate channel.

---

## Before you open a pull request

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `node --test tools/ui-smoke/*.test.mjs` (with the shell running)
- [ ] No secret, no profile file, no run log and no screenshot of somebody
      else's machine in the diff
- [ ] `docs/` updated where the change makes a document wrong
- [ ] The version bumped in `Cargo.toml` when the change ships in a new
      release

## Reporting a security issue

Do not open a public issue. Read [`SECURITY.md`](SECURITY.md).

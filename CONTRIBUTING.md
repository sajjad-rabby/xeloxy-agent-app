# Contributing to XELOXY

XELOXY is a Rust-first agent workbench for Windows: a local HTTP server, a
WebView2 desktop shell, two agent engines, a credential vault, a permission
model and a holographic avatar. Most of the work is Rust; the browser
interface is a small module tree under `crates/xeloxy-ui/src/assets/`.

This repository is **public and open source** under the MIT licence. Anyone can
read, clone and fork it. Writing is granted explicitly: the maintainer adds
contributors as collaborators, and every change arrives as a pull request
through the gates described below. If you are here with write access, you are
part of the contributor team — see [Getting set up](#getting-set-up).

---

## Getting set up

You will have been added as a collaborator with write access to `main`.

1. **Clone.** The repository URL is in your invitation email.
2. **Install the toolchain.** `rust-toolchain.toml` pins an exact compiler
   version, and the desktop shell needs the **MSVC** host: the Tauri
   resource compiler and the linker both come from the Visual Studio Build
   Tools, and a GNU host cannot produce the Windows resources the installer
   carries. On a normal Windows machine `rustup` already defaults to MSVC.
   If yours does not, run the same script CI runs — it reads the pin out of
   `rust-toolchain.toml`, installs the exact MSVC toolchain, selects it and
   proves it is the compiler that answers:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File tools/ci/install-toolchain.ps1
   ```
   Node 24 is needed for the interface tests and the computer plugin.
3. **Read the three documents that matter.**
   - [`docs/DEVELOPMENT_LAYOUT.md`](docs/DEVELOPMENT_LAYOUT.md) — where the
     three trees are and what belongs in each.
   - [`docs/UI_SPEC.md`](docs/UI_SPEC.md) — what each screen is for.
   - [`docs/UI_CONTRIBUTING.md`](docs/UI_CONTRIBUTING.md) — how to work on the
     interface, if that is your area.
4. **Make a branch.** `main` is the released line. Every change arrives as a
   pull request from a branch of your own:
   ```powershell
   git switch -c feature/my-change
   ```
5. **Run the four gates** (below), open the pull request, and wait for CI.
6. **Ask for a review.** The maintainer reviews and merges every pull
   request. Nobody's own push merges itself.

### The environment template

`.env.example` lists every environment variable the project reads, with empty
values: the provider key names, the local path overrides, and the switches the
interface test tools use. Copy it to `.env` if you want a local record of your
own settings:

```powershell
Copy-Item .env.example .env
```

`.env` is ignored by the repository and `.env.example` is tracked, so the
template is the only one of the pair that may ever be committed, and it must
never carry a real value.

XELOXY does not read a `.env` file: there is no dotenv loader in the project.
A variable only takes effect once it is in the environment of the process that
starts the app. The template carries the one-line PowerShell that loads it
into a session.

Provider keys are read from the Windows Credential Manager first and from the
environment variable second, so connecting a provider in the interface is
usually all that is needed. The variable is the fallback for a machine where
the vault is not available to you, or for a key another tool already exports.

### The compiler is pinned, and it is checked

The pin is an exact version, not `stable`. A floating channel lets the
compiler change underneath the tree, so a contributor's machine and CI run
different compilers and a lint one enforces can pass on one and fail on the
other.

The host triple is deliberately **not** written into `rust-toolchain.toml`.
Some `rustup` versions refuse to parse a channel that carries a target tuple
and fail with *"target tuple in channel name"*, which is what broke CI once.
The version is pinned in the file; the host is pinned and proven by
`tools/ci/install-toolchain.ps1`, which is the same script CI runs. If the
compiler that answers is not the MSVC one, that script stops with the reason
instead of letting the build fail later with a confusing linker error.

### How the gates are enforced

`main` is a **protected branch**. The protection is configured in GitHub and
enforced by the server, not by convention:

- **Three required status checks.** `fmt, clippy and test`, `interface unit
  tests` and `computer plugin` must all pass, and they must have run against
  the current head of the branch. The check is *strict*, so a merge is
  refused if the branch has moved on since the checks ran.
- **One approving review from a code owner.** [`CODEOWNERS`](CODEOWNERS)
  names who is asked per path. The interface paths have two owners; the
  security boundary, the installer, the release path and the repository's own
  gates have the maintainer.
- **Stale approvals are dismissed** and **conversations must be resolved**,
  so a review cannot be carried over from before the last change.
- **Linear history.** The merge commit is squashed or rebased in, never a
  merge commit.
- **No force pushes and no branch deletion** on `main`.
- **Administrators are exempt** from the push restriction, because the
  maintainer ships the releases directly. Every other contributor is subject
  to all of the above.

If the toolchain on your machine does not live in the default location, set
`XELOXY_RUSTUP_HOME` and `XELOXY_CARGO_HOME` before building; the launch
scripts honour both.

---

## Before you start

| | |
| --- | --- |
| Toolchain | `rust-toolchain.toml` pins an exact compiler version, and `tools/ci/install-toolchain.ps1` pins and proves the MSVC host. Nothing else needs installing. |
| Layout | The three trees in [`docs/DEVELOPMENT_LAYOUT.md`](docs/DEVELOPMENT_LAYOUT.md). |
| Secrets | Credentials live in the OS vault and in a private secrets folder outside the repository. They never enter the repository. |
| Branches | `main` is the released line and the only long-lived branch. Everything else is a short-lived feature branch that opens a pull request. |

## Staying in sync

GitHub `main` is the single source of truth; every machine syncs through
it, never through a shared folder (OneDrive/Dropbox-style sync corrupts
`.git`). The routine that keeps developers and machines aligned:

1. **Before starting work:** `git checkout main && git pull --rebase`,
   then branch: `git checkout -b <topic>`. Never start from a stale
   `main` — that is where merge conflicts are born.
2. **While working:** commit small and push your branch early and
   often. A pushed branch is backed up and visible; an unpushed one
   exists on one machine only.
3. **Open the pull request early** (draft is fine). CI runs on every
   push, and auto-merge can be enabled on the PR so it lands by itself
   once the required checks are green and review requirements are met.
   Head branches are deleted automatically after merge.
4. **If `main` moved under your branch:** `git fetch origin &&
   git rebase origin/main`, re-run the gates, then push. Never
   force-push a branch somebody else is working on.
5. **After your PR merges:** `git checkout main && git pull --rebase`
   before starting the next piece of work.
6. **Never auto-pull into a dirty working tree.** Fetching is always
   safe; pulling is a decision. The committed `.vscode/settings.json`
   turns on auto-fetch and prune-on-fetch so new commits are visible
   immediately without touching your files.

`main` is protected by the "Protect main" ruleset: pull request, one
approval, Code Owner review, conversation resolution, and the three
required CI checks. Maintainer-approved bypass actors are the only
exception.

---

## The four gates

Nothing is committed until all four pass. They take a few minutes in total.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
node --test tools/ui-smoke/*.test.mjs
```

| Gate | What it protects |
| --- | --- |
| `fmt` | The file is formatted the way the rest of the tree is. |
| `clippy` | No new lint. Warnings are errors. |
| `cargo test` | The whole workspace: 1,351 passing tests across 21 crates. |
| `ui-smoke` | The interface itself, driven in the real WebView2 shell. |

`--no-fail-fast` is the flag CI uses too. It lets the suite report every
failure in one run instead of stopping at the first one, so one round trip
shows the whole picture.

### The secret scanner

Two more checks guard the credentials. They are not part of the four gates
because they need a staged change rather than a working tree.

```powershell
# the gate: read the staged content and refuse anything that looks like a key
tools/security/scan-staged-secrets.ps1

# the gate's own test: plant one credential of each family in a throwaway
# repository and check that the scanner still refuses them
tools/security/test-scan-staged-secrets.ps1
```

The scanner reads the **staged** content, not the working tree, so a key that
is still an unstaged edit is not reported and a key that is staged always is.
CI runs the same gate over the whole tree and runs the self-test on every
build.

The self-test matters more than it looks. The scanner once tested whether a
file existed by asking `git cat-file` for it and looking at the *output*;
that command prints nothing, so every file was skipped and the gate passed
on anything. The self-test is what catches that class of fault.

A test fixture that has to look like a credential is assembled at run time
rather than written as one literal, the same way the security crate already
does it:

```rust
let key = format!("nvapi-{}", "XELOXY-FIXTURE-NOT-A-KEY-0123456789");
```

The prefix and a long tail are kept, so the value still trips the redaction
rule if it ever reaches a log.

### The interface needs the shell running

The UI smoke suite is not a unit test. It drives the **running desktop
shell** over the Chrome DevTools Protocol, because the failures this app has
actually had are quiet ones: a JavaScript error stops a module so no button
works, a renamed element id makes a render a silent no-op, and a control that
is in the markup but has no handler still looks finished in the source. None
of those show up in a Rust test.

```powershell
$env:XELOXY_HOME = "$PWD\.local\profiles\profile-smoke"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
$env:WEBVIEW2_USER_DATA_FOLDER = "$PWD\.local\cache\webview2-smoke"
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

#### If the interface is your area

[`docs/UI_CONTRIBUTING.md`](docs/UI_CONTRIBUTING.md) is the full onboarding
for interface work: the module map, the state store, the design tokens, how
to add a screen, how to add a control, how to capture proof, and the
acceptance checklist a UI pull request has to meet. Read it before your
first interface change.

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
packaging/windows/build-release.ps1         ->  <release directory>\<version>\
packaging/windows/verify-release-layout.ps1 ->  the release resolves and matches its checksums
installer/nsis/build.ps1                    ->  <release directory>\XELOXY-Setup-<version>-x64.exe
packaging/windows/write-setup-checksum.ps1  ->  the .sha256 sidecar
packaging/windows/verify-installer.ps1      ->  install, upgrade, uninstall, profile survives
```

The release directory is the machine-local tree described in
[`docs/DEVELOPMENT_LAYOUT.md`](docs/DEVELOPMENT_LAYOUT.md); it is never
committed.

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
- [ ] `cargo test --workspace --no-fail-fast`
- [ ] `node --test tools/ui-smoke/*.test.mjs` (with the shell running)
- [ ] `tools/security/scan-staged-secrets.ps1` over the staged files
- [ ] `tools/security/test-scan-staged-secrets.ps1` still passes
- [ ] No secret, no profile file, no run log and no screenshot of somebody
      else's machine in the diff
- [ ] `docs/` updated where the change makes a document wrong
- [ ] The version bumped in `Cargo.toml` when the change ships in a new
      release

## Reporting a security issue

Do not open a public issue. Read [`SECURITY.md`](SECURITY.md).

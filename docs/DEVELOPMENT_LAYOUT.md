# The XELOXY development layout

Where every file lives, and what each folder is allowed to contain. This is
the map for anyone building, testing or releasing XELOXY.

The rule behind the map: **the repository is the source of truth, the release
tree holds only what is released, and everything that can be thrown away is
thrown away somewhere obvious.**

## The three trees

The **source tree** is this repository, wherever you cloned it. The
**release tree** and the **scratch area** are machine-local: the release
tree holds the published artifacts and the out-of-repository secrets, and the
scratch area lives inside the checkout.

| Tree | Path | What it holds | Committed? |
| --- | --- | --- | --- |
| Source | the repository root | the Rust workspace, the installer sources, the plugin, the docs | yes, except `.local/` |
| Release | the machine's release tree — outside the repository | published artifacts, shared toolchains, out-of-repo secrets | never (not a repository) |
| Scratch | `<repository root>\.local` | test profiles, run logs, build intermediates, staging, backups, caches | never |

Nothing else is a development tree.

> On the maintainer's machine the release tree is `E:\XELOXY-Rust` and the
> checkout is `E:\Xeloxy Agent APP`. **Your paths will differ** — the
> repository works with the release tree anywhere on disk. Point the release
> scripts at yours and nothing else has to change.

### The source tree — the repository root

| Path | What it is |
| --- | --- |
| `crates/` | the Rust workspace: `xeloxy-core`, `xeloxy-ui`, `xeloxy-engine`, `xeloxy-rig`, `xeloxy-desktop`, `xeloxy-installer`, `xeloxy-computer`, and the rest |
| `installer/nsis/` | the NSIS setup sources (`xeloxy.nsi`, branding, licence) |
| `packaging/windows/` | the build, verification and release scripts |
| `plugins/xeloxy-computer/` | the OpenCode plugin that gives the sidecar the computer tools |
| `tools/` | the development tools: the UI smoke suite and the scripts that drive it |
| `docs/` | the documentation, including this file |
| `.research_cache/` | the reference source trees the analysis was made from (large, regenerable) |
| `.xeloxy/` | the profile a checkout uses by convention (see below) |
| `dist/` | the portable build output (`XELOXY-portable` and its zip) |
| `target/` | Cargo's build output |
| `.local/` | the scratch area — see below |

### The release tree — outside the repository

Exactly three folders, and nothing else:

| Path | What it is |
| --- | --- |
| `release/` | the published artifacts: one immutable folder per version, plus the customer setup and its checksum sidecar |
| `tools/` | shared toolchains that are not part of any one project. Today: NSIS 3.13 |
| `secrets/` | credentials that must never enter the repository. Never read them into a source file and never copy them into the tree |

`release/0.1.0` is published evidence. Its files, their hashes and the
`RELEASE.md` beside them are never edited. A new version gets a new folder
(`release/0.1.1`), and `build-release.ps1` refuses to write into a folder
that already exists.

An install never writes into this tree. The program folder and the profile
folder are the person's own; `xeloxy-installer`'s defaults were moved out of
this tree so that the release artifacts, the toolchains and the secrets stay
untouched by ordinary use.

### `<repository root>\.local` — the scratch area

Everything that can be deleted and regenerated lives here. It is listed in
`.gitignore` and is never committed.

| Path | What goes in it |
| --- | --- |
| `.local/profiles/` | throwaway profiles used by tests and probes |
| `.local/logs/` | run logs from the desktop shell and the tools |
| `.local/staging/` | installer staging: the NSIS build intermediates and the install/upgrade/uninstall test |
| `.local/backups/` | copies of the tree taken before a risky change |
| `.local/cache/` | regenerable caches that do not belong to a profile |
| `.local/scratch/` | one-off probes and notes |
| `.local/dist/` | output that is not the portable distribution |

Two rules make this work:

- **Never delete `.local/` to "fix" a problem.** It holds no source. If a
  test fails because of something in `.local/`, the test is wrong.
- **Never commit anything from `.local/`.** It is in `.gitignore`. If a file
  in there is needed by the build, it belongs in the source tree instead.

## Where the program and the data go

The two installers agree, so a program installed by either one is found by
the other.

| Thing | Where it goes |
| --- | --- |
| Program files | `%LOCALAPPDATA%\Programs\XELOXY` |
| User data (profile) | `%LOCALAPPDATA%\XELOXY` |
| Profile pointer | `profile-path.txt` beside the program |
| Cache | `%LOCALAPPDATA%\XELOXY-cache` — named after the profile, so a generic `cache` folder is never dropped into the user's own application data |
| Logs | `<profile>\logs` |

A checkout's launcher scripts set `XELOXY_HOME` to the checkout's
`.xeloxy` folder (cache: `.xeloxy-cache`), so a development run and an
installed run behave the same way. The program itself never adopts a
`.xeloxy` folder from the working directory: a profile can name programs
to run, and a cloned repository must not gain that power by being the
directory a command was started in.

The profile is separate from the program folder because uninstalling must
never take the person's conversations with it.

## How a release is built

```text
packaging/windows/build-release.ps1        ->  <release tree>\release\<version>\
installer/nsis/build.ps1                   ->  <release tree>\release\XELOXY-Setup-<version>-x64.exe
packaging/windows/write-setup-checksum.ps1 ->  the .sha256 sidecar beside it
```

The order matters and each step refuses to run on unverified input:

1. **Stage the release.** `build-release.ps1` builds the four programs, the
   pinned OpenCode engine and the computer plugin into
   `<release tree>\release\<version>`, then records a SHA-256 for every
   file in `checksums.txt`. It refuses to overwrite a folder that already
   holds files; an empty leftover folder is safe to stage into.
2. **Prove the release resolves.** `verify-release-layout.ps1` starts the
   shipped engine against the release's own plugin folder in an isolated
   profile and checks that it loads, then proves the release folder still
   holds exactly what `checksums.txt` records and nothing else. Every probe
   runs in the scratch area with its own working directory and its own
   `XELOXY_HOME`, so a program started inside the release folder can never
   write a profile into the published evidence.
3. **Pack the setup.** `installer/nsis/build.ps1` copies the verified files
   into `.local\staging\nsis\payload`, checks every one of them against
   `checksums.txt`, and then packs the setup. A payload file with no
   recorded hash is a failure, not a file to skip.
4. **Write the checksum.** `write-setup-checksum.ps1` writes the sidecar in
   the same shape as the published `0.1.0` one.
5. **Prove the setup works.** `verify-installer.ps1` installs the setup into
   `.local\staging\<version>`, upgrades it over itself, uninstalls it, and
   checks that the profile survived. It never touches a live install.

### A note on the installer arguments

NSIS reads `/D=` as the last argument on the command line and it must not be
quoted, so it may hold spaces but nothing may follow it. `/PROFILE=` is read
by the FileFunc `GetOptions` helper, which strips the quotes and keeps the
spaces inside them.

The arguments are therefore written as **one string**, not as a list:

```powershell
"/S /PROFILE=`"$ProfileDir`" /D=$InstallDir"
```

A list is joined with spaces and its elements are not quoted, which cuts a
path in half.

## The toolchain

Nothing is installed twice. The Rust toolchain is the one `rustup` already
manages; `rust-toolchain.toml` pins which one that is, so a fresh clone
builds with the right toolchain and nothing else.

The pinned toolchain is the **MSVC** one. The desktop shell is a Tauri
application, and on Windows the resource compiler and the linker both come
from the Visual Studio Build Tools; a GNU host cannot produce the Windows
resources the installer carries. The version lives in
`rust-toolchain.toml` and the host is installed and checked by
`tools/ci/install-toolchain.ps1`, which is the script CI runs:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/ci/install-toolchain.ps1
```

```powershell
cargo --version
rustc --version
```

If your toolchain lives outside the default location, set
`XELOXY_RUSTUP_HOME` and `XELOXY_CARGO_HOME` before building — the launch
scripts honour both:

```powershell
$env:XELOXY_RUSTUP_HOME = "<your rustup home>"
$env:XELOXY_CARGO_HOME   = "<your cargo home>"
```

`cargo --offline` is used wherever the dependency set allows it. The NSIS
compiler comes from the release tree's `tools\nsis`.

## Rules

- The repository is the source of truth. A change that is not in the
  repository did not happen.
- The release tree holds only `release`, `tools` and `secrets`. Nothing is
  added to it, and nothing an install does lands in it.
- The scratch area holds only what can be thrown away. It is never
  committed and never read from by the build.
- Secrets live in the release tree's `secrets` folder and in the OS
  credential vault. They are never copied into the repository, never written
  into a profile file and never included in a release.
- A published version is immutable. A correction is a new version.
- Keep the toolchain and the scratch area off the system drive when you can.
  The operating system drive holds the operating system and the user's own
  application data, and nothing is written there on purpose.

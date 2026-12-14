# XELOXY 0.1.1 — release notes

## What you are downloading

XELOXY 0.1.1 is a local-first AI agent desktop application for Windows x64.
The setup is a complete, per-user installer. It contains the XELOXY desktop
application, the bundled OpenCode V2 2.0.26 engine, the native computer
helper and the OpenCode computer plugin; it does not download the application
after a licence check.

The installer does not ask for a licence key. The setup and its checksum
sidecar are published together as GitHub Release assets, and the release notes
below are the complete installation instructions.

## What is new in 0.1.1

**The computer takeover.** The engine can now see and drive your screen. A
local native helper captures the screen, crops and zooms exactly what the
engine asked for, and performs the mouse and keyboard actions. The OpenCode
plugin exposes seven tools to the model: `computer_discover`,
`computer_open`, `computer_observe`, `computer_act`, `computer_zoom`,
`computer_status` and `computer_close`.

Four quiet buttons sit above the composer while a computer session is active:
**Take over**, **Give back**, **End agent turn** and **End computer
session**. They only appear in the desktop application, where there is a
shell that can actually hand the screen over — in a plain browser tab the
cluster stays hidden and silent.

The helper is a local-only child process. It opens no network listener, and
the interface never receives a native session id, a bearer token or a
provider key — only typed answers.

**A desktop interface fix.** The account menu's **Settings** entry and the
workspace row's **New session** entry now open their screens. Both had
awaited a save and then changed the view without drawing it, so the click did
nothing until something else redrew the page. An earlier 0.1.1 build carried
that defect and was withdrawn; the setup published here is the rebuilt one.

**The same engine.** The bundled OpenCode engine is the same pinned 2.0.26
build as 0.1.0, byte for byte. Nothing about your existing conversations,
settings, skills or credentials changes.

## Files

| File | Size | SHA-256 |
| --- | ---: | --- |
| `XELOXY-Setup-0.1.1-x64.exe` | 96,961,519 bytes | `3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4` |
| `XELOXY-Setup-0.1.1-x64.exe.sha256` | 93 bytes | checksum sidecar for the setup |

The `.sha256` file contains:

```text
3f58a8f38d2f49e4679427859e84ace22136bf5579d5352757f574f64e9e6cd4  XELOXY-Setup-0.1.1-x64.exe
```

Verify the setup before running it. In PowerShell:

```powershell
Get-FileHash .\XELOXY-Setup-0.1.1-x64.exe -Algorithm SHA256
```

The result must match the value above and the sidecar. Stop if it does not.

## Important: this installer is unsigned

The XELOXY setup and XELOXY executables have no Authenticode signature.
Windows may therefore show two different messages:

- **Unknown publisher** means the file has no trusted publisher signature.
- **Windows protected your PC** or a SmartScreen message means the downloaded
  file has no trusted signature or established Windows reputation.

If the SHA-256 matches, you may choose **More info → Run anyway**. If the
hash does not match, do not run the file. XELOXY does not claim a public
code-signing certificate, SmartScreen reputation, Microsoft Store
distribution, or a warning-free first download.

## Requirements

- Windows x64.
- A compatible Microsoft Edge WebView2 Runtime.
- No administrator rights: the setup is per user.
- No GitHub account, repository access, or GitHub token.
- No Python, Rust, Git, Docker, or Ollama installation by the setup.

Provider credentials are entered in XELOXY and stored in the Windows
Credential Manager. Conversations, settings, skills and other profile data
stay in the separate profile folder chosen during installation; uninstalling
the program does not remove that data unless you explicitly request removal.

## Install

1. Download the setup and its `.sha256` sidecar from the GitHub Release.
2. Verify the setup's SHA-256.
3. Run `XELOXY-Setup-0.1.1-x64.exe`.
4. Choose the program folder and the separate profile folder.
5. Start XELOXY and connect the provider you want to use.

The setup installs the application, the engine, the computer helper and the
computer plugin; adds an Installed Apps entry; and can add Start Menu and
optional Desktop shortcuts. It does not install a background service,
scheduled task or startup entry.

## Verified release evidence

- Formatting, Clippy with `-D warnings` and the full workspace suite passed
  on a clean build with no cached artifacts.
- The workspace suite result was 1,350 passed, 0 failed and 2 ignored across
  53 test binaries.
- The same three checks passed on the GitHub runner on the tagged commit
  `e3dcc9c`: `fmt, clippy and test`, `interface unit tests` and
  `computer plugin` (workflow run 11).
- The staged release layout resolves both runtime lookups: the native helper
  is found beside the program, and the pinned engine imported the computer
  plugin that shipped with the release.
- The installer suite passed 27 checks, 0 failed: a fresh install, an upgrade
  over the same folder, and an uninstall. The install carried all five
  program files and the plugin with their exact recorded SHA-256 values, the
  profile pointer named the isolated profile, Windows registered
  `XELOXY / 0.1.1 / Symcora`, the Start Menu group existed, the upgrade kept
  the profile, and the uninstall removed the program files, the registry
  entry and the Start Menu group while preserving the profile.
- The computer plugin's own test suite and the interface unit tests passed.

The 0.1.0 release evidence — 18 of 18 installed-workspace QA checks and an
installed WebView chat returning `SMOKE OK` through the Rig engine — was
recorded against 0.1.0 and is in the repository's history. It has not been
re-run against this 0.1.1 setup.

## Asset-rights disclosure

The original XELOXY avatar portrait is included unchanged. Its redistribution
rights are not verified or cleared by this release, and no software licence or
third-party notice grants those rights. This notice is a disclosure, not a
rights clearance.

## Not exercised in release QA

A clean Windows machine without WebView2, physical webcam and microphone
hardware, a live desktop check against a real native helper, Arc A380
hardware, Kiri, and live Slack authentication were not exercised. They are
recorded as not tested rather than passed.

## Source correspondence

The setup published in the `v0.1.1` release was built from commit `e3dcc9c`.
The tag points at a later commit on `main`, and every commit between them
changes only files under `docs/` — so **no shipped runtime code differs**
and the binary is the build of the tagged source. The tag's commit hash is
recorded in the GitHub release, because a commit cannot contain its own hash.

The MSVC toolchain is not bit-reproducible: two clean builds of the same
commit produce programs that differ from each other by build metadata only
(the PE timestamp, three linker copies of it, and the CodeView debug GUID),
while the compiled code in `.text` is byte-for-byte identical. "Byte-for-byte
identical to a rebuild of the tag" is therefore not a claim that is made for
this release.

That was arranged deliberately. An earlier build of this release was made from
an older commit, and the repository then moved: the CI toolchain was pinned,
the storefront purchase was removed, and eight tests that had been asserting
facts about the machine that ran them were rewritten to assert rules about the
code instead. One of those eight was a real fault — the session store in
`crates/xeloxy-ui/src/sessions.rs` compared two paths as strings, so a profile
folder reached through an 8.3 short name or through a junction was not
recognised as the profile root, and a conversation with no workspace was
reported as bound to one. The release was rebuilt from the corrected source
rather than published with that fix missing.

The bundled engine is the pinned OpenCode V2 2.0.26 build, byte for byte the
one 0.1.0 shipped, and it is recorded in `checksums.txt` with the other
fourteen payload files. The build commit is recorded in
`docs/RELEASE_STATUS.md`.

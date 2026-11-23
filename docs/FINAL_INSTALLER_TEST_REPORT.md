# Final installer test report

This is the evidence for the installer that ships in the 0.1.0 release
folder. It records what was actually run, on which build, and what was not
tested. The installer is the Win32 window program in
`crates/xeloxy-installer`; it is also the uninstaller.

## The build under test

| | |
| --- | --- |
| Source commit | `96325ac11f8cb5990e022caaaad4c85fdc44c6f8` |
| Branch | `wip/phase0-2026-11-07` |
| Installer SHA-256 | `92573c2697ef2886fbe5aa09e06a44dabd238d3130518d4a673bbea17f1a0056` |
| Engine SHA-256 | `e13e57a7f6b7abddec887e0b2d912d22484077c50dff5bed4f3199bcf63b6088` |
| Engine version | 2.0.26 |

The installer binary is unchanged from the earlier release build. The
desktop program and the command line program were rebuilt for this commit,
and the release checksums were verified against the files in the folder.

## Tested

### Fresh install into an isolated folder

The release was installed into `E:\XELOXY-Rust\staging\install` with a
temporary profile under `E:\XELOXY-Rust\staging\profile`. All nine stages
reported done. The installed profile named the engine that the package
carried, and the engine reported that same path with version `2.0.26` and
all four readiness rungs true.

### First launch and setup

The window drew, the setup screen asked for a name and a password, and the
profile was created through the real API. The engine reached `model_ready`
with `provider_connected` true, two providers connected, and the active
model `nvidia/nemotron-3.5-lightning-30b-a3b`.

### Smoke test

The UI smoke test passed 44 checks out of 44 against the installed build.

### Real answer

A real question was answered through the Rig engine. The reply came back in
651 ms in the staged install and in 619 ms in the production install, both
through the NVIDIA-backed path.

### Upgrade

Running the installer again from the folder it installs into reported that
four files were upgraded. No leftover file was left behind. This is the case
that Windows normally breaks, because a running program cannot be
overwritten; the installer renames the old file beside the new one and a
second copy removes it after the first has gone.

### Uninstall and profile preservation

`uninstall --target` removed every program file and the install directory.
The profile was left at nineteen files and 21,062,099 bytes, the same as
before. No temporary cleanup executable was left in the system temporary
folder.

### Dependency check

`xeloxy-installer.exe check` run from the release folder named the engine
beside the installer and exited with the code that says the machine is
ready. Before the fix it looked on `PATH` only and reported the engine as
missing even though the package carried one.

### Shutdown

A close request to the window left neither the program nor the engine
running. The first pass of this test succeeded because the engine was
healthy. A later pass found an orphaned engine: the supervisor's watch loop
had restarted it after the stop. The supervisor was fixed so that a stopped
supervisor stays stopped, and the close test was repeated with the rebuilt
binaries. It now leaves no application process and no engine process.

### Production install

The production install at `E:\XELOXY-Rust\app` was restored after an
unintended uninstall during staging work. It holds the four program files,
the install manifest and the profile pointer. The Start Menu shortcut and
the Apps & Features entry are present. The profile configuration names the
engine in the production install directory.

The production install was launched with the rotated NVIDIA key. The engine
reached `model_ready` with the installed binary and version `2.0.26`, and a
real question was answered through the Rig engine. An ordinary launch with
no development arguments left port 9222 closed. A close request left no
application process and no engine process.

## Not tested

- A clean Windows machine with no WebView2 runtime. WebView2 is installed on
  this machine, so the missing-runtime path was not exercised.
- A dependency download failure or an offline install. The release carries
  its payload, so there is no application download to fail.
- A Gumroad license key. The installer in this release has no license step;
  that belongs to the replacement installer described in the new directive.
- An installation path with spaces, or a path on another drive. The staged
  paths were on E: without spaces.
- A genuinely non-administrator account. The install ran as the current
  user, which writes to HKCU and to the folder the person chooses.
- An optional Desktop shortcut. The installer in this release creates a
  Start Menu shortcut only.
- A fresh Windows environment independent of the developer's E: drive.
  Nothing in this report proves clean-machine compatibility.

## Blocked or awaiting the person

- The installer is unsigned. No publicly trusted certificate was available.
- The avatar portrait redistribution rights are unresolved.
- A code-signing certificate and a customer distribution channel are needed
  before the installer can be handed to anyone else.

## Where the evidence lives

The staged installs under `E:\XELOXY-Rust\staging` and the release folder
under `E:\XELOXY-Rust\release\0.1.0` are kept as evidence. The release
folder holds `checksums.txt` and `RELEASE.md` with the hashes and the source
commit. The gate results are in `docs/FINAL_RELEASE_REPORT.md` and
`docs/BUILD_STATUS.md`.

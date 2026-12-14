# Installer architecture

The professional setup is built with NSIS 3.13 and Modern UI 2. NSIS provides
the wizard and the user interaction. The file work is delegated to the
existing Rust installer CLI, so there is only one implementation of the
manifest, engine deployment, profile pointer and cleanup logic.

## The two layers

| Layer | Responsibility |
| --- | --- |
| NSIS 3.13 with Modern UI 2 | Welcome, notice, components, folders, real extraction progress, completion, shortcuts, Windows registration, uninstaller |
| Rust `xeloxy-installer` CLI | Copying the verified payload, the install manifest, engine deployment, profile configuration, dependency checks, cleanup |

The NSIS script is `installer/nsis/xeloxy.nsi`. The build script is
`installer/nsis/build.ps1`. The branding files are in
`installer/nsis/branding`, using the approved XELOXY icon.

## Why this split

The Rust installer already carries the tested behaviour: it refuses a package
whose engine is not OpenCode V2, it writes the engine path into the profile
configuration, it keeps a manifest, it preserves the profile on uninstall and
it can replace its own running executable. Rewriting that in NSIS would
create two implementations that could disagree. NSIS calls the CLI with
`--no-register`, so the Rust side does the files and NSIS owns the Windows
identity.

## The build

The build script copies the verified release files into a payload folder and
checks each one against `checksums.txt` before packing. NSIS then compresses
them with solid LZMA. The output is
`E:\XELOXY-Rust\release\XELOXY-Setup-<version>-x64.exe`.

The payload is a build intermediate, so it is staged under the repository's
`.local` directory and never in the source tree. The setup is written straight
to the release root: the compiler is given the payload and the output as
absolute paths, because it resolves a `File` path against its own working
directory while it resolves the branding and the licence against the script's
folder. A published setup is not overwritten.

## The wizard

1. **Welcome** shows the XELOXY icon, the name, the version and a short
   description.
2. **Notice** is an informational page. No legal EULA has been approved, so
   none is invented. The page says plainly what the setup does and does not
   do.
3. **Components** offers the Start Menu shortcut and an optional Desktop
   shortcut. The application itself is always installed.
4. **Program folder** defaults to `%LOCALAPPDATA%\Programs\XELOXY`. The
   customer can choose another folder or drive. No developer path is used.
5. **User data folder** is a separate custom page. It defaults to
   `%LOCALAPPDATA%\XELOXY`, or to an existing profile detected through the
   old install's pointer, so an upgrade keeps conversations and skills.
6. **Install** extracts the payload, calls the Rust installer, writes the
   Windows registration and the uninstaller, then removes the staging folder.
7. **Finish** offers to launch the installed application with its normal
   configuration. No development flags, fixture mode or debugging arguments
   are used.

## Identity and registration

The setup writes an HKCU Installed Apps entry with the display name XELOXY,
version 0.1.0, publisher Symcora, the install location, the uninstall string
and the application icon. The AppUserModelID is `com.xeloxy.desktop`. A Start
Menu group holds the application and uninstall shortcuts. The Desktop
shortcut is optional.

The install is per user. It needs no administrator rights, so there is no
elevation prompt and no "unknown publisher" UAC screen.

## Uninstall

The NSIS uninstaller calls the Rust installer's `uninstall --target` to remove
the program files, then removes the shortcuts, the Installed Apps entry and
itself. The user data folder is deliberately left alone. There is no option
to remove user data in this release, because the safe default is to keep it.

## Upgrade and rollback

Running the setup again detects the existing install through the registry and
offers its profile on the user data page. The Rust installer replaces the
program files, keeps the profile and writes a new manifest. If the Rust
installer reports an error, NSIS stops before writing any registration and
tells the person. The previous program files are not deleted until the new
ones have been copied.

## What is not in this installer

- No background service, scheduled task or startup entry.
- No automatic install of Ollama, Python, Git, Docker, Kiri, REA or any unrelated desktop application.
- No GitHub token, seller credential or provider key.
- No licence key prompt. The setup is downloaded from the public GitHub
  Release, so there is nothing to unlock and nothing to ask for.
- No application download after install. The payload is bundled.
- No code signature. See `docs/WINDOWS_CODE_SIGNING_OPTIONS.md`.

# Installing XELOXY

Date: 2026-11-27 (layout revision)
Revision: the folder reorganization that moved the release tree, the scratch
area and the installed locations (see [`docs/DEVELOPMENT_LAYOUT.md`](docs/DEVELOPMENT_LAYOUT.md))
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* sections 2 and 19

The application writes nothing on purpose to the system drive outside the
per-user folders Windows itself uses. The installer never downloads a system
runtime behind your back.

## Where things go

| Path | Holds |
|---|---|
| `%LOCALAPPDATA%\Programs\XELOXY` | `xeloxy.exe`, `xeloxy-desktop.exe`, `xeloxy-computer.exe`, `xeloxy-installer.exe`, `install-manifest.json`, `profile-path.txt` |
| `%LOCALAPPDATA%\XELOXY` | `config\`, `mcp\`, `memory\`, `logs\` |
| `%LOCALAPPDATA%\XELOXY-cache` | `webview2\`, other regenerable data |

The legacy Python tree at `E:\Xeloxy` is a different application. The
installer refuses to write there, and the uninstaller never touches it.

`E:\XELOXY-Rust` is the development and release tree, not an install
location. It holds the published artifacts, the shared toolchains and the
secrets, and an install never writes into it.

## What you need first

| Requirement | How it is checked | If it is missing |
|---|---|---|
| Windows 10 or 11, 64-bit | stage 1 | the installer stops |
| Free space on the target drive | stage 1, through `sysinfo` | the installer stops and says how much is needed |
| The Rust toolchain, to build from source | `cargo --version` | only needed if you are building, not if you are installing a release |
| WebView2 Runtime | stage 3, from the per-machine registry | the installer reports the version to install and where to get it. It does not download it. |
| The OpenCode V2 engine | stage 4, `opencode2.exe` on `PATH` or beside the app | the installer reports what it looked for and where. The V1 `opencode` is a different program and is not the engine this app runs. |
| Node.js, Git | stage 4 | reported, not required for the application itself |
| Python 3.12 with `uv` | stage 7 | optional. The application runs without it. |
| Kiri | stage 8 | optional, and never installed. The installer only reports whether it found it. |

## Installing

### From a release package

```powershell
.\xeloxy-installer.exe install --payload .\payload
```

The installer runs the nine stages and prints what each one found. The stages
are:

1. System prerequisites: the machine, the drives, the free space.
2. Package verification: the SHA-256 of every binary in the payload.
3. WebView2: the installed runtime version, or guidance if it is absent.
4. Sidecar dependencies: the OpenCode engine, Node, Git, and what was found.
5. Profile: the profile directory, created if it is new, left alone if it is
   already there.
6. Providers and connectors: what is configured. Nothing is written without
   your say-so, and this stage can be skipped.
7. The optional Python runtime.
8. Kiri: detection only.
9. Shortcuts, registration and the finish: the Start Menu shortcut, the Apps
   and Features entry, and the paths you can use.

### From source

```powershell
$env:RUSTUP_HOME="E:\Rust\rustup"
$env:CARGO_HOME="E:\Rust\cargo"
$env:Path="E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"
cargo build --release
.\packaging\windows\install.ps1
```

The PowerShell script checks the machine and then runs the same installer. It
uses the same defaults the Windows setup uses: `%LOCALAPPDATA%\Programs\XELOXY`
for the program and `%LOCALAPPDATA%\XELOXY` for the profile.

### Installing again

The installer is idempotent. A second run over the same directory replaces the
binaries, keeps the profile, and rewrites the shortcut and the registry entry.
The registry write uses `/f`, so it cannot stop on a prompt asking whether to
overwrite a value.

## Starting it

| Way | What it does |
|---|---|
| `%LOCALAPPDATA%\Programs\XELOXY\xeloxy-desktop.exe` | the desktop application |
| The Start Menu shortcut | the same, from `…\Programs\XELOXY.lnk` |
| `%LOCALAPPDATA%\Programs\XELOXY\xeloxy.exe` | the command line |

The command line has the useful subcommands:

```powershell
xeloxy.exe paths      # where the profile is, and why
xeloxy.exe doctor     # the machine, the GPU, the tier, the engine
xeloxy.exe --help     # everything else
```

`paths` prints the source of the answer, so you can tell whether the profile
came from `XELOXY_HOME`, from the pointer file beside the binary, or from the
user profile directory.

## The profile

The profile is resolved in this order:

1. `XELOXY_HOME`, if it is set.
2. `profile-path.txt`, next to the binary. The installer writes this file, so
   an installed copy finds its profile with nothing configured.
3. The user profile directory. The working directory is never consulted:
   a profile can name programs to run, so a `.xeloxy` folder inside a
   cloned repository must not become the profile just because the command
   was started there. A developer checkout sets `XELOXY_HOME` explicitly
   (the launcher scripts do this).

The profile holds your work: `config\xeloxy.json` (settings), `config\sessions.json`
(conversation transcripts), `config\board.redb` (the Kanban board),
`config\usage.json` (the usage ledger), `mcp\servers.json`, `memory\index.json`,
and `logs\`.

Credentials do not live in the profile. They live in the Windows Credential
Manager under the `XELOXY` target, so they are not in a file that can be copied
or synced.

## Updating

Build the new binaries and run the installer again over the same payload
directory. The profile is preserved, so your conversations, board and settings
survive. The install manifest records what was installed, and the uninstaller
reads it.

## Uninstalling

```powershell
.\xeloxy-installer.exe uninstall
```

The uninstaller reports four separate things, and it only removes the first
one unless you ask for more:

| Category | What happens |
|---|---|
| Program files | the binaries, the manifest, the pointer file, the shortcut, the Apps and Features entry |
| Your data | the profile, kept by default |
| Logs and cache | the logs and the cache, kept by default |
| External runtimes | never touched. Node, Git, Python, WebView2, the OpenCode engine and Kiri stay exactly as they are. |

To remove the profile as well:

```powershell
.\xeloxy-installer.exe uninstall --remove-profile
```

Read the output before you run that. The profile holds your conversations and
your board.

## Recovery

### The application will not start

Run `xeloxy.exe doctor` from
`%LOCALAPPDATA%\Programs\XELOXY`. It reports the machine, the graphics API, the tier, and
whether the engine came up. The engine's own reason is in the status: a
`failed` state carries the reason, such as the port not being bound within the
timeout.

### The engine does not come up

The engine binds `127.0.0.1` on
`config.engine_port`, default `4096`. If another program holds that port,
change `engine_port` in `%LOCALAPPDATA%\XELOXY\config\xeloxy.json` and start
the application again. Another installed agent application's sidecar uses a different port and is not
affected.

### The engine answers but the model does not

The status carries the transport it used. The application runs the OpenCode V2
engine and reports `transport=v2`. If the status says `api_authenticated`
rather than `model_ready`, the engine is reachable and authenticated but a
minimal model request came back empty; the details panel carries the reason.
The engine has to be the V2 binary: the application refuses to start on the V1
`opencode`, and says so.

### The profile looks wrong

`xeloxy.exe paths` shows which profile is active
and where it came from. If it points at the wrong one, set `XELOXY_HOME` to
the profile you want, or fix `profile-path.txt` beside the binary.

### A C: folder appeared

It should not. The WebView2 data folder is set to
`%LOCALAPPDATA%\XELOXY-cache\webview2`, and the application does not create
`C:\Users\<you>\AppData\Local\com.xeloxy.desktop`. If that folder exists, it
was created by an older build, and it is safe to delete once the application is
closed.

### The registry entry is wrong

It lives at
`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY`. The
installer writes it, and a second install rewrites it. If it is damaged, run
the installer again.

### The install was interrupted

Run the installer again. It is idempotent, and
it will not overwrite the profile.

## What the installer will not do

- It will not install WebView2, Node, Git, Python, or Kiri.
- It will not write a provider credential.
- It will not overwrite an existing profile.
- It will not touch the legacy Python tree at `E:\Xeloxy`.
- It will not remove anything outside `E:\XELOXY-Rust` except the Start Menu
  shortcut and the registry entry it created.

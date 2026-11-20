# XELOXY installed build evidence

Captured from the installed release build at `E:\XELOXY-Rust\app`, launched
without the development environment variables. The development UI flag and
the remote debugging argument were both absent.

## Process tree

The installed application is identifiable in Task Manager as
`xeloxy-desktop.exe`. It owns the OpenCode V2 sidecar as a child process:

| Process | Parent | Role |
| --- | --- | --- |
| `xeloxy-desktop.exe` | the shell that launched it | the main XELOXY application |
| `opencode2.exe` | `xeloxy-desktop.exe` | the managed OpenCode V2 child |

WebView2 helper processes (`msedgewebview2.exe`) are expected rendering
components and are left visible. No artificial process was added and no
legitimate runtime component was disguised.

## Remote debugging

Port 9222 is not listening in the production launch. The desktop shell
source contains no remote-debugging flag; the port is only opened by the
development launch script, which sets
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` explicitly. A production user who
installs XELOXY does not get a debugging port.

## Installed executable identity

- Name: `xeloxy-desktop.exe`
- ProductName: XELOXY
- CompanyName / Publisher: Symcora
- LegalCopyright: Copyright 2026 Sajjad Rabby. All rights reserved.
- FileVersion / ProductVersion: 0.1.0
- AppUserModelID: `com.xeloxy.desktop`
- Icon: the official XELOXY icon resource in the executable

Tauri derives FileDescription from `productName`, so it reads "XELOXY"
rather than the longer "XELOXY Desktop". This is a minor deviation from the
directive wording and is recorded here rather than hidden.

## Install, uninstall and reinstall

The installer ran all nine stages successfully and placed three files in
`E:\XELOXY-Rust\app`, preserving the profile at `E:\XELOXY-Rust\profile`.
The installed application served the UI, reported `model_ready`, and
answered a live chat "INSTALLED OK" in 704 ms. Uninstall removed the
program files and kept the profile; reinstall restored the files and kept
the configuration.

## Redesigned release verification (V2-D-P7)

After the premium glass redesign, the release was rebuilt and the full
install → uninstall → reinstall cycle was repeated against the redesigned
package. All stages passed and the profile was preserved. The installed
application was launched in production mode (no development UI flag, no CDP
argument), served the UI on its own loopback port, reported `model_ready`, and
answered a live chat "GLASS OK" in 872 ms through OpenCode V2. Port 9222 was
not listening. The process tree again showed `xeloxy-desktop.exe` owning the
managed `opencode2.exe` child.

## Remaining user-dependent evidence

A Task Manager screenshot with the person present is still on the
Needs-user list. The process tree above is the programmatic equivalent and
is saved here as evidence; the screenshot is a presentation artifact that
needs a desktop session.

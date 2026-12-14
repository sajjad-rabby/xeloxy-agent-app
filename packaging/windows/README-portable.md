XELOXY portable distribution (Windows 11 x64)
=============================================

What is in here
---------------
XELOXY.exe      the application: a local service that serves the UI and
                supervises the OpenCode engine sidecar
run_xeloxy.ps1  the launcher: starts the service, waits until it answers,
                opens the UI in the default browser, stops the service on
                exit
run_xeloxy.bat  the same launcher for a double click
.xeloxy\        user data: configuration, memory, skills, usage ledger
LICENSE         the MIT license

How to run
----------
Double click run_xeloxy.bat, or run run_xeloxy.ps1 from PowerShell.
The UI opens at http://127.0.0.1:4173.

The service binds to 127.0.0.1 only. It is never reachable from other
machines on the network.

Where your data lives
---------------------
Everything the application keeps is inside the .xeloxy directory next to
XELOXY.exe. To move the installation, move the whole folder. To reset it,
delete .xeloxy.

Upgrading
---------
Replace XELOXY.exe with the new build and keep the .xeloxy directory.
Configuration, memory, skills and the usage ledger survive the upgrade.

Uninstalling
------------
Delete the folder. Nothing is written to the registry, the Start menu or
anywhere outside the folder, so deleting it removes everything.

Prerequisites
-------------
- Windows 11 or Windows 10 x64.
- The UI runs in the default browser; no extra runtime is needed for
  that.
- The OpenCode engine sidecar is resolved from the PATH or from
  another desktop agent installation; `XELOXY.exe doctor` reports where it
  was found.
- The WebView2 runtime is only needed by the planned embedded desktop
  shell, not by this portable build. `XELOXY.exe doctor` reports whether
  it is installed and where to get it:
  https://developer.microsoft.com/microsoft-edge/webview2/

What is not in here
-------------------
An installer (XELOXY-Setup.exe / MSI) is not part of the portable
distribution. The portable folder is the supported way to run XELOXY on
a machine without installing anything.

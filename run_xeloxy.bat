@echo off
REM XELOXY launcher - Dream . Plan . Execute
REM Builds on first run, starts the service, waits for readiness, opens
REM the UI in the default browser and stops the service on exit.
setlocal
REM Toolchain: use the one already on PATH. On a machine that keeps a pinned
REM toolchain somewhere other than the default, set XELOXY_RUSTUP_HOME and
REM XELOXY_CARGO_HOME before running this and the launcher will use that.
if defined XELOXY_RUSTUP_HOME set RUSTUP_HOME=%XELOXY_RUSTUP_HOME%
if defined XELOXY_CARGO_HOME set CARGO_HOME=%XELOXY_CARGO_HOME%

cd /d "%~dp0"

if not exist "target\release\xeloxy.exe" (
    echo [XELOXY] release binary missing - building ^(first run only^)...
    cargo build --release -p xeloxy
)

echo [XELOXY] starting on http://127.0.0.1:4173 ...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run_xeloxy.ps1"
endlocal

@echo off
REM XELOXY launcher - Dream . Plan . Execute
REM Builds on first run, starts the service, waits for readiness, opens
REM the UI in the default browser and stops the service on exit.
setlocal
set RUSTUP_HOME=E:\Rust\rustup
set CARGO_HOME=E:\Rust\cargo
set PATH=E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;%PATH%

cd /d "%~dp0"

if not exist "target\release\xeloxy.exe" (
    echo [XELOXY] release binary missing - building ^(first run only^)...
    cargo build --release -p xeloxy
)

echo [XELOXY] starting on http://127.0.0.1:4173 ...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run_xeloxy.ps1"
endlocal

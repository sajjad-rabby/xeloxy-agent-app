@echo off
REM XELOXY launcher - Dream . Plan . Execute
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
target\release\xeloxy.exe serve --port 4173
endlocal

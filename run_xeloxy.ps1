# XELOXY launcher (PowerShell) — Dream • Plan • Execute
# Starts the holographic UI + OpenCode engine supervisor.

$ErrorActionPreference = "Stop"

# Toolchain on E: (never C:)
$env:RUSTUP_HOME = "E:\Rust\rustup"
$env:CARGO_HOME   = "E:\Rust\cargo"
$env:Path = "E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location -LiteralPath $Root

$Binary = Join-Path $Root "target\release\xeloxy.exe"
if (-not (Test-Path $Binary)) {
    Write-Host "[XELOXY] release binary missing - building (first run only)..." -ForegroundColor Cyan
    cargo build --release -p xeloxy
}

Write-Host "[XELOXY] starting on http://127.0.0.1:4173 ..." -ForegroundColor Green
& $Binary serve --port 4173

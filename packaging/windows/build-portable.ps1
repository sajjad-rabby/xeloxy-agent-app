# Builds the portable Windows distribution of XELOXY.
#
# Produces dist\XELOXY-portable\ (a folder that runs from anywhere) and
# dist\XELOXY-portable.zip (the same folder, zipped). User data lives in
# the package's own .xeloxy directory, so an upgrade is: replace the
# files, keep the .xeloxy directory.
#
# Usage:  powershell -ExecutionPolicy Bypass -File packaging\windows\build-portable.ps1

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location -LiteralPath $RepoRoot

# Toolchain on E: (never C:)
$env:RUSTUP_HOME = "E:\Rust\rustup"
$env:CARGO_HOME   = "E:\Rust\cargo"
$env:Path = "E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"

# Cargo writes to <target directory>/<profile>. The build and the copy have
# to use the same folder, or the package carries an older binary.
. (Join-Path $PSScriptRoot "cargo-target.ps1")
$TargetRoot = Get-CargoTargetRoot $RepoRoot

$Stage = Join-Path $RepoRoot "dist\XELOXY-portable"
$Zip   = Join-Path $RepoRoot "dist\XELOXY-portable.zip"

Write-Host "[XELOXY] building release binary..." -ForegroundColor Cyan
cargo build --release --target-dir $TargetRoot -p xeloxy
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$Binary = Get-CargoProgramPath $RepoRoot "xeloxy.exe"
if (-not (Test-Path $Binary)) { throw "release binary missing: $Binary" }

Write-Host "[XELOXY] staging $Stage ..." -ForegroundColor Cyan
if (Test-Path $Stage) { Remove-Item -LiteralPath $Stage -Recurse -Force }
New-Item -ItemType Directory -Path $Stage | Out-Null

# The application.
Copy-Item -LiteralPath $Binary -Destination (Join-Path $Stage "XELOXY.exe")

# Launchers, rewritten for the portable layout.
$launcher = @'
# XELOXY portable launcher.
# Runs the service from the package directory, waits for readiness and
# opens the UI in the default browser. User data stays in .xeloxy here.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location -LiteralPath $Root
$Binary = Join-Path $Root "XELOXY.exe"
$Port = 4173
$Url = "http://127.0.0.1:$Port"

Write-Host "[XELOXY] starting on $Url ..." -ForegroundColor Green
$service = Start-Process -FilePath $Binary -ArgumentList "serve", "--port", "$Port" `
    -WorkingDirectory $Root -PassThru -WindowStyle Hidden

try {
    # Wait for the service to answer before opening a window on it.
    $ready = $false
    for ($i = 0; $i -lt 60; $i++) {
        try {
            Invoke-RestMethod -Uri "$Url/api/status" -TimeoutSec 2 | Out-Null
            $ready = $true
            break
        } catch {
            Start-Sleep -Milliseconds 500
        }
    }
    if ($ready) {
        Write-Host "[XELOXY] ready - opening $Url" -ForegroundColor Green
        Start-Process $Url
    } else {
        Write-Warning "[XELOXY] the service did not answer within 30 seconds; check the log below."
    }
    Write-Host "[XELOXY] press Ctrl+C to stop." -ForegroundColor Cyan
    Wait-Process -Id $service.Id
} finally {
    if (-not $service.HasExited) {
        Write-Host "[XELOXY] stopping the service..." -ForegroundColor Yellow
        Stop-Process -Id $service.Id -Force -ErrorAction SilentlyContinue
    }
}
'@
[System.IO.File]::WriteAllText((Join-Path $Stage "run_xeloxy.ps1"), $launcher, (New-Object System.Text.UTF8Encoding($false)))

$bat = @'
@echo off
REM XELOXY portable launcher.
setlocal
cd /d "%~dp0"
echo [XELOXY] starting on http://127.0.0.1:4173 ...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run_xeloxy.ps1"
endlocal
'@
[System.IO.File]::WriteAllText((Join-Path $Stage "run_xeloxy.bat"), $bat, (New-Object System.Text.UTF8Encoding($false)))

# Configuration template, only when the package has none yet.
if (-not (Test-Path (Join-Path $Stage ".xeloxy\config\xeloxy.json"))) {
    New-Item -ItemType Directory -Path (Join-Path $Stage ".xeloxy\config") -Force | Out-Null
    $config = @'
{
  "ui_port": 4173,
  "engine_port": 4096,
  "routing_mode": "auto_route",
  "voice_mode": "auto_best",
  "preferred_provider": null,
  "preferred_model": null,
  "preferred_voice": null,
  "local_vram_budget_mb": 4400,
  "avatar_vram_budget_mb": 950,
  "worker_threads": 4,
  "engine_enabled": true,
  "mcp_enabled": true,
  "memory_enabled": true,
  "python_enabled": true
}
'@
    [System.IO.File]::WriteAllText((Join-Path $Stage ".xeloxy\config\xeloxy.json"), $config, (New-Object System.Text.UTF8Encoding($false)))
}

# License and the portable readme.
Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination (Join-Path $Stage "LICENSE")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "README-portable.md") -Destination (Join-Path $Stage "README.txt")

Write-Host "[XELOXY] zipping $Zip ..." -ForegroundColor Cyan
if (Test-Path $Zip) { Remove-Item -LiteralPath $Zip -Force }
Compress-Archive -Path $Stage -DestinationPath $Zip

$sizeMB = [math]::Round((Get-Item $Zip).Length / 1MB, 1)
Write-Host "[XELOXY] done: $Zip ($sizeMB MB)" -ForegroundColor Green
Write-Host "[XELOXY] upgrade: replace XELOXY.exe, keep the .xeloxy directory." -ForegroundColor Green

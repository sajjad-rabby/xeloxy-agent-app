# XELOXY launcher (PowerShell) - Dream . Plan . Execute
# Starts the holographic UI + OpenCode engine supervisor, waits for the
# service to answer, opens the UI in the default browser and stops the
# service on exit.

$ErrorActionPreference = "Stop"

# Toolchain on E: (never C:)
$env:RUSTUP_HOME = "E:\Rust\rustup"
$env:CARGO_HOME   = "E:\Rust\cargo"
$env:Path = "E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location -LiteralPath $Root

$Port = 4173
$Url = "http://127.0.0.1:$Port"
$Binary = Join-Path $Root "target\release\xeloxy.exe"
if (-not (Test-Path $Binary)) {
    Write-Host "[XELOXY] release binary missing - building (first run only)..." -ForegroundColor Cyan
    cargo build --release -p xeloxy
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
}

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
        Write-Warning "[XELOXY] the service did not answer within 30 seconds; it may still be starting."
    }
    Write-Host "[XELOXY] press Ctrl+C to stop." -ForegroundColor Cyan
    Wait-Process -Id $service.Id
} finally {
    if (-not $service.HasExited) {
        Write-Host "[XELOXY] stopping the service..." -ForegroundColor Yellow
        Stop-Process -Id $service.Id -Force -ErrorAction SilentlyContinue
    }
}

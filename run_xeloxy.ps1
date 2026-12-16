# XELOXY launcher (PowerShell) - Dream . Plan . Execute
# Starts the holographic UI + OpenCode engine supervisor, waits for the
# service to answer, opens the UI in the default browser and stops the
# service on exit.

$ErrorActionPreference = "Stop"

# Toolchain: use the one already on PATH. On a machine that keeps a pinned
# toolchain somewhere other than the default, set XELOXY_RUSTUP_HOME and
# XELOXY_CARGO_HOME before running this and the launcher will use that.
if ($env:XELOXY_RUSTUP_HOME) { $env:RUSTUP_HOME = $env:XELOXY_RUSTUP_HOME }
if ($env:XELOXY_CARGO_HOME)   { $env:CARGO_HOME   = $env:XELOXY_CARGO_HOME }

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location -LiteralPath $Root

# A checkout keeps its own profile. This is explicit here because the
# program never adopts a .xeloxy folder from the working directory on
# its own.
if (-not $env:XELOXY_HOME) { $env:XELOXY_HOME = Join-Path $Root ".xeloxy" }

# Cargo writes to <target directory>/<profile>. The launcher reads the same
# folder, so a machine that keeps its build cache elsewhere still starts the
# binary it just built.
. (Join-Path $Root "packaging\windows\cargo-target.ps1")
$TargetRoot = Get-CargoTargetRoot $Root

$Port = 4173
$Url = "http://127.0.0.1:$Port"
$Binary = Get-CargoProgramPath $Root "xeloxy.exe"
if (-not (Test-Path $Binary)) {
    Write-Host "[XELOXY] release binary missing - building (first run only)..." -ForegroundColor Cyan
    cargo build --release --target-dir $TargetRoot -p xeloxy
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

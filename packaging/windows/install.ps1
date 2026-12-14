# Installs XELOXY on this machine.
#
# The installer is dependency-aware: it checks what the machine has, says
# plainly what is missing, and installs the program without touching the
# person's profile. An upgrade replaces the program files and keeps the
# profile.
#
# The install itself runs the nine setup stages and prints what each one
# found:
#
#   1. System prerequisites        6. Providers and connectors
#   2. XELOXY program package      7. Python extension runtime (optional)
#   3. WebView2 runtime            8. Kiri (optional, never installed)
#   4. Engine and sidecar deps     9. Shortcuts, registration and finish
#   5. Profile
#
# Nothing is downloaded behind your back: a missing WebView2 runtime is
# reported with guidance, and Kiri is only ever detected, never installed.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File packaging\windows\install.ps1
#   powershell -ExecutionPolicy Bypass -File packaging\windows\install.ps1 -Target "E:\Apps\XELOXY"
#   powershell -ExecutionPolicy Bypass -File packaging\windows\install.ps1 -Uninstall

[CmdletBinding()]
param(
    # Where the program files go. The default is the per-user program
    # folder that the Windows setup uses.
    [string]$Target = "",
    # Where the profile goes. The default is the per-user data folder that
    # the Windows setup uses.
    [string]$Profile = "",
    # Remove the program instead of installing it.
    [switch]$Uninstall,
    # Remove the profile as well.
    [switch]$RemoveProfile,
    # Only report what is on the machine.
    [switch]$CheckOnly,
    # Skip building and use the binaries already in target\release.
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location -LiteralPath $RepoRoot

# The defaults are the same ones the Windows setup uses, so a program
# installed by either one is found by the other. The installer itself
# owns the fallback when it is run with no arguments at all.
$LocalAppData = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } else { Join-Path $env:USERPROFILE "AppData\Local" }
if ([string]::IsNullOrWhiteSpace($Target)) { $Target = Join-Path $LocalAppData "Programs\XELOXY" }
if ([string]::IsNullOrWhiteSpace($Profile)) { $Profile = Join-Path $LocalAppData "XELOXY" }

# Toolchain on E: (never C:)
$env:RUSTUP_HOME = "E:\Rust\rustup"
$env:CARGO_HOME   = "E:\Rust\cargo"
$env:Path = "E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"

# Cargo writes to <target directory>/<profile>. The build and the install
# have to use the same folder, or the install carries an older binary.
. (Join-Path $PSScriptRoot "cargo-target.ps1")
$TargetRoot = Get-CargoTargetRoot $RepoRoot
$ReleaseDir = Get-CargoProgramFolder $RepoRoot
$Installer  = Join-Path $ReleaseDir "xeloxy-installer.exe"

function Invoke-Step {
    param([string]$Name, [scriptblock]$Action)
    Write-Host "[XELOXY] $Name ..." -ForegroundColor Cyan
    & $Action
    if ($LASTEXITCODE -ne 0) { throw "$Name failed with exit code $LASTEXITCODE" }
}

# ---------------------------------------------------------------- build

if (-not $SkipBuild) {
    Invoke-Step "building the release binaries" {
        cargo build --release --target-dir $TargetRoot -p xeloxy -p xeloxy-desktop -p xeloxy-installer
    }
}

if (-not (Test-Path -LiteralPath $Installer)) {
    throw "the installer was not built: $Installer"
}

# ---------------------------------------------------------------- check

Write-Host ""
Write-Host "[XELOXY] checking what this machine has ..." -ForegroundColor Cyan
& $Installer check
$checkExit = $LASTEXITCODE

if ($CheckOnly) {
    # The check command exits with 2 when a required dependency is
    # missing. That is information, not a failure of the script.
    if ($checkExit -eq 2) { exit 2 }
    exit 0
}

# ---------------------------------------------------------------- uninstall

if ($Uninstall) {
    Write-Host ""
    Write-Host "[XELOXY] removing the program from $Target ..." -ForegroundColor Cyan
    $arguments = @("uninstall", "--target", $Target)
    if ($RemoveProfile) { $arguments += "--remove-profile" }
    & $Installer @arguments
    if ($LASTEXITCODE -ne 0) { throw "the uninstall failed" }
    Write-Host "[XELOXY] done." -ForegroundColor Green
    exit 0
}

# ---------------------------------------------------------------- install

Write-Host ""
Write-Host "[XELOXY] installing into $Target ..." -ForegroundColor Cyan
& $Installer install --target $Target --profile $Profile --payload $ReleaseDir
if ($LASTEXITCODE -ne 0) { throw "the install failed" }

Write-Host ""
Write-Host "[XELOXY] where everything lives:" -ForegroundColor Cyan
& $Installer paths
if ($LASTEXITCODE -ne 0) { throw "the paths could not be read" }

Write-Host ""
Write-Host "[XELOXY] done." -ForegroundColor Green
Write-Host "[XELOXY] program: $Target" -ForegroundColor Green
Write-Host "[XELOXY] profile: $Profile" -ForegroundColor Green
Write-Host "[XELOXY] start it from the Start Menu, or run:" -ForegroundColor Green
Write-Host "[XELOXY]   $Target\XELOXY Desktop.exe" -ForegroundColor Green

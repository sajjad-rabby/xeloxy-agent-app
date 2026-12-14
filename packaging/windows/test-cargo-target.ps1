# Self-test for the cargo target directory helpers.
#
# The release staging script used to read <repository>/target while cargo
# wrote to CARGO_TARGET_DIR. When those were two different folders the
# release was staged from an older build and still looked like a release.
# These checks prove the helpers now resolve one folder for both, and that
# the version guard can tell a program built at this version from one built
# at another.
#
# Usage:  powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\test-cargo-target.ps1

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $PSScriptRoot "cargo-target.ps1")

$passed = 0
$failed = 0

function Check {
    param([string]$Name, [bool]$Condition)
    if ($Condition) {
        Write-Host "  ok   $Name"
        $script:passed++
    } else {
        Write-Host "  FAIL $Name"
        $script:failed++
    }
}

$originalTargetDir = $env:CARGO_TARGET_DIR
try {
    Write-Host "=== the target directory follows CARGO_TARGET_DIR ==="

    $env:CARGO_TARGET_DIR = $null
    $expected = [System.IO.Path]::GetFullPath((Join-Path $RepoRoot "target"))
    Check "without the variable the target directory is <repository>\target" `
        ((Get-CargoTargetRoot $RepoRoot) -eq $expected)

    $absolute = "C:\build-cache\xeloxy"
    $env:CARGO_TARGET_DIR = $absolute
    Check "an absolute value is used as it is" `
        ((Get-CargoTargetRoot $RepoRoot) -eq [System.IO.Path]::GetFullPath($absolute))

    $relative = "build\cache"
    $env:CARGO_TARGET_DIR = $relative
    $expected = [System.IO.Path]::GetFullPath((Join-Path $RepoRoot $relative))
    Check "a relative value is resolved against the repository" `
        ((Get-CargoTargetRoot $RepoRoot) -eq $expected)

    Write-Host ""
    Write-Host "=== the programs are read from the same folder ==="

    $env:CARGO_TARGET_DIR = "C:\build-cache\xeloxy"
    Check "the program folder is <target directory>\release" `
        ((Get-CargoProgramFolder $RepoRoot) -eq "C:\build-cache\xeloxy\release")
    Check "the program path is the program folder plus the name" `
        ((Get-CargoProgramPath $RepoRoot "xeloxy.exe") -eq "C:\build-cache\xeloxy\release\xeloxy.exe")

    Write-Host ""
    Write-Host "=== the version guard can tell one build from another ==="

    $scratch = Join-Path ([System.IO.Path]::GetTempPath()) ("xeloxy-target-test-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $scratch -Force | Out-Null
    try {
        $current = Join-Path $scratch "current.exe"
        $older = Join-Path $scratch "older.exe"
        [System.IO.File]::WriteAllBytes($current, [System.Text.Encoding]::ASCII.GetBytes("built at 0.1.2-beta.2"))
        [System.IO.File]::WriteAllBytes($older, [System.Text.Encoding]::ASCII.GetBytes("built at 0.1.1"))

        Check "a program carrying the version is accepted" `
            (Test-ProgramContainsText $current "0.1.2-beta.2")
        Check "a program carrying another version is refused" `
            (-not (Test-ProgramContainsText $older "0.1.2-beta.2"))
        Check "a program that is not there is refused" `
            (-not (Test-ProgramContainsText (Join-Path $scratch "missing.exe") "0.1.2-beta.2"))

        $wide = Join-Path $scratch "wide.exe"
        [System.IO.File]::WriteAllBytes($wide, [System.Text.Encoding]::Unicode.GetBytes("built at 0.1.2-beta.2"))
        Check "a program that holds the version in the wide encoding is accepted" `
            (Test-ProgramContainsText $wide "0.1.2-beta.2")
    } finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }

    Write-Host ""
    Write-Host "=== the release script reads the folder cargo writes to ==="

    $buildScript = Get-Content -LiteralPath (Join-Path $PSScriptRoot "build-release.ps1") -Raw
    Check "the release script builds into the resolved target directory" `
        ($buildScript -match '--target-dir \$TargetRoot')
    Check "the release script reads the programs from the resolved folder" `
        ($buildScript -match 'Join-Path \$ProgramFolder \$item\.File')
    Check "the release script refuses a program without the release version" `
        ($buildScript -match 'Test-ProgramContainsText \$source \$Version')
    Check "no program is exempted from the version check" `
        (-not ($buildScript -match 'CarriesVersion'))
} finally {
    $env:CARGO_TARGET_DIR = $originalTargetDir
}

Write-Host ""
Write-Host "$($passed + $failed) check(s), $passed passed, $failed failed"
if ($failed -gt 0) { exit 1 }
Write-Host "all checks passed"
exit 0

# Self-test for the release toolchain guard.
#
# The guard is only worth having if it still refuses the wrong compiler.
# This feeds it what `rustc -vV` prints for each case and checks that it
# accepts the right one and refuses the rest, on a machine that has only
# one compiler installed.
#
# Usage:  powershell -NoProfile -ExecutionPolicy Bypass -File packaging/windows/test-release-toolchain.ps1

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$Guard = Join-Path $PSScriptRoot 'release-toolchain.ps1'
. $Guard

$passed = 0
$failed = 0
function Check {
    param([string]$Name, [bool]$Condition, [string]$Detail = '')
    if ($Condition) {
        Write-Host "  ok   $Name"
        $script:passed++
    }
    else {
        Write-Host "  FAIL $Name"
        if ($Detail) { Write-Host "       $Detail" }
        $script:failed++
    }
}

function Refuses {
    param([string]$Name, [string[]]$CompilerOutput, [string]$ExpectedVersion = '1.100.1')
    try {
        Assert-ReleaseToolchain -ExpectedVersion $ExpectedVersion -CompilerOutput $CompilerOutput | Out-Null
        Check $Name $false "the guard accepted it"
    }
    catch {
        Check $Name $true $_.Exception.Message
    }
}

$msvc = @(
    'rustc 1.100.1 (20ddd0171 2026-11-25)'
    'binary: rustc'
    'commit-hash: 20ddd0171c26dbd2b8b6fdc73e0409a3dce9f3d'
    'commit-date: 2026-11-25'
    'host: x86_64-pc-windows-msvc'
    'release: 1.100.1'
    'LLVM version: 21.1.8'
)

$gnu = @(
    'rustc 1.100.1 (20ddd0171 2026-11-25)'
    'host: x86_64-pc-windows-gnu'
    'release: 1.100.1'
)

$wrongVersion = @(
    'rustc 1.95.0 (7f8b05e3e 2026-01-01)'
    'host: x86_64-pc-windows-msvc'
    'release: 1.95.0'
)

$noHost = @(
    'rustc 1.100.1 (20ddd0171 2026-11-25)'
    'release: 1.100.1'
)

$noVersion = @(
    'rustc 1.100.1 (20ddd0171 2026-11-25)'
    'host: x86_64-pc-windows-msvc'
)

Write-Host "=== the guard accepts the compiler the project needs ==="
try {
    # `$host` is a read-only automatic variable in PowerShell, so the
    # reported host is held under a name of its own.
    $hostTriple = Assert-ReleaseToolchain -ExpectedVersion '1.100.1' -CompilerOutput $msvc
    Check "the guard accepts the MSVC host on the pinned version" ($hostTriple -eq 'x86_64-pc-windows-msvc') $hostTriple
}
catch {
    Check "the guard accepts the MSVC host on the pinned version" $false $_.Exception.Message
}

Write-Host ""
Write-Host "=== the guard refuses everything else ==="
Refuses -Name "the guard refuses the GNU host" -CompilerOutput $gnu
Refuses -Name "the guard refuses another version" -CompilerOutput $wrongVersion
Refuses -Name "the guard refuses output with no host" -CompilerOutput $noHost
Refuses -Name "the guard refuses output with no version" -CompilerOutput $noVersion

Write-Host ""
Write-Host "=== the reader ==="
Check "the host is read from the compiler output" ((Get-RustcHost -CompilerOutput $msvc) -eq 'x86_64-pc-windows-msvc')
Check "the version is read from the compiler output" ((Get-RustcVersion -CompilerOutput $msvc) -eq '1.100.1')
Check "a missing host reads as nothing" ($null -eq (Get-RustcHost -CompilerOutput $noHost))
Check "a missing version reads as nothing" ($null -eq (Get-RustcVersion -CompilerOutput $noVersion))

Write-Host ""
Write-Host "$($passed + $failed) check(s), $passed passed, $failed failed"
if ($failed -gt 0) { exit 1 }
Write-Host "all checks passed"
exit 0

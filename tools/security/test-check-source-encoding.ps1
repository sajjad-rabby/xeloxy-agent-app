# Self-test for the source encoding gate.
#
# The gate is only worth running if it still fails on damaged text. This
# plants one file of each kind of damage in a throwaway repository and
# checks that the gate refuses exactly those files and accepts the clean
# one.
#
# Usage:  powershell -NoProfile -ExecutionPolicy Bypass -File tools/security/test-check-source-encoding.ps1

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Gate = Join-Path $PSScriptRoot 'check-source-encoding.ps1'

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

$scratch = Join-Path ([System.IO.Path]::GetTempPath()) ("xeloxy-encoding-test-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $scratch -Force | Out-Null

try {
    Write-Host "=== a throwaway repository with one file of each kind ==="

    Push-Location $scratch
    try {
        & git init --quiet . 2>&1 | Out-Null
        & git config user.email "test@xeloxy.invalid"
        & git config user.name "XELOXY Test"

        # A clean file.
        [System.IO.File]::WriteAllBytes(
            (Join-Path $scratch 'clean.txt'),
            [System.Text.Encoding]::UTF8.GetBytes("a clean file with an em dash - and a tab`there")
        )

        # A file with a NUL byte inside a string. The name is spelled out
        # in full because `nul` is a reserved device name on Windows, and a
        # file called `nul.txt` is the NUL device rather than a file.
        $nul = [System.Text.Encoding]::UTF8.GetBytes('value = "a' + [char]0 + 'b";')
        [System.IO.File]::WriteAllBytes((Join-Path $scratch 'with-nul.txt'), $nul)

        # A file with a byte sequence that is not valid UTF-8.
        [System.IO.File]::WriteAllBytes(
            (Join-Path $scratch 'invalid.txt'),
            [byte[]]@(0x61, 0xC3, 0x28, 0x62)
        )

        # A file with a replacement character.
        [System.IO.File]::WriteAllBytes(
            (Join-Path $scratch 'replacement.txt'),
            [System.Text.Encoding]::UTF8.GetBytes("a line with " + [char]0xFFFD + " in it")
        )

        & git add -A 2>&1 | Out-Null
    }
    finally {
        Pop-Location
    }

    Write-Host ""
    Write-Host "=== the gate refuses the damaged files ==="

    $output = & powershell -NoProfile -ExecutionPolicy Bypass -File $Gate -Repository $scratch 2>&1
    $exit = $LASTEXITCODE
    $text = ($output | Out-String)

    Check "the gate fails on a damaged tree" ($exit -eq 1) "exit $exit"
    Check "the gate names the file with the NUL byte" ($text -match 'with-nul\.txt')
    Check "the gate names the file with the invalid byte sequence" ($text -match 'invalid\.txt')
    Check "the gate names the file with the replacement character" ($text -match 'replacement\.txt')
    Check "the gate does not name the clean file" (-not ($text -match 'clean\.txt:'))

    Write-Host ""
    Write-Host "=== the gate accepts a clean tree ==="

    Remove-Item (Join-Path $scratch 'with-nul.txt') -Force
    Remove-Item (Join-Path $scratch 'invalid.txt') -Force
    Remove-Item (Join-Path $scratch 'replacement.txt') -Force
    Push-Location $scratch
    try { & git add -A 2>&1 | Out-Null } finally { Pop-Location }

    $output = & powershell -NoProfile -ExecutionPolicy Bypass -File $Gate -Repository $scratch 2>&1
    $exit = $LASTEXITCODE
    $text = ($output | Out-String)

    Check "the gate passes on a clean tree" ($exit -eq 0) "exit $exit"
    Check "the gate says the tree is clean" ($text -match 'clean UTF-8')
}
finally {
    Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "$($passed + $failed) check(s), $passed passed, $failed failed"
if ($failed -gt 0) { exit 1 }
Write-Host "all checks passed"
exit 0

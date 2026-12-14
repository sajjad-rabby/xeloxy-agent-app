# Self-test for the staged-secret scanner.
#
# The scanner is the repository's credential gate. A gate that quietly stops
# looking is worse than no gate, because it reports that everything is fine.
# This script proves the gate still looks: it plants a credential of each
# family in a throwaway repository, checks that the scanner refuses it, and
# checks that the scanner passes a clean file.
#
# Run it from anywhere:
#
#   tools/security/test-scan-staged-secrets.ps1
#
# It touches only a temporary directory. The real repository is never staged,
# committed or modified.
#
# Each planted credential is assembled from a prefix and a tail at run time.
# The file therefore holds no string that reads like a credential, so a
# platform-level secret scanner reading the repository text does not mistake
# this test for a leak. The assembled value is the shape the scanner has to
# recognise, with an obvious placeholder tail.

[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$scanner = Join-Path $PSScriptRoot 'scan-staged-secrets.ps1'
if (-not (Test-Path $scanner)) {
    throw "the scanner is missing: $scanner"
}

$failures = @()
$checks = 0

function Assert-True {
    param(
        [bool]$Condition,
        [string]$Message
    )
    $script:checks++
    if ($Condition) {
        Write-Output "  ok   $Message"
    }
    else {
        Write-Output "  FAIL $Message"
        $script:failures += $Message
    }
}

function New-ScratchRepository {
    $path = Join-Path ([System.IO.Path]::GetTempPath()) ("xeloxy-scanner-selftest-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $path | Out-Null
    git -C $path init --quiet
    if ($LASTEXITCODE -ne 0) {
        throw "could not create the scratch repository"
    }
    return $path
}

function Invoke-Scanner {
    param(
        [string]$Repository
    )
    $output = & powershell -NoProfile -ExecutionPolicy Bypass -File $scanner -Repository $Repository 2>&1
    return [pscustomobject]@{
        ExitCode = $LASTEXITCODE
        Text = ($output | Out-String)
    }
}

# Each case is a credential family the scanner claims to recognise. The parts
# are joined at run time to build the planted value; none of them is a
# credential on its own.
$cases = @(
    @{
        Name = 'NVIDIA API key'
        File = 'nv.rs'
        Parts = @(
            'const KEY: &str = "nvapi-'
            'XELOXYFIXTURE0123456789abcdefghijklmnopqrstuvwxyz'
            '";'
        )
    },
    @{
        Name = 'OpenAI-style secret key'
        File = 'sk.rs'
        Parts = @(
            'const KEY: &str = "sk-'
            'XELOXYFIXTURE0123456789abcdefghijklmnopqrstuvwxyz'
            '";'
        )
    },
    @{
        Name = 'GitHub personal access token'
        File = 'gh.rs'
        Parts = @(
            'const KEY: &str = "ghp_'
            'XELOXYFIXTURE0123456789abcdefghijklmnopqrstuvwxyz'
            '";'
        )
    },
    @{
        Name = 'Slack bot token'
        File = 'slack_bot.rs'
        Parts = @(
            'const KEY: &str = "xoxb-'
            '123456789012-987654321098-'
            'aBcDeFgHiJkLmNoPqRsTuVwX'
            '";'
        )
    },
    @{
        Name = 'Slack app-level token'
        File = 'slack_app.rs'
        Parts = @(
            'const KEY: &str = "xapp-1-'
            'aBcDeFgHiJkLmNoPqRsTuVwXyZ012345'
            '";'
        )
    },
    @{
        Name = 'Private key block'
        File = 'key.rs'
        Parts = @(
            '-----BEGIN '
            'RSA '
            'PRIVATE '
            'KEY-----'
            "`nnot-a-real-key`n"
            '-----END '
            'RSA '
            'PRIVATE '
            'KEY-----'
        )
    }
)

foreach ($case in $cases) {
    Write-Output "case: $($case.Name)"
    $scratch = New-ScratchRepository
    try {
        $planted = $case.Parts -join ''
        $path = Join-Path $scratch $case.File
        Set-Content -LiteralPath $path -Value $planted -Encoding UTF8
        git -C $scratch add -A
        if ($LASTEXITCODE -ne 0) {
            throw "could not stage the planted file"
        }

        $result = Invoke-Scanner -Repository $scratch
        Assert-True ($result.ExitCode -eq 1) "$($case.Name): the scanner fails on a planted credential"
        Assert-True ($result.Text -like "*$($case.Name)*") "$($case.Name): the scanner names the rule it broke"

        # The same file without the credential must pass, so the scanner is
        # reporting the credential and not the file.
        Set-Content -LiteralPath $path -Value 'const KEY: &str = "not-a-credential";' -Encoding UTF8
        git -C $scratch add -A
        $clean = Invoke-Scanner -Repository $scratch
        Assert-True ($clean.ExitCode -eq 0) "$($case.Name): the scanner passes the same file without the credential"
    }
    finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Output ""
Write-Output "an empty repository has nothing to scan and must not fail"
$empty = New-ScratchRepository
try {
    $result = Invoke-Scanner -Repository $empty
    Assert-True ($result.ExitCode -eq 0) 'an empty repository passes'
}
finally {
    Remove-Item -LiteralPath $empty -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Output ""
if ($failures.Count -gt 0) {
    Write-Output "$($failures.Count) of $checks checks failed:"
    foreach ($failure in $failures) {
        Write-Output "  $failure"
    }
    exit 1
}

Write-Output "all $checks checks passed"
exit 0

# Scan what is about to be committed for credentials.
#
# The scan reads the *staged* content of every file, not the working tree,
# so a key that is still in an unstaged edit is not reported and a key that
# was staged is always reported. It is a gate, not a formatter: it prints
# every finding with its file and line and then fails.
#
# Run it from the repository root:
#
#   tools/security/scan-staged-secrets.ps1
#
# It takes no arguments on purpose. The set of patterns is the policy, and
# the policy belongs in one file that a reviewer can read.

param(
    # Report the findings and set a non-zero exit code without reading the
    # staged content. Used to check the scanner itself.
    [switch]$WhatIfOnly,

    # The repository to scan. It defaults to the one this script lives in.
    # The self-test points it at a throwaway repository, so the gate can be
    # proved to fail on a planted credential without planting one in the
    # real tree.
    [string]$Repository = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repository = if ($Repository) {
    (Resolve-Path $Repository).Path
}
else {
    (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
Push-Location $repository
try {
    # The named patterns are the ones that matter for this project and the
    # providers it talks to. Each one is a regular expression and a sentence
    # saying what it means.
    $patterns = @(
        @{
            Name = 'NVIDIA API key'
            Pattern = 'nvapi-[A-Za-z0-9_\-]{20,}'
            Note = 'a provider key belongs in the vault, never in the repository'
        },
        @{
            Name = 'OpenAI-style secret key'
            Pattern = '\bsk-[A-Za-z0-9_\-]{20,}'
            Note = 'a provider key belongs in the vault, never in the repository'
        },
        @{
            Name = 'Google API key'
            Pattern = '\bAIza[0-9A-Za-z_\-]{35}'
            Note = 'a provider key belongs in the vault, never in the repository'
        },
        @{
            Name = 'AWS access key id'
            Pattern = '\bAKIA[0-9A-Z]{16}'
            Note = 'a cloud credential belongs in the environment, never in the repository'
        },
        @{
            Name = 'GitHub personal access token'
            Pattern = '\bgh[pousr]_[A-Za-z0-9]{30,}'
            Note = 'a repository token belongs in the credential store, never in the repository'
        },
        @{
            Name = 'GitHub fine-grained token'
            Pattern = '\bgithub_pat_[A-Za-z0-9_]{50,}'
            Note = 'a repository token belongs in the credential store, never in the repository'
        },
        @{
            Name = 'Private key block'
            Pattern = '-----BEGIN (RSA |EC |OPENSSH |PGP )?PRIVATE KEY-----'
            Note = 'a private key belongs outside the repository'
        },
        @{
            Name = 'Bearer credential with a value'
            Pattern = '(?i)\bauthorization\s*[:=]\s*["'']?Bearer\s+[A-Za-z0-9._\-]{16,}'
            Note = 'the bridge bearer is handed over in the runtime environment, never in a file'
        },
        @{
            Name = 'Bridge token assigned in a file'
            Pattern = 'XELOXY_COMPUTER_BRIDGE_TOKEN\s*[:=]\s*["''][^"'']{8,}'
            Note = 'the bridge bearer is drawn fresh for each launch and handed over in the environment'
        },
        @{
            Name = 'Store product secret'
            Pattern = '\b[0-9A-Za-z]{22}=='
            Note = 'a store credential belongs outside the repository'
        }
        @{
            # The shape of a real Slack bot token: `xoxb-`, two numeric
            # blocks and a 24-character tail. The test fixtures spell
            # `xoxb-mock-token` and do not match, so the rule can stay exact
            # instead of banning the word.
            Name = 'Slack bot token'
            Pattern = '\bxoxb-[0-9]{10,13}-[0-9]{10,13}-[A-Za-z0-9]{24}'
            Note = 'a Slack credential belongs in the vault, never in the repository'
        }
        @{
            # A Slack app-level token: `xapp-`, one digit, then the tail.
            Name = 'Slack app-level token'
            Pattern = '\bxapp-[0-9]-[A-Za-z0-9]{10,}'
            Note = 'a Slack credential belongs in the vault, never in the repository'
        }
    )

    # Files that are allowed to hold the words the patterns look for
    # without holding a secret. The scanner's own source is here because it
    # has to spell the patterns out. Its self-test assembles the credentials
    # it plants at run time, so it does not need to be allowed here.
    $allowed = @(
        'tools/security/scan-staged-secrets.ps1'
    )

    $staged = @(git diff --cached --name-only --diff-filter=ACMR)
    if ($staged.Count -eq 0) {
        Write-Output 'nothing is staged, so there is nothing to scan'
        exit 0
    }

    $findings = @()
    foreach ($path in $staged) {
        $normalized = $path -replace '\\', '/'
        if ($allowed -contains $normalized) {
            continue
        }
        # A file that was deleted cannot carry a secret into the commit.
        # `git cat-file -e` prints nothing, so only its exit code says
        # whether the path exists in the index. Testing the output instead
        # would skip every file, and the gate would pass on anything.
        git cat-file -e ":$path" 2>$null
        if ($LASTEXITCODE -ne 0) {
            continue
        }
        $content = git show ":$path" 2>$null
        if ($LASTEXITCODE -ne 0) {
            continue
        }
        $lines = $content -split "`n"
        for ($index = 0; $index -lt $lines.Count; $index++) {
            $line = $lines[$index]
            foreach ($rule in $patterns) {
                if ($line -match $rule.Pattern) {
                    $findings += [pscustomobject]@{
                        File = $normalized
                        Line = $index + 1
                        Rule = $rule.Name
                        Note = $rule.Note
                    }
                }
            }
        }
    }

    if ($findings.Count -eq 0) {
        Write-Output "scanned $($staged.Count) staged file(s): no credential was found"
        exit 0
    }

    Write-Output "scanned $($staged.Count) staged file(s): $($findings.Count) finding(s)"
    foreach ($finding in $findings) {
        Write-Output ("{0}:{1}: {2} - {3}" -f $finding.File, $finding.Line, $finding.Rule, $finding.Note)
    }
    if (-not $WhatIfOnly) {
        Write-Output 'the staged content holds something that looks like a credential; nothing was committed'
    }
    exit 1
}
finally {
    Pop-Location
}

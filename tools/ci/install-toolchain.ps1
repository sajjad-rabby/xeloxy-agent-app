# Install and prove the toolchain the CI build uses.
#
# The repository pins the compiler version in `rust-toolchain.toml`. This
# script reads that pin, installs the exact MSVC toolchain, selects it, and
# then proves that the compiler which answers is the MSVC one.
#
# The host has to be pinned here rather than in `rust-toolchain.toml`
# because some rustup versions refuse to parse a channel that carries a
# target tuple ("target tuple in channel name"), and because a machine
# whose rustup defaults to the GNU host would otherwise silently build the
# Windows resources with the GNU compiler.
#
# It is a script rather than a block inside the workflow so it can be run
# and tested on a developer machine exactly as CI runs it.

[CmdletBinding()]
param(
    # The repository root. Defaults to the parent of this script's folder.
    [string]$RepositoryRoot
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if ([string]::IsNullOrWhiteSpace($RepositoryRoot)) {
    $RepositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
Push-Location $RepositoryRoot
try {
    $toolchainFile = Join-Path $RepositoryRoot 'rust-toolchain.toml'
    if (-not (Test-Path -LiteralPath $toolchainFile)) {
        throw "rust-toolchain.toml was not found at $toolchainFile"
    }

    Write-Host "[XELOXY] rustup version"
    rustup --version
    Write-Host "[XELOXY] rustup state"
    rustup show

    # The pin is read out of the toolchain file, so there is one place to
    # move it and the workflow cannot drift away from the repository.
    #
    # The capture groups are read by number rather than by name: a named
    # group is looked up through PowerShell's collection adapter, which can
    # fall back to the integer indexer and fail on the name.
    $pinLine = Select-String -Path $toolchainFile -Pattern '^\s*channel\s*=\s*"([^"]+)"' |
        Select-Object -First 1
    if ($null -eq $pinLine) {
        throw 'rust-toolchain.toml has no channel to read.'
    }
    $channel = $pinLine.Matches[0].Groups[1].Value
    if ([string]::IsNullOrWhiteSpace($channel)) {
        throw 'rust-toolchain.toml has an empty channel.'
    }

    $hostTriple = 'x86_64-pc-windows-msvc'
    $toolchain = "$channel-$hostTriple"
    Write-Host "[XELOXY] pinning $toolchain"

    rustup toolchain install $toolchain --profile minimal --component rustfmt --component clippy --target wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) {
        throw "rustup could not install $toolchain."
    }

    # A directory override outranks rust-toolchain.toml, so this is what
    # actually selects the compiler for the build.
    rustup override set $toolchain
    if ($LASTEXITCODE -ne 0) {
        throw "rustup could not select $toolchain for this repository."
    }

    Write-Host "[XELOXY] active toolchain"
    rustup show active-toolchain

    $compilerInfo = rustc -vV
    $compilerInfo | Write-Host
    $hostLine = $compilerInfo | Select-String -Pattern '^host:\s*(\S+)' | Select-Object -First 1
    if ($null -eq $hostLine) {
        throw 'rustc did not report its host triple.'
    }
    $reportedHost = $hostLine.Matches[0].Groups[1].Value
    if ($reportedHost -ne $hostTriple) {
        throw "XELOXY needs the MSVC host toolchain ($hostTriple), but rustc reports $reportedHost. Set the rustup default host with: rustup set default-host $hostTriple"
    }

    $versionLine = $compilerInfo | Select-String -Pattern '^release:\s*(\S+)' | Select-Object -First 1
    $reportedVersion = if ($null -eq $versionLine) { 'unknown' } else { $versionLine.Matches[0].Groups[1].Value }
    if ($reportedVersion -ne $channel) {
        throw "rust-toolchain.toml pins $channel but rustc reports $reportedVersion."
    }

    Write-Host "[XELOXY] toolchain ready: rustc $reportedVersion ($reportedHost)" -ForegroundColor Green
}
finally {
    Pop-Location
}

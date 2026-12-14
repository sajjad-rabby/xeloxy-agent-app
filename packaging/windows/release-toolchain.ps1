# Check the compiler that is about to build a release.
#
# The repository pins the toolchain *version* in `rust-toolchain.toml`. The
# *host* cannot be pinned there, because some rustup versions refuse a
# channel that carries a target tuple. The host is therefore pinned by a
# rustup directory override, which `tools/ci/install-toolchain.ps1` sets
# for a checkout.
#
# CI checks the host. A release is not built by CI: it is staged on a
# release machine by `packaging/windows/build-release.ps1`, by hand. If the
# override is not set on that machine, the bare channel resolves against
# whatever host the machine defaults to, and on Windows that can be the
# GNU one - which cannot produce the resource objects the installer
# carries, and which links a different runtime.
#
# This is the same check, for that path. It is a function rather than a
# block of script so that it can be tested on a machine that has only one
# compiler installed.
#
# Dot-source it and call Assert-ReleaseToolchain.

function Get-RustcHost {
    <#
    .SYNOPSIS
    Read the host triple out of `rustc -vV` output.

    .PARAMETER CompilerOutput
    The lines the compiler printed. When it is empty the compiler is
    asked.
    #>
    [CmdletBinding()]
    param(
        [string[]]$CompilerOutput = @()
    )

    $lines = @($CompilerOutput)
    if ($lines.Count -eq 0) {
        $lines = @(rustc -vV 2>&1 | ForEach-Object { $_.ToString() })
    }

    $hostLine = $lines | Select-String -Pattern '^host:\s*(\S+)' | Select-Object -First 1
    if ($null -eq $hostLine) { return $null }
    return $hostLine.Matches[0].Groups[1].Value
}

function Get-RustcVersion {
    <#
    .SYNOPSIS
    Read the release version out of `rustc -vV` output.
    #>
    [CmdletBinding()]
    param(
        [string[]]$CompilerOutput = @()
    )

    $lines = @($CompilerOutput)
    if ($lines.Count -eq 0) {
        $lines = @(rustc -vV 2>&1 | ForEach-Object { $_.ToString() })
    }

    $versionLine = $lines | Select-String -Pattern '^release:\s*(\S+)' | Select-Object -First 1
    if ($null -eq $versionLine) { return $null }
    return $versionLine.Matches[0].Groups[1].Value
}

function Assert-ReleaseToolchain {
    <#
    .SYNOPSIS
    Fail unless the compiler that will build the release is the pinned
    version on the expected host.

    .PARAMETER ExpectedVersion
    The version the repository pins. When it is empty the version is not
    checked.

    .PARAMETER ExpectedHost
    The host triple the release needs.

    .PARAMETER CompilerOutput
    The lines `rustc -vV` printed. A self-test passes these in; in use
    the compiler is asked.
    #>
    [CmdletBinding()]
    param(
        [string]$ExpectedVersion = '',
        [string]$ExpectedHost = 'x86_64-pc-windows-msvc',
        [string[]]$CompilerOutput = @()
    )

    $reportedHost = Get-RustcHost -CompilerOutput $CompilerOutput
    if ([string]::IsNullOrWhiteSpace($reportedHost)) {
        throw "rustc did not report its host triple. XELOXY needs the MSVC host toolchain ($ExpectedHost); run tools/ci/install-toolchain.ps1 to select it."
    }
    if ($reportedHost -ne $ExpectedHost) {
        throw "XELOXY needs the MSVC host toolchain ($ExpectedHost), but rustc reports $reportedHost. Run tools/ci/install-toolchain.ps1 to select it, or set the rustup default host with: rustup set default-host $ExpectedHost"
    }

    if (-not [string]::IsNullOrWhiteSpace($ExpectedVersion)) {
        $reportedVersion = Get-RustcVersion -CompilerOutput $CompilerOutput
        if ([string]::IsNullOrWhiteSpace($reportedVersion)) {
            throw "rustc did not report its release version. XELOXY pins $ExpectedVersion; run tools/ci/install-toolchain.ps1 to install it."
        }
        if ($reportedVersion -ne $ExpectedVersion) {
            throw "XELOXY pins $ExpectedVersion but rustc reports $reportedVersion. Run tools/ci/install-toolchain.ps1 to install the pinned toolchain."
        }
    }

    return $reportedHost
}

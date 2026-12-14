# Where cargo writes its build output, and how to read a built program.
#
# Cargo writes every program to <target directory>/<profile>. A script that
# reads a built program has to read it from the directory cargo actually
# wrote to. When it reads a different directory it stages whatever was built
# last into that directory, calls it a release, and the release does not
# match the source it was cut from.
#
# The target directory is CARGO_TARGET_DIR when that is set, because that is
# how a build machine or a CI runner keeps its build cache away from the
# source tree. A relative value is resolved against the repository root,
# which is where cargo resolves it too. Otherwise it is <repository>/target.

function Get-CargoTargetRoot {
    param([Parameter(Mandatory = $true)][string]$RepoRoot)

    $target = $env:CARGO_TARGET_DIR
    if ([string]::IsNullOrWhiteSpace($target)) {
        $target = Join-Path $RepoRoot "target"
    }
    elseif (-not [System.IO.Path]::IsPathRooted($target)) {
        $target = Join-Path $RepoRoot $target
    }
    return [System.IO.Path]::GetFullPath($target)
}

# The folder release-profile programs are written to.
function Get-CargoProgramFolder {
    param([Parameter(Mandatory = $true)][string]$RepoRoot)
    return (Join-Path (Get-CargoTargetRoot $RepoRoot) "release")
}

# The path of one built program.
function Get-CargoProgramPath {
    param(
        [Parameter(Mandatory = $true)][string]$RepoRoot,
        [Parameter(Mandatory = $true)][string]$Program
    )
    return (Join-Path (Get-CargoProgramFolder $RepoRoot) $Program)
}

# Whether a built program carries a piece of text.
#
# A release program carries the version it was built at, so a program that
# does not carry the version it claims is a program from another build. The
# text is looked for in both the single-byte and the wide encoding, because
# a Windows program may hold either.
function Test-ProgramContainsText {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Text
    )
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }

    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $single = [System.Text.Encoding]::ASCII.GetString($bytes)
    if ($single.Contains($Text)) { return $true }

    $even = $bytes.Length - ($bytes.Length % 2)
    if ($even -gt 0) {
        $wide = [System.Text.Encoding]::Unicode.GetString($bytes, 0, $even)
        if ($wide.Contains($Text)) { return $true }
    }
    return $false
}

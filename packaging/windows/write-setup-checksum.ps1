param(
  [Parameter()]
  # A release version, or a pre-release version such as `0.1.2-beta.1`.
  [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z][0-9A-Za-z.-]*)?$')]
  [string]$Version = "0.1.2-beta.1",

  [Parameter()]
  [string]$ReleaseRoot = "E:\XELOXY-Rust\release"
)

# Write the checksum sidecar for one setup, in the same shape as the
# published `0.1.0` sidecar.
#
# The sidecar is a plain file with the SHA-256 and the file name, separated
# by two spaces. It is written next to the setup so a person can check the
# download with one command.

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$setupName = "XELOXY-Setup-$Version-x64.exe"
$setup = Join-Path $ReleaseRoot $setupName
if (-not (Test-Path -LiteralPath $setup -PathType Leaf)) {
  throw "the setup was not found: $setup"
}

$hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
$sidecar = Join-Path $ReleaseRoot "$setupName.sha256"
[System.IO.File]::WriteAllText(
  $sidecar,
  "$hash  $setupName`n",
  (New-Object System.Text.UTF8Encoding($false))
)

Write-Host "setup:   $setup"
Write-Host "size:    $((Get-Item -LiteralPath $setup).Length)"
Write-Host "sha256:  $hash"
Write-Host "sidecar: $sidecar"

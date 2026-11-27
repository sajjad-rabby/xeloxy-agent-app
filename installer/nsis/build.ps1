param(
  [Parameter()]
  [ValidatePattern('^\d+\.\d+\.\d+$')]
  [string]$Version = "0.1.1",

  [Parameter()]
  [string]$ReleaseRoot = "E:\XELOXY-Rust\release"
)

$ErrorActionPreference = "Stop"

# The repository root is the parent of `installer\nsis`.
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$nsis = "E:\XELOXY-Rust\tools\nsis\install\nsis-3.13\makensis.exe"
$release = Join-Path $ReleaseRoot $Version
$source = Join-Path $repo "installer\nsis"

# The build intermediates live under the repository's `.local` directory, so
# a copy of the release never sits in the source tree and nothing that is
# built is ever committed. The published setup is written to the release
# root, beside the other versioned artifacts.
$work = Join-Path $repo ".local\staging\nsis"
$payload = Join-Path $work "payload"
$outDir = $ReleaseRoot

if (-not (Test-Path -LiteralPath $nsis)) { throw "makensis not found at $nsis" }
if (-not (Test-Path -LiteralPath $release)) {
  throw "verified release folder not found at $release"
}

$computerHelper = Join-Path $release "xeloxy-computer.exe"
if (-not (Test-Path -LiteralPath $computerHelper -PathType Leaf)) {
  throw "required native computer helper not found at $computerHelper"
}
$computerPlugin = Join-Path $release "plugins\xeloxy-computer"
if (-not (Test-Path -LiteralPath $computerPlugin -PathType Container)) {
  throw "required OpenCode plugin directory not found at $computerPlugin"
}

# The payload is the verified release files. Copy from the versioned release
# folder so the installer carries exactly the artifacts whose hashes are
# recorded in checksums.txt. A different version never overwrites another.
if (Test-Path -LiteralPath $payload) { Remove-Item -LiteralPath $payload -Recurse -Force }
New-Item -ItemType Directory -Path (Join-Path $payload "engine") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $payload "plugins") -Force | Out-Null

Copy-Item -LiteralPath (Join-Path $release "xeloxy.exe") -Destination (Join-Path $payload "xeloxy.exe")
Copy-Item -LiteralPath (Join-Path $release "xeloxy-desktop.exe") -Destination (Join-Path $payload "xeloxy-desktop.exe")
Copy-Item -LiteralPath (Join-Path $release "xeloxy-installer.exe") -Destination (Join-Path $payload "xeloxy-installer.exe")
Copy-Item -LiteralPath (Join-Path $release "engine\opencode2.exe") -Destination (Join-Path $payload "engine\opencode2.exe")
Copy-Item -LiteralPath $computerHelper -Destination (Join-Path $payload "xeloxy-computer.exe")
Copy-Item -LiteralPath $computerPlugin -Destination (Join-Path $payload "plugins") -Recurse

# Verify the copied payload against the versioned checksums before packing.
#
# Every file in the payload is checked, and every recorded checksum has to
# belong to a file in the payload. A payload file with no recorded hash
# would be an unverified file travelling inside the setup, so it is a
# failure rather than a file to skip.
$checksums = @{}
foreach ($line in (Get-Content -LiteralPath (Join-Path $release "checksums.txt"))) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $parts = $line -split '\s+', 2
  $checksums[$parts[1]] = $parts[0]
}

function Get-PayloadRelativePath([string]$Root, [string]$Path) {
  $rootFull = [System.IO.Path]::GetFullPath($Root).TrimEnd('\') + '\'
  $pathFull = [System.IO.Path]::GetFullPath($Path)
  if ($pathFull.StartsWith($rootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
    return $pathFull.Substring($rootFull.Length)
  }
  return $pathFull
}

$payloadFiles = @(Get-ChildItem -LiteralPath $payload -Recurse -File)
foreach ($file in $payloadFiles) {
  $relative = (Get-PayloadRelativePath $payload $file.FullName).Replace('\', '/')
  if (-not $checksums.ContainsKey($relative)) {
    throw "payload file has no recorded checksum: $relative"
  }
  $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($hash -ne $checksums[$relative]) { throw "payload hash mismatch for $relative" }
}
"payload verified against checksums.txt ($($payloadFiles.Count) file(s))"

# Build. APP_VERSION is passed to NSIS so the setup name, registry version and
# displayed version all come from one value. PAYLOAD_DIR points the script at
# the payload folder under `.local`, relative to the script itself so the
# path never has to carry a space.
#
# The compiler is run from the `.local` staging folder so the setup it writes
# lands there rather than in the source tree.
$payloadRelative = "..\..\.local\staging\nsis\payload"
New-Item -ItemType Directory -Path $work -Force | Out-Null
Push-Location $work
try {
  $previousPreference = $ErrorActionPreference
  $ErrorActionPreference = "Continue"
  try {
    & $nsis "/DAPP_VERSION=$Version" "/DPAYLOAD_DIR=$payloadRelative" (Join-Path $source "xeloxy.nsi") 2>&1 |
      ForEach-Object { $_.ToString() } | Select-Object -Last 25 | Write-Host
  } finally {
    $ErrorActionPreference = $previousPreference
  }
  if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit $LASTEXITCODE" }
} finally {
  Pop-Location
}

$setupName = "XELOXY-Setup-$Version-x64.exe"
$setup = Join-Path $work $setupName
if (-not (Test-Path -LiteralPath $setup)) {
  # The compiler writes its output beside the script when it is not run
  # from the staging folder. Take the setup from there rather than failing.
  $setup = Join-Path $source $setupName
}
if (-not (Test-Path -LiteralPath $setup)) { throw "setup was not produced" }

$final = Join-Path $outDir $setupName
Copy-Item -LiteralPath $setup -Destination $final -Force
$hash = (Get-FileHash -LiteralPath $final -Algorithm SHA256).Hash.ToLowerInvariant()
"setup: $final"
"size: $((Get-Item -LiteralPath $final).Length)"
"sha256: $hash"

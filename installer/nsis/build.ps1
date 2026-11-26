param(
  [Parameter()]
  [ValidatePattern('^\d+\.\d+\.\d+$')]
  [string]$Version = "0.1.1"
)

$ErrorActionPreference = "Stop"

$repo = "E:\Xeloxy Agent APP"
$nsis = "E:\XELOXY-Rust\tools\nsis\install\nsis-3.13\makensis.exe"
$releaseRoot = "E:\XELOXY-Rust\release"
$release = Join-Path $releaseRoot $Version
$source = Join-Path $repo "installer\nsis"
$payload = Join-Path $source "payload"
$outDir = $releaseRoot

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
$checksums = Get-Content -LiteralPath (Join-Path $release "checksums.txt")
foreach ($line in $checksums) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $parts = $line -split '\s+', 2
  $hash = (Get-FileHash -LiteralPath (Join-Path $payload $parts[1]) -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($hash -ne $parts[0]) { throw "payload hash mismatch for $($parts[1])" }
}
"payload verified against checksums.txt"

# Build. APP_VERSION is passed to NSIS so the setup name, registry version and
# displayed version all come from one value.
Push-Location $source
try {
  & $nsis "/DAPP_VERSION=$Version" (Join-Path $source "xeloxy.nsi") 2>&1 | Select-Object -Last 25
  if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit $LASTEXITCODE" }
} finally {
  Pop-Location
}

$setupName = "XELOXY-Setup-$Version-x64.exe"
$setup = Join-Path $source $setupName
if (-not (Test-Path -LiteralPath $setup)) { throw "setup was not produced" }

$final = Join-Path $outDir $setupName
Copy-Item -LiteralPath $setup -Destination $final -Force
$hash = (Get-FileHash -LiteralPath $final -Algorithm SHA256).Hash.ToLowerInvariant()
"setup: $final"
"size: $((Get-Item -LiteralPath $final).Length)"
"sha256: $hash"

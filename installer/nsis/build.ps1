$ErrorActionPreference = "Stop"

$repo = "E:\Xeloxy Agent APP"
$nsis = "E:\XELOXY-Rust\tools\nsis\install\nsis-3.13\makensis.exe"
$release = "E:\XELOXY-Rust\release\0.1.0"
$source = Join-Path $repo "installer\nsis"
$payload = Join-Path $source "payload"
$outDir = "E:\XELOXY-Rust\release"

if (-not (Test-Path -LiteralPath $nsis)) { throw "makensis not found at $nsis" }

# The payload is the verified release files. Copy from the published release
# folder so the installer carries exactly the artifacts whose hashes are
# recorded in checksums.txt.
if (Test-Path -LiteralPath $payload) { Remove-Item -LiteralPath $payload -Recurse -Force }
New-Item -ItemType Directory -Path (Join-Path $payload "engine") -Force | Out-Null

Copy-Item -LiteralPath (Join-Path $release "xeloxy.exe") -Destination (Join-Path $payload "xeloxy.exe")
Copy-Item -LiteralPath (Join-Path $release "xeloxy-desktop.exe") -Destination (Join-Path $payload "xeloxy-desktop.exe")
Copy-Item -LiteralPath (Join-Path $release "xeloxy-installer.exe") -Destination (Join-Path $payload "xeloxy-installer.exe")
Copy-Item -LiteralPath (Join-Path $release "engine\opencode2.exe") -Destination (Join-Path $payload "engine\opencode2.exe")

# Verify the copied payload against the published checksums before packing.
$checksums = Get-Content -LiteralPath (Join-Path $release "checksums.txt")
foreach ($line in $checksums) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $parts = $line -split '\s+', 2
  $hash = (Get-FileHash -LiteralPath (Join-Path $payload $parts[1]) -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($hash -ne $parts[0]) { throw "payload hash mismatch for $($parts[1])" }
}
"payload verified against checksums.txt"

# Build.
Push-Location $source
try {
  & $nsis (Join-Path $source "xeloxy.nsi") 2>&1 | Select-Object -Last 25
  if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit $LASTEXITCODE" }
} finally {
  Pop-Location
}

$setup = Join-Path $source "XELOXY-Setup-0.1.0-x64.exe"
if (-not (Test-Path -LiteralPath $setup)) { throw "setup was not produced" }

$final = Join-Path $outDir "XELOXY-Setup-0.1.0-x64.exe"
Copy-Item -LiteralPath $setup -Destination $final -Force
$hash = (Get-FileHash -LiteralPath $final -Algorithm SHA256).Hash.ToLowerInvariant()
"setup: $final"
"size: $((Get-Item -LiteralPath $final).Length)"
"sha256: $hash"

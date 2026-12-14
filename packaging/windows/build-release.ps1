param(
  [Parameter()]
  # A release version, or a pre-release version such as `0.1.2-beta.1`.
  # The pattern keeps the folder name and the setup's name in step, so a
  # version that cannot be a file name never reaches the build.
  [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z][0-9A-Za-z.-]*)?$')]
  [string]$Version = "0.1.2-beta.1",

  [Parameter()]
  [string]$EngineSource = "E:\XELOXY-Rust\release\0.1.0\engine\opencode2.exe"
)

# Builds one immutable XELOXY release folder on E:.
#
# The folder is the single source for the NSIS payload. It contains the
# four application programs, the pinned OpenCode engine, the OpenCode computer
# plugin, and SHA-256 checksums for every file. A published version is never
# overwritten by this script.

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$ReleaseRoot = "E:\XELOXY-Rust\release"
$Stage = Join-Path $ReleaseRoot $Version

# Reuse the toolchain that is already installed on E:.
$env:RUSTUP_HOME = "E:\Rust\rustup"
$env:CARGO_HOME = "E:\Rust\cargo"
$env:Path = "E:\Rust\mingw64\mingw64\bin;E:\Rust\cargo\bin;$env:Path"

# A published version is never overwritten by this script.
#
# The rule is about the *published* folder, not about the name. A folder
# that holds files is a release that has been staged or published, and it
# is refused. A folder that is empty holds nothing — it is the leftover of
# an attempt that was cleaned up, or a shell a process is still holding —
# and it is safe to stage into.
if (Test-Path -LiteralPath $Stage) {
  $existing = @(Get-ChildItem -LiteralPath $Stage -Force -ErrorAction SilentlyContinue)
  if ($existing.Count -gt 0) {
    throw "release folder already exists and is immutable: $Stage"
  }
  Write-Host "[XELOXY] the release folder exists and is empty; it will be staged into: $Stage" -ForegroundColor Yellow
}
if (-not (Test-Path -LiteralPath $EngineSource -PathType Leaf)) {
  throw "pinned engine not found: $EngineSource"
}

$PluginSource = Join-Path $RepoRoot "plugins\xeloxy-computer"
if (-not (Test-Path -LiteralPath $PluginSource -PathType Container)) {
  throw "required OpenCode plugin directory not found: $PluginSource"
}

# The executable version, the desktop bundle version, and the release folder
# name are one value. A mismatch would produce an installer whose registry
# version disagrees with the program it installs.
$workspaceText = Get-Content -LiteralPath (Join-Path $RepoRoot "Cargo.toml") -Raw
$workspaceMatch = [regex]::Match(
  $workspaceText,
  '(?m)^\[workspace\.package\]\s*(?:(?!^\[).)*?^version\s*=\s*"([^"]+)"',
  [System.Text.RegularExpressions.RegexOptions]::Singleline
)
if (-not $workspaceMatch.Success) { throw "workspace package version was not found" }
$workspaceVersion = $workspaceMatch.Groups[1].Value
if ($workspaceVersion -ne $Version) {
  throw "Cargo workspace version $workspaceVersion does not match release version $Version"
}

$tauriConfig = Get-Content -LiteralPath (Join-Path $RepoRoot "crates\xeloxy-desktop\tauri.conf.json") -Raw | ConvertFrom-Json
if ([string]$tauriConfig.version -ne $Version) {
  throw "desktop bundle version $($tauriConfig.version) does not match release version $Version"
}

Push-Location $RepoRoot
try {
  Write-Host "[XELOXY] building release $Version..." -ForegroundColor Cyan
  # Cargo writes its progress to stderr. Under `Stop` a native command that
  # writes to stderr is treated as a terminating error, so the build would
  # end at the first "Compiling" line. The preference is lowered for the
  # build and the exit code is what decides whether it worked.
  $previousPreference = $ErrorActionPreference
  $ErrorActionPreference = "Continue"
  try {
    & cargo build --release -p xeloxy -p xeloxy-desktop -p xeloxy-installer -p xeloxy-computer 2>&1 |
      ForEach-Object { $_.ToString() } | Write-Host
  } finally {
    $ErrorActionPreference = $previousPreference
  }
  if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
} finally {
  Pop-Location
}

$required = @(
  @{ Source = "target\release\xeloxy.exe"; Name = "xeloxy.exe" },
  @{ Source = "target\release\xeloxy-desktop.exe"; Name = "xeloxy-desktop.exe" },
  @{ Source = "target\release\xeloxy-installer.exe"; Name = "xeloxy-installer.exe" },
  @{ Source = "target\release\xeloxy-computer.exe"; Name = "xeloxy-computer.exe" }
)
foreach ($item in $required) {
  $source = Join-Path $RepoRoot $item.Source
  if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
    throw "release binary missing: $source"
  }
}

# The path of a file inside the release folder, relative to the folder.
#
# `[System.IO.Path]::GetRelativePath` is not available in the Windows
# PowerShell that ships with Windows, so the path is made relative here.
# The comparison is on the full path, so a file outside the folder is
# reported by its own name rather than silently given a wrong relative path.
function Get-ReleaseRelativePath([string]$Root, [string]$Path) {
  $rootFull = [System.IO.Path]::GetFullPath($Root).TrimEnd('\') + '\'
  $pathFull = [System.IO.Path]::GetFullPath($Path)
  if ($pathFull.StartsWith($rootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
    return $pathFull.Substring($rootFull.Length)
  }
  return $pathFull
}

New-Item -ItemType Directory -Path (Join-Path $Stage "engine") -Force | Out-Null
foreach ($item in $required) {
  Copy-Item -LiteralPath (Join-Path $RepoRoot $item.Source) -Destination (Join-Path $Stage $item.Name)
}
Copy-Item -LiteralPath $EngineSource -Destination (Join-Path $Stage "engine\opencode2.exe")

# The helper stays beside the application executable because that is where
# the production adapter looks for it. The plugin is copied as a directory
# because OpenCode loads the whole plugin package from disk.
New-Item -ItemType Directory -Path (Join-Path $Stage "plugins") -Force | Out-Null
Copy-Item -LiteralPath $PluginSource -Destination (Join-Path $Stage "plugins") -Recurse

$files = Get-ChildItem -LiteralPath $Stage -Recurse -File | Sort-Object FullName
$checksumLines = foreach ($file in $files) {
  $relative = (Get-ReleaseRelativePath $Stage $file.FullName).Replace('\', '/')
  $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  "$hash  $relative"
}
[System.IO.File]::WriteAllLines(
  (Join-Path $Stage "checksums.txt"),
  $checksumLines,
  (New-Object System.Text.UTF8Encoding($false))
)

$rows = foreach ($file in $files) {
  $relative = (Get-ReleaseRelativePath $Stage $file.FullName).Replace('\', '/')
  $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  "| ``$relative`` | $($file.Length) | ``$hash`` |"
}
$releaseText = @"
# XELOXY $Version

The immutable application release folder for XELOXY $Version. The
customer-facing NSIS setup and its checksum sidecar live one directory above,
in ``E:\XELOXY-Rust\release``.

| File | Size | SHA-256 |
| --- | ---: | --- |
$($rows -join "`n")

The OpenCode engine is the pinned build that was tested with this release.
The native computer helper and the bundled OpenCode computer plugin travel
with the application. The helper is a local-only child process and opens no
network listener.

This folder is release evidence. Do not edit or replace files in it after the
checksums have been recorded.
"@
[System.IO.File]::WriteAllText(
  (Join-Path $Stage "RELEASE.md"),
  $releaseText,
  (New-Object System.Text.UTF8Encoding($false))
)

Write-Host "[XELOXY] release staged: $Stage" -ForegroundColor Green
Get-ChildItem -LiteralPath $Stage -Recurse -File | Select-Object FullName, Length

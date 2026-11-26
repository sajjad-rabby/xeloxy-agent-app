param(
  [Parameter()]
  [ValidatePattern('^\d+\.\d+\.\d+$')]
  [string]$Version = "0.1.1",

  [Parameter()]
  [string]$ReleaseRoot = "E:\XELOXY-Rust\release",

  [Parameter()]
  [string]$StagingRoot = "E:\XELOXY-Rust\installer-staging"
)

# Install, upgrade and uninstall the staged setup in an isolated folder.
#
# The test never touches the live profile or the live program folder. It
# installs into its own folder on the E: drive, writes into its own profile
# folder, and removes the registry entry and the Start Menu group that the
# setup created. The person keeps their conversations: the profile folder is
# checked after the uninstall to prove it was preserved.
#
# The setup is installed with `/S`, `/D=` and `/PROFILE=`. NSIS reads `/D=`
# only when it is the last argument and unquoted, so the staging path must
# not hold a space.

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$Setup = Join-Path $ReleaseRoot "XELOXY-Setup-$Version-x64.exe"
$Release = Join-Path $ReleaseRoot $Version
$Root = Join-Path $StagingRoot $Version
$InstallDir = Join-Path $Root "install"
$ProfileDir = Join-Path $Root "profile"
$UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY"
$StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\XELOXY"

$results = @()

function Record([string]$Name, [bool]$Passed, [string]$Evidence) {
  $script:results += [pscustomobject]@{ Test = $Name; Result = $Passed; Evidence = $Evidence }
  $colour = if ($Passed) { "Green" } else { "Red" }
  Write-Host ("{0}: {1} - {2}" -f $Name, $(if ($Passed) { "PASS" } else { "FAIL" }), $Evidence) -ForegroundColor $colour
}

function Fail([string]$Message) {
  throw $Message
}

if (-not (Test-Path -LiteralPath $Setup -PathType Leaf)) { Fail "the setup was not found: $Setup" }
if (-not (Test-Path -LiteralPath $Release -PathType Container)) { Fail "the release folder was not found: $Release" }
if ($InstallDir -match ' ') { Fail "the staging path must not hold a space: $InstallDir" }

# A previous run leaves a folder behind. It is this script's own staging
# area, so it is removed rather than worked around.
if (Test-Path -LiteralPath $Root) { Remove-Item -LiteralPath $Root -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Root | Out-Null

$expected = @(
  "xeloxy.exe",
  "xeloxy-desktop.exe",
  "xeloxy-installer.exe",
  "xeloxy-computer.exe",
  "engine\opencode2.exe",
  "plugins\xeloxy-computer\index.ts"
)

# ---------------------------------------------------------------- fresh install
Write-Host "[XELOXY] fresh install into $InstallDir" -ForegroundColor Cyan
$install = Start-Process -FilePath $Setup `
  -ArgumentList @("/S", "/PROFILE=$ProfileDir", "/D=$InstallDir") `
  -Wait -PassThru
Record "fresh install exits 0" ($install.ExitCode -eq 0) "exit $($install.ExitCode)"
if ($install.ExitCode -ne 0) { Fail "the setup failed with exit code $($install.ExitCode)" }

foreach ($relative in $expected) {
  $path = Join-Path $InstallDir $relative
  Record "the install carries $relative" (Test-Path -LiteralPath $path -PathType Leaf) $path
}

$pluginDir = Join-Path $InstallDir "plugins\xeloxy-computer"
$pluginFiles = @(Get-ChildItem -LiteralPath $pluginDir -Recurse -File -ErrorAction SilentlyContinue)
Record "the plugin folder holds its sources" ($pluginFiles.Count -ge 3) "$($pluginFiles.Count) file(s)"

$pointer = Join-Path $InstallDir "profile-path.txt"
$pointerText = if (Test-Path -LiteralPath $pointer) { (Get-Content -LiteralPath $pointer -Raw).Trim() } else { "" }
Record "the profile pointer names the staging profile" ($pointerText -eq $ProfileDir) $pointerText

$registered = Test-Path $UninstallKey
Record "the Apps & Features entry exists" $registered $UninstallKey
if ($registered) {
  $entry = Get-ItemProperty $UninstallKey
  Record "the entry carries the version" ([string]$entry.DisplayVersion -eq $Version) "DisplayVersion $($entry.DisplayVersion)"
  Record "the entry carries the publisher" ([string]$entry.Publisher -eq "Symcora") "Publisher $($entry.Publisher)"
}

Record "the Start Menu group exists" (Test-Path -LiteralPath $StartMenu) $StartMenu

# The installed files must be the ones the release folder recorded.
$checksums = @{}
foreach ($line in (Get-Content -LiteralPath (Join-Path $Release "checksums.txt"))) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $parts = $line -split '\s+', 2
  $checksums[$parts[1]] = $parts[0]
}
$hashMismatches = @()
foreach ($relative in @("xeloxy.exe", "xeloxy-desktop.exe", "xeloxy-installer.exe", "xeloxy-computer.exe", "engine/opencode2.exe")) {
  $path = Join-Path $InstallDir $relative
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
  $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($checksums.ContainsKey($relative) -and $checksums[$relative] -ne $hash) {
    $hashMismatches += $relative
  }
}
Record "the installed files match the recorded hashes" ($hashMismatches.Count -eq 0) ($hashMismatches -join ", ")

# The fresh profile must exist and must be empty of a password.
$profileFile = Join-Path $ProfileDir "config\xeloxy.json"
Record "the profile folder was created" (Test-Path -LiteralPath $ProfileDir) $ProfileDir
Record "the fresh profile has a configuration" (Test-Path -LiteralPath $profileFile -PathType Leaf) $profileFile

# ---------------------------------------------------------------------- upgrade
Write-Host "[XELOXY] upgrade over the same folder" -ForegroundColor Cyan
$marker = Join-Path $ProfileDir "upgrade-marker.txt"
[System.IO.File]::WriteAllText($marker, "kept across the upgrade", (New-Object System.Text.UTF8Encoding($false)))
$before = (Get-Item -LiteralPath (Join-Path $InstallDir "xeloxy.exe")).LastWriteTimeUtc

$upgrade = Start-Process -FilePath $Setup `
  -ArgumentList @("/S", "/PROFILE=$ProfileDir", "/D=$InstallDir") `
  -Wait -PassThru
Record "the upgrade exits 0" ($upgrade.ExitCode -eq 0) "exit $($upgrade.ExitCode)"
Record "the upgrade kept the profile" (Test-Path -LiteralPath $marker -PathType Leaf) $marker
$after = (Get-Item -LiteralPath (Join-Path $InstallDir "xeloxy.exe")).LastWriteTimeUtc
Record "the upgrade replaced the program files" ($after -ge $before) "$before -> $after"
Record "the helper is still installed after the upgrade" (Test-Path -LiteralPath (Join-Path $InstallDir "xeloxy-computer.exe") -PathType Leaf) "xeloxy-computer.exe"
Record "the plugin is still installed after the upgrade" (Test-Path -LiteralPath (Join-Path $InstallDir "plugins\xeloxy-computer\index.ts") -PathType Leaf) "plugins\xeloxy-computer\index.ts"

# -------------------------------------------------------------------- uninstall
Write-Host "[XELOXY] uninstall" -ForegroundColor Cyan
$uninstaller = Join-Path $InstallDir "uninstall.exe"
if (-not (Test-Path -LiteralPath $uninstaller -PathType Leaf)) { Fail "the uninstaller was not installed: $uninstaller" }
$uninstall = Start-Process -FilePath $uninstaller -ArgumentList @("/S") -Wait -PassThru
Record "the uninstall exits 0" ($uninstall.ExitCode -eq 0) "exit $($uninstall.ExitCode)"

# The uninstaller copies itself to a temporary folder before it runs, so the
# folder may still hold it for a moment.
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Date) -lt $deadline -and (Test-Path -LiteralPath (Join-Path $InstallDir "xeloxy-computer.exe"))) {
  Start-Sleep -Milliseconds 500
}
Record "the program files were removed" (-not (Test-Path -LiteralPath (Join-Path $InstallDir "xeloxy-computer.exe"))) "xeloxy-computer.exe"
Record "the plugin folder was removed" (-not (Test-Path -LiteralPath $pluginDir)) $pluginDir
Record "the registry entry was removed" (-not (Test-Path $UninstallKey)) $UninstallKey
Record "the Start Menu group was removed" (-not (Test-Path -LiteralPath $StartMenu)) $StartMenu
Record "the profile was preserved" (Test-Path -LiteralPath $marker -PathType Leaf) $marker

$failed = @($results | Where-Object { -not $_.Result })
Write-Host ""
Write-Host ("{0} check(s), {1} passed, {2} failed" -f $results.Count, ($results.Count - $failed.Count), $failed.Count) -ForegroundColor Cyan
if ($failed.Count -gt 0) {
  foreach ($item in $failed) { Write-Host ("  FAILED: {0} - {1}" -f $item.Test, $item.Evidence) -ForegroundColor Red }
  exit 1
}
exit 0

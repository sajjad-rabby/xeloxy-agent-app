param(
  [Parameter()]
  # A release version, or a pre-release version such as `0.1.2-beta.1`.
  [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z][0-9A-Za-z.-]*)?$')]
  [string]$Version = "0.1.2-beta.1",

  [Parameter()]
  [string]$ReleaseRoot = "E:\XELOXY-Rust\release",

  [Parameter()]
  [string]$WorkRoot = "",

  [Parameter()]
  [string]$Engine = ""
)

# Prove that a staged XELOXY release resolves both runtime lookups, that the
# shipped engine loads the plugin the release carries, and that the release
# folder is still exactly what was published afterwards.
#
# The two lookups are fixed by the code and cannot be negotiated with:
#
#   * the native helper — `xeloxy_ui::computer_ndjson_adapter::default_helper_path()`
#     resolves `<the running executable's folder>/xeloxy-computer.exe`;
#   * the OpenCode plugin — `xeloxy_ui::engine_config::plugin_directory()`
#     looks for `<the running executable's folder>/plugins/xeloxy-computer`
#     and names it by an absolute path with forward slashes.
#
# A release that does not satisfy both is not shippable, so this script is
# run before the installer is built.
#
# It also starts the shipped engine against the release plugin folder in an
# isolated profile and checks the engine's own log says it loaded the
# plugin's root entry point from that folder. The engine's log is the
# evidence; the plugin is not modified.
#
# Nothing is run with the release folder as the working directory.
#
# That rule is not fussiness. A XELOXY program with no profile pointer next
# to it takes the working directory's `.xeloxy` folder as its profile, so a
# program started inside the release folder writes a whole profile into the
# published evidence. Every run here therefore has its own working
# directory and its own `XELOXY_HOME`, both inside the scratch area, and the
# release folder is checked before and after to prove it gained nothing.

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

# The probes write a profile, a log and a cache. All of it is throwaway, so
# it lives in the repository's scratch area and is never committed. It stays
# on E:, like the rest of the development work.
if ([string]::IsNullOrWhiteSpace($WorkRoot)) {
  $WorkRoot = Join-Path $RepoRoot ".local\staging\release-layout"
}

$Release = Join-Path $ReleaseRoot $Version
$Helper = Join-Path $Release "xeloxy-computer.exe"
$Plugin = Join-Path $Release "plugins\xeloxy-computer"
$Program = Join-Path $Release "xeloxy.exe"

# The engine the release ships is the one that is checked. It is the build
# the release was tested with, not whatever the machine happens to have.
if ([string]::IsNullOrWhiteSpace($Engine)) {
  $Engine = Join-Path $Release "engine\opencode2.exe"
}

# The two files the release folder carries that are not themselves recorded
# in the checksum list: the list is written before they are.
$UnrecordedByDesign = @("checksums.txt", "RELEASE.md")

function Fail([string]$Message) {
  throw $Message
}

Write-Host "[XELOXY] checking the release layout in $Release" -ForegroundColor Cyan

# --- 1. The helper sits beside the executable the adapter resolves from. ---
if (-not (Test-Path -LiteralPath $Helper -PathType Leaf)) {
  Fail "the native helper is not beside the application executable: $Helper"
}
if (-not (Test-Path -LiteralPath (Join-Path $Release "xeloxy.exe") -PathType Leaf)) {
  Fail "the application executable is missing from the release folder"
}
Write-Host "  helper:  $Helper" -ForegroundColor Green

# --- 2. The plugin folder carries a root entry point the engine imports. ---
if (-not (Test-Path -LiteralPath $Plugin -PathType Container)) {
  Fail "the OpenCode plugin folder is missing: $Plugin"
}
$entry = @("index.ts", "index.js", "server.js") |
  Where-Object { Test-Path -LiteralPath (Join-Path $Plugin $_) -PathType Leaf } |
  Select-Object -First 1
if (-not $entry) {
  Fail "the plugin folder holds no root entry point (index.ts, index.js or server.js): $Plugin"
}
if (-not (Test-Path -LiteralPath (Join-Path $Plugin "src") -PathType Container)) {
  Fail "the plugin folder holds no src directory: $Plugin"
}
Write-Host "  plugin:  $Plugin (entry: $entry)" -ForegroundColor Green

# --- 3. The name the engine is given is an absolute forward-slash path. ---
$spec = $Plugin.Replace('\', '/')
if (-not [System.IO.Path]::IsPathRooted($spec)) { Fail "the plugin path is not absolute: $spec" }
Write-Host "  spec:    $spec" -ForegroundColor Green

# --- 4. The release folder is exactly what was published. ---
#
# The checksum list is the record of what the release contains. Every file in
# the folder has to be in that list, and every listed file has to still be
# the file that was recorded. A folder that holds anything else — a profile
# written by a program that was started here, a log, a cache — is not the
# published release.
function Get-ReleaseRelativePath([string]$Root, [string]$Path) {
  $rootFull = [System.IO.Path]::GetFullPath($Root).TrimEnd('\') + '\'
  $pathFull = [System.IO.Path]::GetFullPath($Path)
  if ($pathFull.StartsWith($rootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
    return $pathFull.Substring($rootFull.Length).Replace('\', '/')
  }
  return $pathFull
}

function Assert-ReleaseMatchesItsChecksums([string]$When) {
  $checksumFile = Join-Path $Release "checksums.txt"
  if (-not (Test-Path -LiteralPath $checksumFile -PathType Leaf)) {
    Fail "the release folder has no checksum list: $checksumFile"
  }
  $recorded = @{}
  foreach ($line in (Get-Content -LiteralPath $checksumFile)) {
    if ([string]::IsNullOrWhiteSpace($line)) { continue }
    $parts = $line -split '\s+', 2
    if ($parts.Count -ne 2) { Fail "a checksum line is not readable: $line" }
    $recorded[$parts[1]] = $parts[0]
  }

  $actual = @{}
  foreach ($file in (Get-ChildItem -LiteralPath $Release -Recurse -File)) {
    $relative = Get-ReleaseRelativePath $Release $file.FullName
    if ($UnrecordedByDesign -contains $relative) { continue }
    $actual[$relative] = $file
  }

  $unrecorded = @($actual.Keys | Where-Object { -not $recorded.ContainsKey($_) } | Sort-Object)
  if ($unrecorded.Count -gt 0) {
    Fail "the release folder holds $When files that were never published: $($unrecorded -join ', ')"
  }
  $missing = @($recorded.Keys | Where-Object { -not $actual.ContainsKey($_) } | Sort-Object)
  if ($missing.Count -gt 0) {
    Fail "the release folder is missing $When files: $($missing -join ', ')"
  }
  $changed = @()
  foreach ($relative in $actual.Keys) {
    $hash = (Get-FileHash -LiteralPath $actual[$relative].FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($recorded[$relative] -ne $hash) { $changed += $relative }
  }
  if ($changed.Count -gt 0) {
    Fail "the release folder holds $When files that no longer match their recorded hash: $(($changed | Sort-Object) -join ', ')"
  }
  Write-Host "  files:   $($actual.Count) file(s), all recorded and unchanged" -ForegroundColor Green
}

Assert-ReleaseMatchesItsChecksums "before the checks"

# --- 5. The shipped engine loads the plugin folder in an isolated profile. ---
if (-not (Test-Path -LiteralPath $Engine -PathType Leaf)) {
  Fail "the pinned engine was not found: $Engine"
}

# The environment the probes change is saved first and put back afterwards,
# so one probe cannot change what the next one sees.
$envNames = @(
  "OPENCODE_CONFIG", "OPENCODE_CONFIG_DIR", "OPENCODE_DB", "OPENCODE_SESSION_ID",
  "OPENCODE_PASSWORD", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME",
  "XDG_STATE_HOME", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XELOXY_HOME"
)
$savedEnvironment = @{}
foreach ($name in $envNames) {
  $savedEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, "Process")
}

function Restore-Environment {
  foreach ($name in $envNames) {
    $value = $savedEnvironment[$name]
    if ($null -eq $value) {
      Remove-Item "Env:$name" -ErrorAction SilentlyContinue
    } else {
      [Environment]::SetEnvironmentVariable($name, $value, "Process")
    }
  }
}

# Stop a process by the exact path of its executable.
#
# A sidecar is a child of the program that started it, and a program that
# is killed outright never gets to clean up its children. The engine is
# therefore stopped by its own path, so nothing is left holding a file in
# the release folder.
function Stop-ProcessByPath([string]$Path, [string]$What) {
  $stopped = @()
  foreach ($candidate in (Get-Process -ErrorAction SilentlyContinue)) {
    try { $candidatePath = $candidate.Path } catch { continue }
    if ($candidatePath -and ($candidatePath -eq $Path)) {
      Stop-Process -Id $candidate.Id -Force -ErrorAction SilentlyContinue
      $stopped += $candidate.Id
    }
  }
  if ($stopped.Count -gt 0) {
    Write-Host "  stopped: the $What ($($stopped -join ', '))" -ForegroundColor Green
  }
}

$work = Join-Path $WorkRoot "$Version\engine"
if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
foreach ($sub in @("config\opencode", "data", "cache", "state", "home\AppData\Roaming", "home\AppData\Local", "work")) {
  New-Item -ItemType Directory -Force -Path (Join-Path $work $sub) | Out-Null
}

$configPath = Join-Path $work "config\opencode\opencode.json"
[System.IO.File]::WriteAllText(
  $configPath,
  ('{"$schema":"https://opencode.ai/config.json","plugin":["' + $spec + '"]}'),
  (New-Object System.Text.UTF8Encoding($false))
)

$env:OPENCODE_CONFIG = $configPath
$env:XDG_CONFIG_HOME = Join-Path $work "config"
$env:XDG_DATA_HOME = Join-Path $work "data"
$env:XDG_CACHE_HOME = Join-Path $work "cache"
$env:XDG_STATE_HOME = Join-Path $work "state"
$env:HOME = Join-Path $work "home"
$env:USERPROFILE = Join-Path $work "home"
$env:APPDATA = Join-Path $work "home\AppData\Roaming"
$env:LOCALAPPDATA = Join-Path $work "home\AppData\Local"
$env:OPENCODE_PASSWORD = "release-layout-probe"
Remove-Item Env:OPENCODE_CONFIG_DIR -ErrorAction SilentlyContinue
Remove-Item Env:OPENCODE_DB -ErrorAction SilentlyContinue
Remove-Item Env:OPENCODE_SESSION_ID -ErrorAction SilentlyContinue

$port = 17891
$out = Join-Path $work "engine.log"
$err = Join-Path $work "engine.err.log"
$process = Start-Process -FilePath $Engine `
  -ArgumentList @("serve", "--port", "$port", "--hostname", "127.0.0.1") `
  -WorkingDirectory (Join-Path $work "work") `
  -RedirectStandardOutput $out -RedirectStandardError $err `
  -PassThru -WindowStyle Hidden

try {
  $pair = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("opencode:release-layout-probe"))
  $headers = @{ Authorization = "Basic $pair" }
  $deadline = (Get-Date).AddSeconds(60)
  $ready = $false
  while ((Get-Date) -lt $deadline -and -not $process.HasExited) {
    Start-Sleep -Milliseconds 700
    try {
      Invoke-RestMethod -Uri "http://127.0.0.1:$port/api/config" -Headers $headers -TimeoutSec 5 | Out-Null
      $ready = $true
      break
    } catch { }
  }
  if (-not $ready) {
    Fail "the engine did not answer in the isolated profile"
  }

  # The engine lists the plugin it was told about in its own configuration.
  $config = Invoke-RestMethod -Uri "http://127.0.0.1:$port/api/config" -Headers $headers -TimeoutSec 10
  $named = $config | ConvertTo-Json -Depth 8 -Compress
  if ($named -notmatch [regex]::Escape($spec)) {
    Fail "the engine did not receive the release plugin path"
  }
  Write-Host "  engine:  the release plugin path reached the engine" -ForegroundColor Green

  # The engine's log is the evidence that it imported the folder.
  #
  # The engine writes `msg="loading plugin" id="<the path it was given>"`
  # into its own log. The path it was given is the forward-slash absolute
  # directory, so that is what is compared. The comparison ignores the
  # separator style and any repeated separator, because the same folder is
  # written with both styles in the same log line.
  #
  # The log is flushed after the engine has done its first work, so a
  # session is created before the log is read. Creating a session is also
  # what makes the plugin's own `setup()` run, which is the functional load
  # check.
  $logDir = Join-Path $work "data\opencode\log"
  try {
    $body = @{ title = "release-layout" } | ConvertTo-Json
    Invoke-RestMethod -Uri "http://127.0.0.1:$port/api/session" -Method Post -Headers $headers `
      -ContentType "application/json" -Body $body -TimeoutSec 30 | Out-Null
  } catch {
    Fail "the engine would not create a session in the isolated profile: $($_.Exception.Message)"
  }

  $loading = @()
  $logDeadline = (Get-Date).AddSeconds(45)
  while ((Get-Date) -lt $logDeadline) {
    Start-Sleep -Milliseconds 700
    $loading = @()
    if (Test-Path -LiteralPath $logDir) {
      $loading = @(Get-ChildItem -LiteralPath $logDir -File |
        ForEach-Object { Select-String -Path $_.FullName -Pattern "loading plugin" } |
        ForEach-Object { $_.Line })
    }
    if ($loading.Count -gt 0) { break }
  }
  if (-not $loading) {
    Fail "the engine logged no plugin load"
  }
  $wanted = [regex]::Escape((($Plugin.Replace('\', '/') -replace '/+', '/')))
  $fromRelease = $loading | Where-Object {
    (($_.Replace('\', '/') -replace '/+', '/')) -match $wanted
  }
  if (-not $fromRelease) {
    $loading | ForEach-Object { Write-Host "    $_" }
    Fail "the engine loaded a plugin, but not the one from the release folder"
  }
  Write-Host "  loaded:  the release plugin was imported by the shipped engine" -ForegroundColor Green
  $fromRelease | Select-Object -First 2 | ForEach-Object { Write-Host "    $_" }
}
finally {
  if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
  Restore-Environment
}

# --- 6. The shipped program names the shipped plugin, and writes nothing
#        into the release folder. ---
#
# The program is started with its own working directory and its own profile,
# both inside the scratch area. It has to find the plugin beside its own
# executable — that is the lookup the installer depends on — and it has to
# name it in the configuration the sidecar reads.
$programWork = Join-Path $WorkRoot "$Version\program"
if (Test-Path -LiteralPath $programWork) { Remove-Item -LiteralPath $programWork -Recurse -Force }
$profile = Join-Path $programWork "profile"
$cwd = Join-Path $programWork "work"
$homeDir = Join-Path $programWork "home"
foreach ($sub in @($profile, $cwd, "$homeDir\AppData\Roaming", "$homeDir\AppData\Local")) {
  New-Item -ItemType Directory -Force -Path $sub | Out-Null
}

# The configuration is written before the program starts, with ports of its
# own so a live copy of XELOXY is never disturbed. The program, the MCP hub,
# the memory index and the Python runtime are switched off: this check is
# about the engine lookup, not about the rest of the product.
$uiPort = 17893
$enginePort = 17894
$profileConfig = @"
{
  "ui_port": $uiPort,
  "engine_port": $enginePort,
  "routing_mode": "auto_route",
  "voice_mode": "auto_best",
  "preferred_provider": null,
  "preferred_model": null,
  "preferred_voice": null,
  "preferred_voice_brain": null,
  "local_vram_budget_mb": 4400,
  "avatar_vram_budget_mb": 950,
  "worker_threads": 2,
  "engine_enabled": true,
  "engine_choice": "auto",
  "engine_update_mode": "off",
  "engine_binary": null,
  "mcp_enabled": false,
  "memory_enabled": false,
  "python_enabled": false
}
"@
New-Item -ItemType Directory -Force -Path (Join-Path $profile "config") | Out-Null
[System.IO.File]::WriteAllText(
  (Join-Path $profile "config\xeloxy.json"),
  $profileConfig,
  (New-Object System.Text.UTF8Encoding($false))
)

$env:XELOXY_HOME = $profile
$env:HOME = $homeDir
$env:USERPROFILE = $homeDir
$env:APPDATA = Join-Path $homeDir "AppData\Roaming"
$env:LOCALAPPDATA = Join-Path $homeDir "AppData\Local"
Remove-Item Env:OPENCODE_CONFIG -ErrorAction SilentlyContinue
Remove-Item Env:XDG_CONFIG_HOME -ErrorAction SilentlyContinue
Remove-Item Env:XDG_DATA_HOME -ErrorAction SilentlyContinue
Remove-Item Env:XDG_CACHE_HOME -ErrorAction SilentlyContinue
Remove-Item Env:XDG_STATE_HOME -ErrorAction SilentlyContinue

$programOut = Join-Path $programWork "program.log"
$programErr = Join-Path $programWork "program.err.log"
$programProcess = Start-Process -FilePath $Program `
  -ArgumentList @("serve", "--port", "$uiPort") `
  -WorkingDirectory $cwd `
  -RedirectStandardOutput $programOut -RedirectStandardError $programErr `
  -PassThru -WindowStyle Hidden

try {
  $sidecarConfig = Join-Path $profile "config\engine\config\opencode\opencode.json"
  $deadline = (Get-Date).AddSeconds(120)
  $written = $false
  while ((Get-Date) -lt $deadline -and -not $programProcess.HasExited) {
    Start-Sleep -Milliseconds 700
    if (Test-Path -LiteralPath $sidecarConfig -PathType Leaf) {
      $written = $true
      break
    }
  }
  if (-not $written) {
    $detail = ""
    if (Test-Path -LiteralPath $programErr) { $detail = (Get-Content -LiteralPath $programErr -Raw) }
    Fail "the shipped program did not write the sidecar configuration in time. $detail"
  }

  $sidecar = Get-Content -LiteralPath $sidecarConfig -Raw | ConvertFrom-Json
  $named = @($sidecar.plugin)
  if ($named -notcontains $spec) {
    Fail "the shipped program named the plugin as '$($named -join ', ')'; the release plugin is '$spec'"
  }
  Write-Host "  program: the shipped program named the release plugin" -ForegroundColor Green

  # The engine has to receive that name. Its log says it was given the
  # folder, which is the other half of the same lookup.
  #
  # The engine writes a path with backslashes when it watches a folder and
  # with forward slashes when it names a plugin, so the search accepts
  # either separator.
  $engineLogDir = Join-Path $profile "config\engine\data\opencode\log"
  $pathPattern = [regex]::Escape($spec) -replace '/', '[/\\]'
  $logDeadline = (Get-Date).AddSeconds(90)
  $seen = @()
  while ((Get-Date) -lt $logDeadline -and -not $programProcess.HasExited) {
    Start-Sleep -Milliseconds 700
    $seen = @()
    if (Test-Path -LiteralPath $engineLogDir) {
      $seen = @(Get-ChildItem -LiteralPath $engineLogDir -File -ErrorAction SilentlyContinue |
        ForEach-Object { Select-String -Path $_.FullName -Pattern $pathPattern } |
        ForEach-Object { $_.Line })
    }
    if ($seen.Count -gt 0) { break }
  }
  if (-not $seen) {
    Fail "the engine the shipped program started never saw the release plugin path"
  }
  Write-Host "  wired:   the engine the program started saw the release plugin" -ForegroundColor Green
  $seen | Select-Object -First 1 | ForEach-Object { Write-Host "    $_" }
}
finally {
  if (-not $programProcess.HasExited) {
    Stop-Process -Id $programProcess.Id -Force -ErrorAction SilentlyContinue
  }
  Stop-ProcessByPath $Engine "release engine"
  Restore-Environment
}

# --- 7. The release folder is still exactly what was published. ---
Assert-ReleaseMatchesItsChecksums "after the checks"

Write-Host "[XELOXY] the release layout resolves both runtime lookups" -ForegroundColor Green

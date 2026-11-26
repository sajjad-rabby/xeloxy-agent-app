param(
  [Parameter()]
  [ValidatePattern('^\d+\.\d+\.\d+$')]
  [string]$Version = "0.1.1",

  [Parameter()]
  [string]$ReleaseRoot = "E:\XELOXY-Rust\release",

  [Parameter()]
  [string]$Engine = "E:\XELOXY-Rust\release\0.1.0\engine\opencode2.exe"
)

# Prove that a staged XELOXY release resolves both runtime lookups and that
# the shipped OpenCode engine loads the plugin the release carries.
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

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$Release = Join-Path $ReleaseRoot $Version
$Helper = Join-Path $Release "xeloxy-computer.exe"
$Plugin = Join-Path $Release "plugins\xeloxy-computer"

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

# --- 4. The shipped engine loads that folder in an isolated profile. ---
if (-not (Test-Path -LiteralPath $Engine -PathType Leaf)) {
  Fail "the pinned engine was not found: $Engine"
}

$work = Join-Path $env:TEMP "xeloxy-release-layout-$Version"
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
  Remove-Item Env:OPENCODE_CONFIG -ErrorAction SilentlyContinue
}

Write-Host "[XELOXY] the release layout resolves both runtime lookups" -ForegroundColor Green

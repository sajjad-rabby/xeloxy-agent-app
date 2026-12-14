# Check that every tracked source file is clean text.
#
# A source file can be damaged without anybody noticing: a tool rewrites an
# em dash as a replacement character, a shell redirect writes a stray NUL
# byte inside a string, a copy pastes bytes from another encoding. The file
# still parses, the tests still pass, and the damage sits there until
# somebody reads the line and wonders what it says.
#
# This gate reads every tracked file that is text, decodes it as UTF-8, and
# refuses three things:
#
#   - a byte sequence that is not valid UTF-8, which decodes to the
#     replacement character U+FFFD;
#   - a NUL byte, which no text file holds;
#   - a control character other than tab, newline and carriage return.
#
# Images and other binary files are left alone, by extension.
#
# Run it from the repository root:
#
#   tools/security/check-source-encoding.ps1

param(
    # The repository to check. It defaults to the one this script lives in.
    [string]$Repository = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repository = if ($Repository) {
    (Resolve-Path $Repository).Path
}
else {
    (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}

# The extensions of the files that are binary by nature. A file with one of
# these is not read as text.
$binaryExtensions = @(
    '.png', '.jpg', '.jpeg', '.gif', '.bmp', '.ico', '.icns', '.webp',
    '.exe', '.dll', '.so', '.dylib', '.lib', '.obj', '.pdb',
    '.pdf', '.zip', '.tar', '.gz', '.bz2', '.xz', '.7z',
    '.woff', '.woff2', '.ttf', '.otf', '.eot',
    '.mp3', '.mp4', '.wav', '.mov', '.avi'
)

function Test-TextFile {
    param([string]$RelativePath)
    $extension = [System.IO.Path]::GetExtension($RelativePath).ToLowerInvariant()
    return -not ($binaryExtensions -contains $extension)
}

# The findings for one file. An empty list means the file is clean.
function Get-TextDamage {
    param([string]$Path)

    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -eq 0) { return @() }

    $findings = @()
    $text = [System.Text.Encoding]::UTF8.GetString($bytes)

    # A byte sequence that is not valid UTF-8 arrives here as the
    # replacement character.
    $index = $text.IndexOf([char]0xFFFD)
    if ($index -ge 0) {
        $line = ($text.Substring(0, $index) -split "`n").Count
        $findings += "line ${line}: a byte sequence that is not valid UTF-8"
    }

    # A NUL byte, and the control characters that no text file holds.
    for ($i = 0; $i -lt $text.Length; $i++) {
        $code = [int][char]$text[$i]
        if ($code -eq 0) {
            $line = ($text.Substring(0, $i) -split "`n").Count
            $findings += "line ${line}: a NUL byte"
            break
        }
        if (($code -lt 32) -and ($code -ne 9) -and ($code -ne 10) -and ($code -ne 13)) {
            $line = ($text.Substring(0, $i) -split "`n").Count
            $findings += ("line {0}: a control character U+{1:X4}" -f $line, $code)
            break
        }
    }

    return $findings
}

Push-Location $repository
try {
    $files = @(git ls-files)
    if ($LASTEXITCODE -ne 0) { throw "git ls-files failed" }

    $checked = 0
    $skipped = 0
    $problems = @()

    foreach ($file in $files) {
        if (-not (Test-TextFile $file)) { $skipped++; continue }
        $path = Join-Path $repository $file
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
        $checked++
        $findings = @(Get-TextDamage $path)
        if ($findings.Count -gt 0) {
            foreach ($finding in $findings) {
                $problems += ("{0}: {1}" -f $file, $finding)
            }
        }
    }

    Write-Host "checked $checked text file(s); skipped $skipped binary file(s)"
    if ($problems.Count -gt 0) {
        Write-Host ""
        Write-Host "$($problems.Count) file(s) hold damaged text:"
        $problems | ForEach-Object { Write-Host "  $_" }
        Write-Host ""
        Write-Host "Repair the file and commit the repair. A file that holds a"
        Write-Host "replacement character or a NUL byte reads differently from"
        Write-Host "what it says, and that is worth catching before a release."
        exit 1
    }
    Write-Host "every tracked text file is clean UTF-8"
}
finally {
    Pop-Location
}
exit 0

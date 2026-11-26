param()

# Unstage the four directive text files.
#
# They are the person's own working instructions, not part of the product.
# They stay in the working tree and are never committed.

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$repository = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Push-Location $repository
try {
    $directives = @(Get-ChildItem -LiteralPath $repository -File -Filter "XELOXY *.txt")
    if ($directives.Count -ne 4) {
        Write-Output "expected four directive files, found $($directives.Count)"
    }
    foreach ($directive in $directives) {
        git reset --quiet -- $directive.FullName
        if ($LASTEXITCODE -ne 0) {
            throw "could not unstage $($directive.Name)"
        }
        Write-Output "unstaged: $($directive.Name)"
    }
    $left = @(git diff --cached --name-only | Where-Object { $_ -like "XELOXY *.txt" })
    if ($left.Count -gt 0) {
        throw "a directive file is still staged: $($left -join ', ')"
    }
    Write-Output "the four directive files are not staged"
}
finally {
    Pop-Location
}

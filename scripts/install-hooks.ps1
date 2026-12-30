$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    git config core.hooksPath .githooks
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "Git hooks activated: core.hooksPath = .githooks" -ForegroundColor Green
}
finally {
    Pop-Location
}

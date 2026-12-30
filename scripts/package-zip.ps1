param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoRaw = Get-Content -Path (Join-Path $repoRoot "Cargo.toml") -Raw -Encoding UTF8
    if ($cargoRaw -notmatch '(?s)\[workspace\.package\].*?\r?\nversion\s*=\s*"(\d+\.\d+\.\d+)"') {
        throw "Could not read [workspace.package] version from Cargo.toml"
    }
    $Version = $Matches[1]
}
Push-Location $repoRoot
try {
    Write-Host "=== 1. Building Release Rust Engine (Seasonify.exe) ==="
    cargo build --release -p seasonify-engine
    if ($LASTEXITCODE -ne 0) { throw "cargo release build failed" }

    $engineExe = Join-Path $repoRoot "target\release\Seasonify.exe"

    Write-Host "=== 2. Running PE & AV Hygiene Audit ==="
    & (Join-Path $PSScriptRoot "audit-pe.ps1") -ExePath $engineExe
    if ($LASTEXITCODE -ne 0) { throw "PE audit failed" }

    Write-Host "=== 3. Assembling Lean Portable ZIP Folder (single Seasonify.exe with built-in HTML UI!) ==="
    $stage = Join-Path $repoRoot "dist\Seasonify-v$Version-win-x64-portable"
    $zipPath = Join-Path $repoRoot "dist\Seasonify-v$Version-win-x64-portable.zip"
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    if (Test-Path $zipPath) { Remove-Item -Force $zipPath }

    New-Item -ItemType Directory -Path $stage | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stage "assets\icons") | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stage "packs") | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stage "locales") | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stage "data") | Out-Null

    Copy-Item $engineExe (Join-Path $stage "Seasonify.exe")
    Copy-Item (Join-Path $repoRoot "assets\icons\*.ico") (Join-Path $stage "assets\icons\")
    if (Test-Path (Join-Path $repoRoot "locales\*.json")) {
        Copy-Item (Join-Path $repoRoot "locales\*.json") (Join-Path $stage "locales\")
    }
    if (Test-Path (Join-Path $repoRoot "packs\*.pack.json")) {
        Copy-Item (Join-Path $repoRoot "packs\*.pack.json") (Join-Path $stage "packs\")
    }
    Get-ChildItem -Path (Join-Path $repoRoot "packs") -Directory | Where-Object { $_.Name -notin @("builtin", "examples") } | ForEach-Object {
        Copy-Item $_.FullName -Destination (Join-Path $stage "packs") -Recurse -Force
    }
    Copy-Item (Join-Path $repoRoot "docs") -Destination (Join-Path $stage "docs") -Recurse -Force
    Copy-Item (Join-Path $repoRoot "CHANGELOG.md") (Join-Path $stage "CHANGELOG.md")
    Copy-Item (Join-Path $repoRoot "README.md") (Join-Path $stage "README.md")
    Copy-Item (Join-Path $repoRoot "README.ru.md") (Join-Path $stage "README.ru.md")
    Copy-Item (Join-Path $repoRoot "LICENSE") (Join-Path $stage "LICENSE")

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zipStream = [System.IO.File]::Create($zipPath)
    try {
        $archive = New-Object System.IO.Compression.ZipArchive($zipStream, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            $baseLen = (Resolve-Path $stage).Path.Length + 1
            Get-ChildItem -Path $stage -Recurse -File | ForEach-Object {
                $rel = $_.FullName.Substring($baseLen).Replace('\', '/')
                [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $_.FullName, $rel, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
            }
            $archive.CreateEntry("data/") | Out-Null
        }
        finally {
            $archive.Dispose()
        }
    }
    finally {
        $zipStream.Dispose()
    }

    Write-Host "=== 4. Verifying Portable Archive Contents & Staged Smoke ==="
    $verifyZip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $entries = $verifyZip.Entries | ForEach-Object { $_.FullName }
        foreach ($required in @("Seasonify.exe", "data/", "locales/ru.json", "locales/en.json", "CHANGELOG.md", "README.md", "README.ru.md", "LICENSE", "docs/WORLD_ARCHITECTURE_V1.md", "docs/REGIONAL_PACKS.md", "docs/assets/icon.svg", "docs/screenshots/en/ui-weather-snow.png", "docs/screenshots/ru/ui-weather-snow.png")) {
            if ($entries -notcontains $required) {
                throw "Portable ZIP verification failed: missing entry '$required'"
            }
        }
        if ($entries | Where-Object { $_ -like "ui/*" }) {
            throw "Portable ZIP verification failed: unexpected legacy ui/ files found"
        }
    }
    finally {
        $verifyZip.Dispose()
    }

    & (Join-Path $stage "Seasonify.exe") --headless-smoke
    if ($LASTEXITCODE -ne 0) { throw "Staged portable Seasonify.exe --headless-smoke failed" }

    $engineKb = [math]::Round((Get-Item $engineExe).Length / 1KB, 1)
    $zipMb = [math]::Round((Get-Item $zipPath).Length / 1MB, 1)
    Write-Host ""
    Write-Host "PACKAGED OK (100% standalone native Rust binary):"
    Write-Host "  Root binary   : $stage\Seasonify.exe ($engineKb KB, built-in HTML Control Panel)"
    Write-Host "  Portable ZIP  : $zipPath ($zipMb MB, data/ verified, staged smoke OK)"
}
finally {
    Pop-Location
}

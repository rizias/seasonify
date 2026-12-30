param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ExePath)) {
    throw "PE audit failed: binary not found at $ExePath"
}

$bytes = [System.IO.File]::ReadAllBytes($ExePath)
$ascii = [System.Text.Encoding]::ASCII.GetString($bytes)

if ($bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
    throw "PE audit failed: missing MZ header"
}
$peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) {
    throw "PE audit failed: missing PE signature"
}

$forbiddenApis = @(
    "SetWindowsHookExA",
    "SetWindowsHookExW",
    "WriteProcessMemory",
    "CreateRemoteThread",
    "VirtualAllocEx",
    "NtUnmapViewOfSection"
)
foreach ($api in $forbiddenApis) {
    if ($ascii.Contains($api)) {
        throw "PE audit FAILED: forbidden API symbol found in binary: $api"
    }
}

$numSections = [BitConverter]::ToUInt16($bytes, $peOffset + 6)
$optHeaderSize = [BitConverter]::ToUInt16($bytes, $peOffset + 20)
$secTableOffset = $peOffset + 24 + $optHeaderSize
$sections = @()
for ($i = 0; $i -lt $numSections; $i++) {
    $off = $secTableOffset + ($i * 40)
    $secName = [System.Text.Encoding]::ASCII.GetString($bytes, $off, 8).Trim([char]0)
    $sections += $secName
    if ($secName -match "^UPX" -or $secName -match "^\.aspack") {
        throw "PE audit FAILED: packer section detected: $secName"
    }
}

if (-not $ascii.Contains("PerMonitorV2")) {
    throw "PE audit FAILED: embedded manifest missing PerMonitorV2 DPI awareness"
}
if (-not $ascii.Contains('level="asInvoker"')) {
    throw "PE audit FAILED: embedded manifest missing asInvoker UAC level"
}

$cargoPath = Join-Path (Join-Path $PSScriptRoot "..") "Cargo.toml"
$cargoRaw = Get-Content -Path $cargoPath -Raw -Encoding UTF8
if ($cargoRaw -notmatch '(?s)\[workspace\.package\].*?\r?\nversion\s*=\s*"(\d+\.\d+\.\d+)"') {
    throw "PE audit FAILED: could not read [workspace.package] version from $cargoPath"
}
$expectedFileVersion = "$($Matches[1]).0"
$vi = [System.Diagnostics.FileVersionInfo]::GetVersionInfo((Resolve-Path $ExePath).Path)
if ($vi.ProductName -ne "Seasonify") {
    throw "PE audit FAILED: VERSIONINFO ProductName mismatch (got '$($vi.ProductName)')"
}
if ($vi.FileVersion -ne $expectedFileVersion) {
    throw "PE audit FAILED: VERSIONINFO FileVersion mismatch (got '$($vi.FileVersion)', expected '$expectedFileVersion')"
}

$sizeKb = [math]::Round($bytes.Length / 1KB, 1)
Write-Host "PE AUDIT PASS: $ExePath ($sizeKb KB)"
Write-Host "  - Sections: $($sections -join ', ') (0 packers)"
Write-Host "  - Forbidden APIs: 0 found (SetWindowsHookEx/WriteProcessMemory/CreateRemoteThread/VirtualAllocEx absent)"
Write-Host "  - Embedded Manifest: PerMonitorV2 + asInvoker verified"
Write-Host "  - VERSIONINFO: $($vi.ProductName) $($vi.FileVersion) ($($vi.FileDescription))"

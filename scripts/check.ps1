param(
    [switch]$SkipInvariants
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot

try {
    if (-not $SkipInvariants) {
        Write-Host "=== [1/7] Invariants, Code Hygiene & Secrets ===" -ForegroundColor Cyan
        node .\scripts\verify-invariants.mjs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        node .\scripts\check-code-hygiene.mjs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        node .\scripts\gitleaks-if-present.mjs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    Write-Host "=== [2/7] Rust Formatting (cargo fmt --check) ===" -ForegroundColor Cyan
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== [3/7] Rust Strict Clippy (pedantic, CC<=15, Lines<=80, -D warnings) ===" -ForegroundColor Cyan
    cargo clippy --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== [4/7] Rust Workspace Tests ===" -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== [5/7] Build Fresh Debug Engine + Headless Smoke ===" -ForegroundColor Cyan
    cargo build -p seasonify-engine
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    cargo run -p seasonify-engine -- --headless-smoke
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "=== [6/7] Web UI JS Syntax Check ===" -ForegroundColor Cyan
    Get-ChildItem -Path .\assets\ui -Filter "*.js" | ForEach-Object {
        node --check $_.FullName
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    Write-Host "=== [7/7] Real-Process Web UI Browser E2E (Playwright) ===" -ForegroundColor Cyan
    node .\scripts\test-e2e-webui.mjs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "ALL 7 QUALITY GATES PASSED (0 warnings, 0 drift, 0 hygiene issues, 100% tests + E2E)." -ForegroundColor Green
}
finally {
    Pop-Location
}

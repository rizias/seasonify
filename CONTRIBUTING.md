# Contributing to Seasonify

Seasonify is a portable, single-instance 60 Hz native Windows desktop weather and seasonal ecosystem overlay:
- **Rust Workspace (`crates/`)**: pure deterministic simulation and software renderer (`seasonify-core`), JSON-over-Named-Pipe protocol (`seasonify-ipc`), and Win32/Direct3D11/Direct2D/DirectComposition host with built-in loopback Web UI server (`seasonify-engine`, binary `Seasonify.exe`).
- **Modular Offline Control Panel (`assets/ui/`)**: separated HTML (`index.html`), CSS (`styles.css`, `views.css`), and vanilla JS (`state.js`, `views.js`, `focus_canvas.js`, `weather_canvas.js`, `events.js`, `bridge.js`) served directly from `Seasonify.exe` over loopback HTTP.

## Verification Workflow

1. Format Rust code if modified: `cargo fmt --all`
2. Run the full quality gate from the repository root:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1
   ```
3. Completion criterion: `scripts/check.ps1` exits with code `0` across all 7 gates (invariants, code hygiene, secrets, `cargo fmt --check`, strict `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, headless engine smoke, JS syntax, and Playwright browser E2E).
4. When changing packaged runtime, UI assets, or PE resources, rebuild and audit the portable release bundle:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package-zip.ps1 -Version "0.1.0"
   node scripts/test-e2e-webui.mjs --exe target/release/Seasonify.exe
   ```

## Rule -> Mechanical Enforcer Table

| Engineering Rule | Mechanical Enforcer |
| --- | --- |
| **Zero Species Hardcode**: zero species-specific structs, functions, string IDs, or hardcoded built-in Rust content (`packs/builtin/*.pack.json` passes the exact same loader/validator as external packs). | `scripts/verify-invariants.mjs` (`SPECIES_*`, `VISUAL_KIND`, `PARTICLE_ENUM`, `BUILTIN_*`, `RATCHET_*`) |
| **File Size, Zero Comments, Lint Bypasses & Separated Web UI**: every non-locked `.rs`, `.html`, `.css`, `.js`, `.mjs`, and `.ps1` file is `<= 500` lines; zero comments anywhere in non-locked source, test, UI, or script files (only `// SAFETY:` in `.rs`, required by `undocumented_unsafe_blocks = "deny"`, is allowed); zero non-`unsafe_code` `#[allow(...)]` in production Rust; zero inline `<script>`/`<style>` blobs `> 20` lines in `assets/ui/*.html`. | `scripts/check-code-hygiene.mjs` + `scripts/parity/hygiene_checks.mjs` (invoked by `scripts/check.ps1` and `.githooks/pre-commit`) |
| **Single-Source Locales (`locales/*.json`) & Zero UI Demo Stubs**: all UI, tray, and weather text comes from `locales/*.json` via `LocaleCatalog` (zero Cyrillic or `t(ru, en)` helpers or demo stubs in `assets/ui/`, zero dead or missing `ui.*` keys, EN/RU parity, zero hardcoded `"ru"` text branching in production Rust). | `scripts/check-code-hygiene.mjs` (`UI_HARDCODED_LOCALE`, `UI_DEMO_STUB`, `LOCALE_*`) + `scripts/verify-invariants.mjs` (`RUST_HARDCODED_LOCALE`) |
| **Small, Idiomatic Rust Functions (`clippy::pedantic`)**: cognitive complexity `<= 15`, length `<= 80` lines, parameters `<= 7`, formatted with `rustfmt`, `clippy::all = "deny"`, `clippy::pedantic = "warn"` promoted via `-D warnings`, `dead_code = "deny"`, `unused_imports = "deny"`, `unused_variables = "deny"`, zero `#[allow(clippy::...)]` suppressions in production `.rs` files. | `clippy.toml` + `Cargo.toml` `[workspace.lints.clippy]` + `scripts/verify-invariants.mjs` (`LINT_CHEAT`) |
| **FFI & Panic Safety**: `unsafe_code = "deny"` workspace-wide; Win32/COM calls use item-scoped `#[allow(unsafe_code)]` with an explicit `// SAFETY:` invariant comment on every `unsafe` block; zero `.unwrap()` / `.expect()` / `dbg!` / `todo!` / `unimplemented!` in production code. | `Cargo.toml` (`unsafe_code = "deny"`, `undocumented_unsafe_blocks = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`) + `scripts/verify-invariants.mjs` (`UNSAFE_BLANKET`) |
| **Lock-Free Living World (`GenArena<EntityInstance>`)**: zero cross-entity reservation tables (`PreyClaimTable`, `SocketOccupancyTable`) and zero side-tables; dynamic settings-driven `GenArena<EntityInstance>` (`16..=65_536`, default `512`, `0` heap allocations in 60 Hz tick, POD `EntityInstance`), ballistic/evictable prop entities, 64-DIP `FlatSpatialGrid`, and `WorldCommand` buffer. | `scripts/verify-invariants.mjs` (`ENTITY_POD`, `LEGACY_DEBT`) + `seasonify-core` unit/no-alloc tests |
| **Pack SDK v3 File-Safety & Validation**: external `.pack.json` (`<= 8 MiB`, v3/v2) and `.fauna.json` (v1) read via bounded symlink-safe Win32 handles (`FILE_FLAG_OPEN_REPARSE_POINT`); PNG atlases `<= 4096x4096` (`<= 64 MiB` per RGBA atlas, `<= 512 MiB` total); rules enforce `cooldownSec >= 0.1`, `maxDurationSec <= 600.0`, `priority <= 199`; `PackHotReloader` keeps last-known-good packs in memory on author error. | `crates/seasonify-core/src/world/` validators + `pack_reloader` tests |
| **Golden & Regression Lock (`R-01..R-100`)**: 408 golden portraits/scenes and 100 multi-seed behavioral regression tests (`FrameProbe`) are SHA-256-locked and never weakened or regenerated to fit broken code. | `scripts/verify-invariants.mjs` (`GOLDEN_DRIFT`, `LOCKED_TEST_DRIFT`, `REGRESSION_COVERAGE`) + `spec/golden/manifest.sha256` + `spec/locked-tests.sha256` |
| **Sprite QA Gate**: `idle`/`stare` clips keep consistent silhouette size (`area delta <= 3.5%`, `centroid shift <= 3.0 px`); walk clips alternate legs (`min_leg_iou <= 0.75`, horizontal mirror `flip_full <= 0.85`), keep 2-step symmetry (`step asym <= 14%`), carry real footpad contact, and have zero border clipping or chroma fringe. | `addon_sprites_pass_gait_support_and_chroma_qa` in `crates/seasonify-core/src/world/systems/tests/` |
| **Zero-Stutter 60 Hz Engine Loop & Blocking Web UI Sockets**: disk (`state.json`) and registry (`HKCU\...\Run`) I/O never execute inside the `StateService` mutex shared with the 60 Hz render loop; taskbar avoidance covers all 4 screen edges (`taskbarOverlapPx = 0`); accepted `WebUiServer` TCP sockets call `set_nonblocking(false)` before timeouts/reads. | `seasonify-engine` unit tests (`web_ui_accepts_delayed_tcp_write_without_would_block_400`) + `Seasonify.exe --perf-bench 3s --stress-max` |
| **Portable & AV-Clean Release Binary**: zero global input hooks (`SetWindowsHookEx`), zero process-injection APIs, zero UPX/packers, embedded `PerMonitorV2` + `asInvoker` manifest, portable `./data/` and `./packs/` next to `Seasonify.exe`. | `scripts/audit-pe.ps1` (invoked automatically by `scripts/package-zip.ps1`) |
| **Secret Scanning & Pre-Commit Discipline**: commits run `scripts/gitleaks-if-present.mjs --staged`, invariants, code hygiene, `cargo fmt --check`, and strict `clippy`; pushes run the full `scripts/check.ps1` suite (`scripts/install-hooks.ps1` sets `core.hooksPath = .githooks`). | `.githooks/pre-commit` + `.githooks/pre-push` + `.github/workflows/ci.yml` + `scripts/gitleaks-if-present.mjs` |
| **Offline-by-Default Network Allowlist & No Self-Updater**: production Rust may contact only `open-meteo.com`, `openweathermap.org`, or loopback (`127.0.0.1` / `localhost`); custom update-checker files, cache paths, and GitHub API calls are forbidden in `crates/` and `assets/`. | `scripts/verify-invariants.mjs` + `scripts/parity/release_guards.mjs` (`NETWORK_HOST_FORBIDDEN`, `UPDATER_FORBIDDEN`) |
| **Clean Public Repo & Canonical Release Script**: tracked text files contain zero personal author names or external template/meta markers; `scripts/changelog-release.mjs` matches its canonical SHA-256 verbatim (LF). | `scripts/verify-invariants.mjs` + `scripts/parity/release_guards.mjs` (`FORBIDDEN_MARKER`, `CHANGELOG_SCRIPT_DRIFT`) |
| **Changelog & Bilingual README Hygiene**: `CHANGELOG.md` contains `## [Unreleased]`, stays `<= 20` lines before the first release, uses bullets `<= 100` chars with zero CLI flags; `README.md` / `README.ru.md` stay `<= 300` lines with existing local images and locale-matched `docs/screenshots/en/` and `docs/screenshots/ru/` coverage. | `scripts/check-code-hygiene.mjs` (`CHANGELOG_*`, `README_*`) |

## Release Workflow

Releases are published from GitHub Actions -> **Release** (manual trigger, no local publishing steps):
- Choose `keep` for the initial `v0.1.0` release, or `patch` / `minor` / `major` for subsequent releases.
- The workflow runs all 7 quality gates (`scripts/check.ps1`), updates `Cargo.toml` and `assets/Seasonify.rc` via `scripts/release-bump.mjs`, refreshes `Cargo.lock`, moves `CHANGELOG.md` `## [Unreleased]` into `[X.Y.Z]` via `scripts/changelog-release.mjs`, packages and PE-audits `dist/Seasonify-vX.Y.Z-win-x64-portable.zip` + `.sha256`, commits/tags/pushes, and creates the GitHub Release from the new changelog section.

## Documentation Pointers

- **Architecture & Spec**: `spec/01-architecture.md`, `spec/02-pack-schema-v3.md`, `spec/04-acceptance-scenarios.md`, `spec/05-regression-catalog.md`
- **World & Rendering Overview**: `docs/WORLD_ARCHITECTURE_V1.md`
- **Pack Authoring Guide**: `docs/REGIONAL_PACKS.md`

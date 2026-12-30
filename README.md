# Seasonify

**English** | [Русский](README.ru.md)

<img src="docs/assets/icon.svg" width="72" height="72" alt="Seasonify" align="left" />

[![GitHub: rizias/seasonify](https://img.shields.io/badge/github-rizias%2Fseasonify-181717?logo=github)](https://github.com/rizias/seasonify)
[![Platform: Windows 10/11 (x64)](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-0078D4)](#installation-and-quick-start)
[![Rust 60 Hz Engine](https://img.shields.io/badge/engine-Rust%2060Hz%20DirectComposition-000000?logo=rust)](#architecture)
[![Portable Single EXE](https://img.shields.io/badge/portable-Single%20EXE%20%C2%B7%20Portable-2ea44f)](#portable-folder-and-settings)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Seasonify** is a lightweight, portable Windows 10/11 desktop overlay that adds snow, rain, falling leaves, holiday decor, seasonal wildlife, and a frosted active-window focus mode directly to your screens. It runs from a single native Rust executable with an embedded offline HTML control panel—no installer, runtime dependencies, or administrator rights required.

<br clear="left" />

## Table of contents

- [Why Seasonify](#why-seasonify)
- [Architecture](#architecture)
- [Installation and quick start](#installation-and-quick-start)
- [Portable folder and settings](#portable-folder-and-settings)
- [CLI commands and exit codes](#cli-commands-and-exit-codes)
- [Custom packs and languages](#custom-packs-and-languages)
- [Scope and non-goals](#scope-and-non-goals)

## Why Seasonify

- **Native 60 Hz desktop overlay with zero background UI RAM.** Renders per-monitor click-through layers via Direct3D 11, Direct2D, and DirectComposition respecting mixed Windows DPI (100%–200%). The control panel opens in a frameless Edge or Chrome app window and exits completely when closed.
- **Weather modes with live city sync.** Switch between Snow, Rain, Falling Leaves, Live Local Weather (`Open-Meteo` free without a key or `OpenWeatherMap` with your own key), and No Precipitation, with calm, wind, or blizzard physics, day/night rhythm, storm clouds, and post-rain rainbows.
- **Interactive window, taskbar, and focus effects.** Snowdrifts and autumn leaves collect along visible window edges and the taskbar, slide off when dragged, and brush away under your cursor. Focus mode frosts inactive monitors and the area around your active window while keeping your workspace crystal clear.
- **Data-driven wildlife and hot-reloadable packs.** Mix built-in regional birds, owls, woodland creatures, pets, flora, and taskbar vehicles using exact manual counts (year-round) or seasonal `Auto` mode, and drop custom `*.pack.json` packs into `packs/` without restarting.
- **Offline by default and privacy safe.** Zero telemetry, zero global keyboard hooks, zero process injection, and zero packers. The local panel binds strictly to `127.0.0.1` with a 128-bit `BCryptGenRandom` session token and strict `Host` validation.

<img src="docs/screenshots/en/ui-weather-snow.png" alt="Seasonify weather control panel" width="100%" />

<details>
  <summary>More screenshots: Window Effects, Focus Mode, Residents, System</summary>
  <p align="center">
    <img src="docs/screenshots/en/ui-window-effects.png" alt="Window and taskbar effects with interactive preview" width="49%" />
    <img src="docs/screenshots/en/ui-focus-mode.png" alt="Focus mode frost around the active window" width="49%" />
  </p>
  <p align="center">
    <img src="docs/screenshots/en/ui-residents.png" alt="Residents catalog with manual counts, Auto mode, search, and character size" width="49%" />
    <img src="docs/screenshots/en/ui-system.png" alt="System settings including fullscreen pause, screen capture hiding, battery saver, and world persistence" width="49%" />
  </p>
</details>

## Architecture

```mermaid
flowchart LR
  Win32["Win32 Desktop & DPI\nWindows · Taskbar · Cursor"] --> Sim["Deterministic 60 Hz Core\nseasonify-core · GenArena"]
  Packs["Packs & Locales\npacks/*.pack.json · locales/*.json"] --> Sim
  Sim --> Render["Direct2D & DirectComposition\nPer-Monitor Click-Through Overlay"]
  Tray["System Tray\nPause · Presets · Exit"] <--> Host["Seasonify.exe Host\nseasonify-engine"]
  Host <--> Sim
  Host <--> WebUI["Embedded Control Panel\n127.0.0.1 + CSPRNG Token"]
  Host --> Store["Portable Storage\n./data/state.json · world.snapshot.json"]
  Host -. "Optional (Local weather)" .-> Net["WinHTTP Worker\nOpen-Meteo · OpenWeatherMap"]
```

## Installation and quick start

1. Download `Seasonify-vX.Y.Z-win-x64-portable.zip` (and optional `.sha256` checksum) from [GitHub Releases](https://github.com/rizias/seasonify/releases/latest).
2. Extract the archive into any user-writable folder (for example, `D:\Apps\Seasonify`).
3. Run `Seasonify.exe`.
4. Left-click the snowflake icon in the Windows system tray to open the control panel. Right-click it to pause/resume, switch presets, or exit.

> [!NOTE]
> Because `Seasonify.exe` is an unsigned open-source portable binary, Windows SmartScreen may show **Windows protected your PC** on first launch. Click **More info → Run anyway** after verifying the SHA-256 hash from the release page.

To verify the downloaded archive checksum in PowerShell:

```powershell
Get-FileHash .\Seasonify-v0.1.0-win-x64-portable.zip -Algorithm SHA256
```

## Portable folder and settings

All runtime files stay next to `Seasonify.exe`—nothing is written to `%APPDATA%` or `Program Files`.

| Path | Purpose |
| --- | --- |
| `Seasonify.exe` | 60 Hz overlay engine, tray controller, CLI tools, and embedded offline HTML control panel |
| `packs/` | External `*.pack.json` packs and sprite sheets (hot-reloaded automatically) |
| `locales/` | Interface and tray translations (`en.json`, `ru.json`, or custom languages) |
| `assets/icons/` | Tray and application icons |
| `data/state.json` | Preferences, active preset, and custom user presets (created automatically) |
| `data/world.snapshot.json` | Saved persistent world state between sessions (when enabled) |
| `data/crash.log` | Bounded runtime panic and overlay error log (max `256 KiB`) |

Key settings stored in `data/state.json` and controlled from **System**:

| Setting (`data/state.json`) | Env override | Default | Effect |
| --- | --- | --- | --- |
| `maxEntities` | — | `512` | Live entity arena capacity (`16..=65536`) |
| `pauseOnFullscreen` | — | `true` | Pause and clear the monitor hosting a fullscreen app or game |
| `excludeFromCapture` | — | `true` | Hide overlay from screen recordings, OBS, and screenshots |
| `batterySaver` | — | `true` | Throttle overlay to 30 FPS when running on laptop battery |
| `autostartHkcu` | — | `false` | Launch at Windows sign-in (`HKCU\...\Run`, no admin rights) |
| `persistWorld` | — | `true` | Save and restore persistent world entities between runs |
| `language` | — | `system` | Interface language (`system`, `en`, `ru`, or custom locale code) |

## CLI commands and exit codes

Run `Seasonify.exe` from PowerShell or Command Prompt to inspect versions, validate packs, or run diagnostics:

| Command | Description |
| --- | --- |
| `Seasonify.exe` | Start the live multi-monitor desktop overlay and tray icon |
| `Seasonify.exe --help` (`-h`) | Print CLI usage, flags, and exit codes |
| `Seasonify.exe --version` (`-V`) | Print the installed version (`Seasonify X.Y.Z`) |
| `Seasonify.exe --validate-pack <file>` | Validate a single `*.pack.json` file and referenced sprite atlases |
| `Seasonify.exe --validate-packs` | Validate all `*.pack.json` files inside `./packs` |
| `Seasonify.exe --preview-pack <file>` | Validate and preview a pack inside a standalone sandbox window |
| `Seasonify.exe --sandbox` | Open the standalone preview sandbox window |
| `Seasonify.exe --perf-bench <Ns> [--stress-max]` | Run a headless simulation and software-render benchmark (`1..=3600s`) |
| `Seasonify.exe --headless-smoke` | Execute one headless 60 Hz simulation tick and exit |
| `--test-run <Ns>` | Combine with overlay/sandbox modes to auto-exit after `N` seconds (`1..=3600`) |

Example output:

```powershell
.\Seasonify.exe --version
Seasonify 0.1.0
```

| Exit code | Class | Meaning |
| --- | --- | --- |
| `0` | Success | Command succeeded |
| `1` | Runtime | Failed pack validation or OS initialization error |
| `2` | Usage | Unknown, duplicate, or conflicting CLI flag, or missing/invalid argument value |

## Custom packs and languages

Drop any external `*.pack.json` folder into `packs/` beside `Seasonify.exe` and validate it before reloading:

```powershell
.\Seasonify.exe --validate-pack .\packs\my-pack\my-pack.pack.json
.\Seasonify.exe --preview-pack .\packs\my-pack\my-pack.pack.json
```

If an edited pack has an error, Seasonify keeps the last valid version loaded instead of crashing.

To add a UI and tray language, copy [locales/en.json](locales/en.json) to `locales/<code>.json`, update `code` and `nativeName`, translate the strings, and restart `Seasonify.exe`.

Further documentation:

- [docs/REGIONAL_PACKS.md](docs/REGIONAL_PACKS.md) — Pack SDK v3 authoring guide for entities, sprites, rigs, weather, and localization.
- [docs/WORLD_ARCHITECTURE_V1.md](docs/WORLD_ARCHITECTURE_V1.md) — simulation architecture, lock-free rendering loop, IPC, and background workers.
- [CHANGELOG.md](CHANGELOG.md) and [LICENSE](LICENSE) — release history and MIT license.

## Scope and non-goals

- **Offline by default.** Makes zero network calls unless you explicitly enable **Local weather** (`Open-Meteo` or `OpenWeatherMap`).
- **No self-updater or system installs.** Never modifies itself in place, installs Windows services, or writes outside its portable folder (unless you opt into **Launch at startup**, which writes a single `HKCU` user Run entry).
- **No telemetry or dangerous hooks.** Zero analytics, zero global keyboard hooks (`SetWindowsHookEx`), zero process injection, and zero executable packers.
- **Windows 10/11 (x64) only.** macOS and Linux builds are out of scope.

# Seasonify · Architecture

The Windows host (`seasonify-engine`) supplies desktop observations, climate inputs, and settings to the deterministic 60 Hz simulation in `seasonify-core`. Each tick produces one `MonitorFrame` per monitor. The renderer consumes those frames without modifying simulation state.

## Workspace

The workspace consists of three pure Rust crates:

- `seasonify-core`: deterministic simulation world, Pack SDK v3 loader and validator, `ScenePainter`, and software rasterizer. Zero Windows calls and zero disk or network I/O.
- `seasonify-ipc`: JSON-over-Named-Pipe wire protocol (`\\.\pipe\Seasonify.v1.<username>`, protocol v2) and authoritative `StateService`.
- `seasonify-engine` (`Seasonify.exe`): Win32 host with Direct3D 11 / Direct2D / DirectComposition overlays, system tray controller, built-in loopback HTTP control panel, and background off-lock workers.

## Content and live state

The same Pack SDK v3 loader and validator process [embedded definitions](../packs/builtin/) and external `*.pack.json` files. `ContentRegistry` resolves IDs and tags so instances reference shared compiled definitions. Rust code contains zero species-specific hardcoding.

A dynamic `GenArena<EntityInstance>` holds every live entity, including loose parts and projectiles. Settings control capacity from `16..=65_536` slots (default `512`). Each instance is plain data (POD, `<= 1024 B`). Handles combine a slot index with a generation counter so stale references cannot address replacement occupants. A 64-DIP `FlatSpatialGrid` accelerates neighborhood queries.

The arena, command queue, scratch buffers, and frame vectors reuse pre-allocated capacity. The steady-state 60 Hz simulation tick performs `0` heap allocations. Loading content and resizing arena capacity run outside the tick.

## Simulation

The 16 pure systems in [world/systems/](../crates/seasonify-core/src/world/systems/) operate strictly on simulation state:

| Responsibility | Systems |
| --- | --- |
| Reconcile monitor/window geometry, population, and nearby candidates | topology, spawn, grid |
| Evaluate rules, move instances, and resolve attachments | brain, locomotion, anchor |
| Update stages, connected parts, and poses | lifecycle, assembly, animation |
| Simulate precipitation, accumulated cover, edge ornaments, and sky layers | particle, cover, decor, atmosphere |
| Apply queued mutations, emit frames, and capture persistent records | command, emit, persistence |

`WorldCommandBuffer` defers structural mutations such as spawning and removing entities until `apply_commands` runs, allowing systems to traverse the current population deterministically.

## Rendering and control panel

`MonitorFrame` carries the monitor ID, topology epoch, dimensions, DPI, theme, and five generic visual collections (`entities`, `particles`, `cover`, `decor`, `atmosphere`). `ScenePainter` draws them through `DrawTarget` for software rendering and the Direct2D backend. DirectComposition composites per-monitor click-through overlays in native physical pixels.

The built-in control panel (`assets/ui/`) is embedded directly into `Seasonify.exe` and served over a loopback HTTP listener bound strictly to `127.0.0.1:<ephemeral>`. Every API request and the root page require a 128-bit OS-CSPRNG session token (`BCryptGenRandom`, `X-Seasonify-Token`) and a matching `Host` header. Clicking the tray icon opens the UI in a frameless Edge or Chrome `--app` window attached to a kill-on-close Win32 Job Object so closing the window leaves `0 MB` of UI RAM in the background. The Named Pipe server (`\\.\pipe\Seasonify.v1.<username>`) exposes the same state transitions for automated tooling and tests.

## Background workers and persistence

All disk, registry, and network I/O runs strictly outside the `StateService` mutex shared with the 60 Hz render loop:

- **Settings store (`config_store.rs`)**: atomic locked reads/writes to `./data/state.json` next to `Seasonify.exe`.
- **World snapshot (`persistence_io.rs`)**: copies entities marked `flags.persistent` into a pre-allocated mirror buffer, then writes `./data/world.snapshot.json` on a background thread.
- **Live weather (`weather/worker.rs`)**: optional HTTPS requests to `Open-Meteo` or `OpenWeatherMap` when local weather mode is enabled.

## Languages

The engine tray and control panel discover `./locales/<lang>.json` dynamically (built-in `en.json` and `ru.json`). Locale files supply `code`, `nativeName`, and translation dictionaries. Pack authors supply localized content separately via `names`, `regionLabels`, and `descriptions`. See the [pack authoring guide](REGIONAL_PACKS.md).

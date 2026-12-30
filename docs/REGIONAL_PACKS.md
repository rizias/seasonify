# Pack SDK v3 Authoring Guide

A Seasonify pack is a UTF-8 `*.pack.json` file with `"schemaVersion": 3`. Use `"kind": "addon"` to extend the active scene. Use `"kind": "world"` for a standalone scene. When selected exclusively, that world supplies the scene’s content, including weather, so include the definitions it needs.

## Try a complete pack

Drop a `.pack.json` file directly into `./packs/` or keep it in its own subfolder `./packs/<pack-name>/<pack>.pack.json` beside `Seasonify.exe`. Referenced PNG sprite sheets resolve relative to that pack file's directory.

| Working pack | What to inspect |
|---|---|
| [hedgehog](../packs/hedgehog/hedgehog.pack.json) | Self-contained subfolder sprite-sheet addon with default English `name` and cursor-curl behavior |
| [grimdark-gothic](../packs/examples/grimdark-gothic/grimdark-gothic.pack.json) | Edge decor, atmospheric layers and animated rigs |
| [foggy-town](../packs/examples/foggy-town/foggy-town.pack.json) | Ash particles that deposit cover beneath fog |
| [glider-arena](../packs/examples/glider-arena/glider-arena.pack.json) | Free flight, projectiles and contact effects |
| [village-builders](../packs/examples/village-builders/village-builders.pack.json) | Part tags, delivery and blueprint assembly |

Run `Seasonify.exe --validate-pack <file>` first, then `Seasonify.exe --preview-pack <file>` to inspect the result in the sandbox.

```powershell
.\Seasonify.exe --validate-pack .\packs\foggy-town.pack.json
.\Seasonify.exe --preview-pack .\packs\foggy-town.pack.json
```

Give your copy a unique `packId` and use distinct IDs for its definitions. Update references when renaming them. Validate after each change. Hot reload retains the last working version if a replacement fails validation.

The five [built-in packs](../packs/builtin/) use the same schema. Start with `core.pack.json` for shared effects and compare `eurasia.pack.json`, `europe.pack.json`, `japan.pack.json` and `north-america.pack.json` for regional content.

## Translate content and controls

English is the universal default display name. Give any pack, entity, toggle, or calendar overlay a simple `"name": "Woodland Hedgehog"` (stored as `"en"` and used as fallback for every language). Add optional `"names": {"ru": "Лесной ёжик", "fr": "Hérisson"}` translations with BCP-47 language tags whenever you want localized variants. Entities can also provide `regionLabels` for display alongside `regions`. Tag records use `descriptions`. Keep IDs stable across languages.

To add a UI and tray language, copy [locales/en.json](../locales/en.json) to `./locales/<lang>.json`, for example `./locales/fr.json`. Set `code` to `fr` and `nativeName` to `Français`. Translate values in `tray`, `ui`, `builtinPresets` and `countries`, preserving keys and placeholders. Restart Seasonify and select the language in Settings.

## Define an entity

Add a record to `entities` with an `id`, `category`, `names` and `visual`. Use `tags` to describe what other entities can find. Distances use device-independent pixels (DIP) and durations use seconds.

1. Set `spawn.count` and weight eligible `surfaces` such as `windowTop` and `screenBottom`. Filter by `seasons`, `weather`, `timeOfDay` or `when`. For occasional appearances, set `rare.meanIntervalSec` and `rare.durationSec`. Choose `enter` and `exit` independently, for example `{"kind":"offscreenEdge"}` and `{"kind":"dissolve"}`.
2. Select a `locomotion.kind` from the table below.
3. Add `sockets` with an ID, kind, offset or bone, capacity and `acceptsTags`. A `useSocket` action can seek a compatible host.
4. Give each rule in `behaviors` a `when` predicate and an `action`. Set priority, cooldown and duration. Use `onTick`, `onComplete` and `onFail` for effects. For example, a nearby part can trigger `deliverPart`.
5. Define `lifecycle.stages` with `next` transitions and `onEnter` effects. Set `lifecycle.charges.max` and `regrowSec` for renewable resources. Use `health.max`, `regenPerSec` and `health.onDeath` for damageable entities.
6. For a composite object, reference a top-level `blueprints` entry via `blueprint`. Each part specifies accepted tags, a socket and strength. Use `parent` for dependencies and `required` for completion.

| Family | Movement |
|---|---|
| `staticAnchored` | Stay attached and sway |
| `walker` | Walk, run and cross gaps |
| `hopper` | Alternate jumps and rests |
| `crawler` | Crawl along surfaces and optionally burrow |
| `percher` | Hop, fly between perches or cling |
| `freeFlyer` | Steer within an altitude band |
| `wheeled` | Accelerate to cruising speed along a surface |
| `ballistic` | Fall, bounce and settle |
| `projectile` | Travel within a range and apply `onContact` effects |

## Connect visuals and weather

- Define bones, shapes and palette slots in `rigs`. Reference a rig with `visual.kind` set to `proceduralRig` and `visual.rigId`. Map slots in `animMap` to clips in `animations`. For a PNG atlas use `spriteSheet`.
- Define shape, colors, motion and lifetime in `particles`. Entity `emitters` and `weather.precipitation` entries reference particles by ID. In Foggy Town, `foggy.ash` deposits `foggy.ash-layer` through `onLand.depositMedium`. The matching `surfaceMedia` record controls depth, decay and appearance.
- Attach `decor` strands or hangers to edges. Define fog, tint or clouds in `atmosphere` and reference layer IDs from matching `weather` entries.
- Expose optional content through `toggles`. Give each switch an `id`, localized `names` and a Boolean `default`. Set `gate` on the controlled entity or layer to the switch ID.

See the [v3 schema reference](../spec/02-pack-schema-v3.md) for field names, validation limits and JSON examples.

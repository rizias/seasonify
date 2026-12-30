# 02 · Pack SDK v3 · Справочник формата

Файл `*.pack.json` содержит JSON в UTF-8. Ключи записываются в `camelCase`. Ниже приведены фрагменты записей. Полные рабочие миры в `packs/examples/` показывают, как связать разделы между собой.

- [grimdark-gothic](../packs/examples/grimdark-gothic/) — декор и анимация
- [foggy-town](../packs/examples/foggy-town/) — осадки, покров и туман
- [glider-arena](../packs/examples/glider-arena/) — полёт и контактные эффекты
- [village-builders](../packs/examples/village-builders/) — сборка по чертежу

## 1. Файл пака

```json
{
  "schemaVersion": 3,
  "packId": "author.garden",
  "kind": "addon",
  "names": {"en": "Garden", "ru": "Сад", "fr": "Jardin"},
  "version": "1.0.0",
  "regions": ["*"],
  "seasons": ["spring", "summer"],
  "tags": [{"id": "flyer", "descriptions": {"en": "Can fly", "ru": "Летает"}}],
  "toggles": [{"id": "garden.flight", "names": {"en": "Flight", "ru": "Полёт"}, "default": true}],
  "particles": [], "weather": [], "surfaceMedia": [], "decor": [], "atmosphere": [],
  "rigs": [], "animations": [], "blueprints": [], "entities": [], "calendarOverlays": []
}
```

Внешние файлы лежат в `./packs/` рядом с `Seasonify.exe`. Встроенные определения из [packs/builtin/](../packs/builtin/) проходят тот же загрузчик и валидатор. `addon` дополняет сцену. При исключительном выборе `world` содержимое сцены определяет выбранный мир. Поле `gate` связывает сущность, правило или слой с `id` переключателя.

Ключи словарей переводов — произвольные языковые теги BCP-47, например `fr-CA`. Поле `names` задаёт названия паков, сущностей, переключателей и календарных событий. У сущности `regionLabels` содержит подписи регионов, а `regions` задаёт фильтр. В `tags` поле `descriptions` описывает тег. Описание самого пака `description` — строка.

Настройки и трей загружают языки из `./locales/<lang>.json`. Скопируйте [en.json](../locales/en.json), укажите `code` и `nativeName`, переведите значения в `ui`, `tray`, `builtinPresets` и `countries` и перезапустите приложение.

## 2. Валидация

| Проверка | Правило |
|---|---|
| чтение файла | только через симлинк-безопасный дескриптор (`FILE_FLAG_OPEN_REPARSE_POINT`), без перехода по ссылке |
| размер JSON | ≤ 8 МиБ на файл (защита парсера) |
| картинка | PNG, ≤ 4096×4096, ≤ 64 МиБ RGBA на атлас; сумма атласов — ≤ 512 МиБ |
| числа | все `f32` конечны; скорости 0…20 000 DIP/с; радиусы 0…10 000 DIP; длительности 0…86 400 с |
| деревья | `TriggerPredicate` глубина ≤ 4, узлов ≤ 32; чертёж ≤ 256 деталей, вложенность ≤ 4; риг ≤ 32 кости, ≤ 256 фигур |
| правила | `priority` 0…199; `cooldownSec ≥ 0.1`; `maxDurationSec ≤ 600` |
| ссылки | все `rigId`, `clip`, `particle`, `medium`, `blueprint`, `tag` разрешаются |
| циклы | `spawnChild` не образует цикл рождения без `cooldownSec` у правила |
| hot reload | при ошибке остаётся последняя рабочая версия пака  |

Проверка файла выполняется командой `Seasonify.exe --validate-pack <file>`. Для просмотра используйте `Seasonify.exe --preview-pack <file>`.

## 3. Сущность `EntityDef`

```jsonc
{
  "id": "garden.glider",
  "aliases": [],
  "gate": "garden.flight",
  "category": "bird",              // bird | groundCritter | pet | insect | flora | prop | vehicle | structure | projectile | part
  "names": {"en": "Garden glider", "ru": "Садовый планёр"},
  "regionLabels": {"en": "Europe", "ru": "Европа"},
  "tags": ["flyer"],
  "sizeDip": [28, 24], "scaleRange": [0.9, 1.1],
  "genomeRanges": { "sizeJitter": [0.9, 1.1], "tempoRange": [0.8, 1.2] },
  "zLayer": 12,
  "flags": { "evictable": false, "persistent": true },
  "spawn": {"count": 2, "surfaces": {"air": 1}},
  "locomotion": {"kind": "freeFlyer", "maxSpeedDipS": 80, "altitudeBandDip": [24, 140]},
  "health": {"max": 30, "regenPerSec": 0, "onDeath": []},
  "visual": {"kind": "proceduralRig", "rigId": "garden.glider-rig"}
}
```

Добавьте риг `garden.glider-rig` в `rigs`. Поле `category` задаёт группу в настройках и участвует в ограничении численности.

## 4. `spawn`

```jsonc
{
  "count": 2,                                  // на монитор; пользователь переопределяет
  "surfaces": { "taskbarTop": 1, "windowTop": 2, "screenBottom": 1 },
  "seasons": ["autumn", "winter"],
  "weather": ["snow", "blizzard"],
  "timeOfDay": "night",                        // day | night | any
  "when": { "kind": "always" },                // TriggerPredicate мира
  "rare": { "meanIntervalSec": 1200, "durationSec": 90 },
  "enter": { "kind": "offscreenEdge" },        // inPlace | offscreenEdge | fromCover{medium,minDepthDip} | fromParent | dissolve
  "exit":  { "kind": "offscreenEdge" }         // так же
}
```

## 5. `locomotion` — каталог

| `kind` | Поля |
|---|---|
| `staticAnchored` | `swayStiffness`, `swayDamping` |
| `walker` | `walkSpeedDipS`, `runSpeedDipS`, `maxJumpGapDip`, `crossMonitors` |
| `hopper` | `hopDistanceDip`, `hopHeightDip`, `restIntervalSec: [a, b]`, `gravityDipS2` |
| `crawler` | `crawlSpeedDipS`, `canBurrow` |
| `percher` | `hopSpeedDipS`, `flightSpeedDipS`, `canClingVertical`, `affectedByWind` |
| `freeFlyer` | `maxSpeedDipS`, `turnRateDegS`, `altitudeBandDip: [min, max]`, `altitudeFrom: surface / screenBottom / screenTop`, `wander` |
| `wheeled` | `cruiseSpeedDipS`, `accelDipS2`, `wheelRadiusDip`, `crossMonitors`, `enterExitOffscreen`, `direction: leftToRight / rightToLeft / either` |
| `ballistic` | `gravityDipS2`, `drag`, `bounce`, `spin`, `restOnSurface` |
| `projectile` | `speedDipS`, `gravityDipS2`, `homing: 0..1`, `maxRangeDip`, `onContact: { targetTags, effects }` |


## 6. `sockets`

```jsonc
[ { "id": "branch-1", "kind": "perch", "offsetDip": [-14, -60], "capacity": 1, "acceptsTags": ["flyer"] },
  { "id": "trunk",    "kind": "cling", "bone": "trunk", "capacity": 1 },
  { "id": "gun",      "kind": "muzzle", "offsetDip": [18, -4] } ]
```

`kind`: `perch` | `cling` | `seat` | `attach` | `carry` | `muzzle` | `custom` (+ `customTag`).

## 7. Поведение: правила, триггеры, действия, эффекты

```jsonc
{ "id": "hunt-worm", "priority": 40, "cooldownSec": 2, "maxDurationSec": 12, "interruptible": true,
  "when":   { /* TriggerPredicate */ },
  "action": { /* BehaviorAction */ },
  "onTick": [ /* Effect */ ], "onComplete": [ /* Effect */ ], "onFail": [ /* Effect */ ] }
```

### 7.1 Триггеры `TriggerPredicate`

| `kind` | Поля |
|---|---|
| `always` | — |
| `nearEntityWithTag` | `tag`, `radiusDip`, `requiresFreeSocket?` |
| `entityWithTagApproaching` | `tag`, `radiusDip` |
| `cursorWithin` | `radiusDip`, `maxCursorSpeedDipS?` |
| `surfaceMediumAbove` | `medium`, `minDepthDip` |
| `weatherMatches` | `styles`, `seasons` |
| `hostWindowEvent` | `event: minimized / shaken / dragged / closed` |
| `idleFor` | `minSec` |
| `timeOfDay` | `phase: day / night` |
| `stageIs` | `stage` |
| `hasCharge` | `min` |
| `hpBelow` | `fraction` |
| `carrying` | `tag?` |
| `assemblyMissing` | `blueprintTag?` |
| `chance` | `perSec` |
| `all` / `any` / `not` | `items` / `inner` |

### 7.2 Действия `BehaviorAction`

| `kind` | Поля |
|---|---|
| `roamSurface` | — |
| `approachAndInteract` | `targetTag`, `stopDistDip`, `clip`, `claimMode` |
| `approachCursorAndReact` | `clip` |
| `evadeCursor` | `exitRadiusDip` |
| `evadeTags` | `threatTags`, `triggerRadiusDip`, `exitRadiusDip`, `fleeMode` |
| `useSocket` | `targetTag`, `socketKind`, `maxTravelSec`, `dwellSec`, `performClip`, `undockMode` |
| `traverseAndClearMedium` | `targetMedia`, `targetResidualDip`, `bladeOffsetDip`, `sweepDebrisTags`, `sprayParticle` |
| `playClipInPlace` | `clip` |
| `emergeFromSurface` / `burrowIntoSurface` | `clip`, `windupSec` |
| `leapToNearbyLedge` | — |
| `restInPlace` | `clip`, `minSec`, `maxSec`, `wakeOn: [TriggerPredicate]` |
| `carry` | `targetTags`, `stopDistDip`, `clip` |
| `dropCarried` | `where: here / socket{targetTag, socketKind}` |
| `deliverPart` | `partTags`, `toBlueprintTag`, `maxTravelSec` |
| `selfAssemble` | `partTags`, `searchRadiusDip` |
| `fireProjectile` | `projectile` (id сущности), `targetTags`, `rangeDip`, `spreadDeg`, `muzzleSocket`, `burst`, `burstIntervalSec` |
| `followTarget` | `targetTags`, `keepDistDip` |
| `patrol` | `waypoints: surface / band`, `pauseSec` |

### 7.3 Эффекты `Effect`

| `kind` | Поля |
|---|---|
| `emitParticles` | `particle` (id `ParticleDef`), `count`, `speedDipS`, `colorHex?` |
| `impulseTarget` | `impulse: shake / despawnConsumed / startle / push{dipS}` |
| `modifySurfaceMedium` | `medium`, `deltaDip`, `radiusDip` |
| `visualWaveArc` | `colorHex`, `rings` |
| `spawnChild` | `entity`, `offsetDip`, `velocityDipS`, `count` |
| `damage` / `heal` | `amount`, `radiusDip`, `targetTags` |
| `detachParts` | `partIds / all`, `impulseDipS` |
| `setStage` | `stage` |
| `addTags` / `removeTags` | `tags`, `durationSec?` |
| `cutDecor` | `radiusDip` |

## 8. `lifecycle`

```jsonc
{ "stages": [
    { "id": "sprout", "clip": "dandelion-sprout", "minSec": 8,
      "next": [ { "to": "flower", "when": { "kind": "timer" } } ] },
    { "id": "flower", "clip": "dandelion-flower",
      "next": [ { "to": "bud", "when": { "kind": "night" } },
                { "to": "puff", "when": { "kind": "timer", "sec": 14 } } ] },
    { "id": "puff", "clip": "dandelion-puff",
      "next": [ { "to": "gone", "when": { "kind": "any", "items": [ { "kind": "cursorPuff" }, { "kind": "windAbove", "dipS": 42 } ] } } ],
      "onEnter": [] },
    { "id": "gone", "onEnter": [ { "kind": "emitParticles", "particle": "builtin.dandelion-seed", "count": 4, "speedDipS": 40 },
                                 { "kind": "spawnChild", "entity": "builtin.dandelion", "offsetDip": [86, 0] } ],
      "despawn": true } ],
  "charges": { "max": 6, "regrowSec": 14 } }
```

## 9. `emitters`

```jsonc
[ { "particle": "builtin.sakura-petal", "ratePerSec": 0.9, "fromBone": "crown",
    "when": { "kind": "stageIs", "stage": "bloom" } } ]
```

## 10. Мир без сущностей: частицы, погода, покров, оформление, атмосфера

### 10.1 `ParticleDef`

```jsonc
{ "id": "silent.ash",
  "shape": { "kind": "flake" },          // dot | flake | streak | leaf | petal | spark | rig{rigId} | sprite{sheet,frame}
  "sizeDip": [1.5, 4], "colors": ["#BFB8AE", "#8C857C"], "alpha": [0.5, 0.9],
  "gravityDipS2": 18, "drag": 0.6, "windFactor": 1.2, "spinDegS": [-40, 40], "flutter": 0.8,
  "lifetimeSec": [6, 12], "fadeOutSec": 1.5,
  "onLand": { "depositMedium": "silent.ash-layer", "depositDip": 0.02, "splash": null } }
```

Поле `onLand.depositMedium` ссылается на `id` из `surfaceMedia`.

### 10.2 `WeatherMappingDef` — что падает с неба

```jsonc
{ "when": { "seasons": ["winter"], "styles": ["snow", "blizzard"] },
  "precipitation": [ { "particle": "builtin.snowflake", "ratePerSecPerKpx": 9, "intensityFrom": "precipitation" } ],
  "atmosphere": ["builtin.storm-clouds"] }
```

Пак `kind: "world"` в режиме «только он» полностью заменяет встроенные сопоставления погоды.

### 10.3 `SurfaceMediumDef` — покров

Задайте `id`, `seasons`, `maxHeightDip`, `growthMode`, `renderStyle`, `primaryColor`, `highlightColor` и `shadowColor`. Дополнительные поля включают `onCursorBrush: { emitParticle, strength }`, `onWindowDrag: { shedAsParticle, shedAsEntity?, minDepthDip }`, `meltBelowTempC`, `meltRateDipS`, `sprite` для текстуры автора.

### 10.4 `DecorDef` — оформление кромок

```jsonc
{ "id": "grimdark.guts",
  "kind": "strand",                        // strand | hanger
  "attachTo": ["windowTop", "screenTop"],
  "when": { "seasons": [], "weather": [] },
  "strand": { "segmentDip": 10, "sagFraction": 0.18, "stiffness": 0.4, "windFactor": 0.5,
              "rope": { "widthDip": 5, "colors": ["#7A1F1F", "#4A0E0E"] },
              "ornaments": [ { "everyDip": 40, "shape": { "kind": "rig", "rigId": "grimdark.drip" }, "emitter": { "particle": "grimdark.blood-drop", "ratePerSec": 0.2 } } ] },
  "cut": { "byCursor": true, "minCursorSpeedDipS": 600, "piece": "grimdark.gut-piece" } }
```

- `strand` — нить с провисанием (гирлянда, кишки, цепь, паутина); моделируется цепочкой точек (верле), качается от ветра и окна.
- `hanger` — растущие вниз висюльки (сосульки, сталактиты): `growth: { when, rateDipS, maxLenDip }`, `drip: { particle, ratePerSec }`.
- `cut.piece` — id сущности (`ballistic`), которая рождается из срезанного куска и падает по физике.

### 10.5 `AtmosphereLayerDef`

| `kind` | Поля |
|---|---|
| `fogBank` | `density`, `colors`, `heightFraction`, `driftDipS`, `noiseScale` |
| `tint` | `colorHex`, `alpha`, `blend` |
| `cloudBand` | `coverage`, `colors`, `lightning?` |
| `rainbow` | `when`, `durationSec` |
| `windStreaks` | `density`, `colorHex` |
| `cornerFrost` | `growthRate`, `colorHex` |
| `glow` | `when`, `colorHex`, `radiusDip` |



## 11. Визуал

```jsonc
"visual": { "kind": "proceduralRig", "rigId": "builtin.goose",
            "palette": { "body": "#F2F2EE" },
            "paletteByTheme": { "fluent": { "body": "#FFFFFF" }, "pixelArt": { "body": "#EEEEEE" } } }
"visual": { "kind": "spriteSheet", "sheetPath": "nurse.png", "frameWPx": 64, "frameHPx": 96, "pivotPx": [32, 92], "pixelArt": false }
```

В `rigs` задайте `id`, `defaultPalette` и `bones`. Фигуры в `bones[].shapes` используют ключ `shape` и цвет из `colorSlot`. Ссылки `animMap` ведут к клипам из `animations`.

## 12. `BlueprintDef` — чертёж составной сущности

```jsonc
{ "id": "builtin.snowman",
  "parts": [
    { "id": "base",   "acceptsTags": ["snowball:large"],  "socket": { "offsetDip": [0, 0] },   "strength": 900, "required": true },
    { "id": "middle", "acceptsTags": ["snowball:medium"], "parent": "base",   "socket": { "offsetDip": [0, -34] }, "strength": 420, "required": true },
    { "id": "head",   "acceptsTags": ["snowball:small"],  "parent": "middle", "socket": { "offsetDip": [0, -26] }, "strength": 300, "required": true },
    { "id": "arm-l",  "acceptsTags": ["twig"],   "parent": "middle", "socket": { "offsetDip": [-14, -30] }, "strength": 160 },
    { "id": "arm-r",  "acceptsTags": ["twig"],   "parent": "middle", "socket": { "offsetDip": [14, -30] },  "strength": 160 },
    { "id": "nose",   "acceptsTags": ["carrot"], "parent": "head",   "socket": { "offsetDip": [6, -12] },   "strength": 120 },
    { "id": "hat",    "acceptsTags": ["hat"],    "parent": "head",   "socket": { "offsetDip": [0, -24] },   "strength": 80 } ],
  "cascade": true }
```

Стадии собираемой сущности задаются в её `lifecycle` условиями `assemblyComplete` / `assemblyBelow`.

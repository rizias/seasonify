# 01 · Архитектура живого мира Seasonify v3 (справочник)

> Справочник архитектуры живого мира Seasonify v3.

## 1. Главный закон

**Движок знает только механизмы. Всё, что видно на экране, приходит из паков.**

- В коде ядра (`crates/seasonify-core/src`) нет ни одного имени конкретной вещи: вида, растения, машины, частицы, украшения. Нет строк вида `critter.*`, нет структур вида `GooseAgent`, нет `match` по виду.
- Встроенный зимне-летний мир — это **встроенный пак** в том же JSON-формате, что и внешние паки (`packs/builtin/*.pack.json`, встраивается через `include_str!`). Rust-код, собирающий `EntityDef` руками (`registry/builtin_packs.rs`), удаляется.
- Добавить ежа, черепа, коляску, глайдер, кишки, пепел, туман = добавить данные в пак. Ни строчки Rust.

## 2. Шесть видов содержимого мира

| Вид | Что это | Где живёт | Сколько | Считается в «макс. объектов» |
|---|---|---|---|---|
| **Сущность** | вещь со своим поведением или физикой: зверь, птица, растение, машина, деталь, снаряд, упавшая шляпа | `GenArena<EntityInstance>` | сотни–тысячи | **да** |
| **Частица** | точка без мозга: снежинка, пепел, лепесток, искра, капля крови | `ParticlePool` на монитор | тысячи | нет (своя настройка «плотность частиц») |
| **Покров** | высота слоя вдоль поверхности: лежащий снег, трава, листва, лужи | `CoverField` на (монитор, поверхность) | — | нет |
| **Оформление** | украшение кромок: гирлянды, сосульки, кишки, цепи, паутина | `DecorField` на кромку | — | нет |
| **Атмосфера** | слой на весь монитор: туман, тучи, радуга, иней в углах, ночное свечение, ветер | `AtmosphereState` на монитор | — | нет |
| **Погода/климат** | сезон, температура, осадки, ветер, день/ночь | `ClimateDirector` (есть) | 1 | нет |

Граница «сущность или нет»: **если вещь можно сбить, унести, собрать, она реагирует или у неё своя траектория, которую видно дольше пары секунд, — это сущность.** Травинка — часть покрова. Летящая снежинка — частица. Упавшая шляпа, срезанный кусок кишки, шар снеговика — сущности.

## 3. Хранилище сущностей

### 3.1 `GenArena<T>` — поколенческая арена с ёмкостью из настроек

- Замена `FixedGenArena<T, const CAP>`: ёмкость задаётся при создании (`GenArena::with_capacity(n)`), память под все слоты выделяется **один раз** (`Box<[GenSlot<T>]>`).
- В тике 60 Гц аллокаций нет. При смене настройки «Максимум объектов» арена пересоздаётся **между тиками**: живые сущности переносятся, при уменьшении сначала удаляются `evictable`, затем самые новые.
- `EntityInstanceId { slot: u32, generation: u32 }`; поколение монотонно и не равно нулю (как сейчас). Устаревший id → `None`.
- Ёмкость: по умолчанию 512, минимум 16, максимум 65 536. Потолка «128» больше нет.
- Когда арена полна, новая сущность не рождается: `insert` возвращает `None`, спавн тихо пропускает, а `evictable`-сущность (обломки, упавшие предметы) с наименьшим остатком TTL уступает место **только** сущности с `evictable = false`. Это единственная реакция на переполнение: ни «притормаживания», ни зависания.

### 3.2 `EntityInstance` — единственная структура живой сущности

Хранится по значению в слоте. **Размер фиксирован:** внутри нет `String`, `Vec`, `Box`, `HashMap`, `Arc`. Нет полей под конкретный вид.

| Поле | Тип | Назначение |
|---|---|---|
| `def` | `EntityDefId` (u16) | ссылка на неизменяемый `CompiledEntityDef` |
| `monitor` | `MonitorInstanceId` | текущий монитор |
| `anchor` | `Anchor` | к чему привязана (раздел 3.3) |
| `kin` | `Kinematics` | `pos`, `vel`, `facing_right`, `grounded`, `rotation_rad`, `spin` |
| `loco` | `LocomotionState` | фаза движения и её таймер (раздел 5.2) |
| `brain` | `BrainState` | микрособытие и кулдауны (раздел 5.4) |
| `anim` | `AnimState` | `slot: AnimSlot`, `clip: ClipId`, `t: f32`, `pose: PoseBuf` |
| `life` | `LifeState` | `stage: u8`, `stage_t`, `hp: f32`, `charges: u8`, `charge_t`, `ttl: Option<f32>`, `age_sec: f64` |
| `assembly` | `AssemblyState` | для составных: `filled: PartMask` (256 бит), `parent: Option<EntityInstanceId>` |
| `carry` | `Option<EntityInstanceId>` | кого/что несёт |
| `tags` | `TagMask` (`[u64; 4]`, 256 тегов) | статические теги вида + динамические (`sleeping`, `startled`, `carried`, `attached`) |
| `genome` | `Genome` | `size_mul`, `tempo_mul`, `appetite`, `boldness` из `GenomeRanges` |
| `rng` | `SplitMix64` | личный генератор, seed = `hash(world_seed, slot, generation)` |
| `flags` | `EntityFlags` (bitflags) | `evictable`, `persistent`, `no_brain` |

`PoseBuf` — фиксированный массив поз костей длиной `MAX_RIG_BONES` (= 32) плюс кадр спрайтшита.

### 3.3 `Anchor` — к чему привязана сущность

| Вариант | Данные | Пример |
|---|---|---|
| `Surface` | `surface: SurfaceRef`, `offset_x: f32` | кот на панели задач, дерево на верху окна |
| `Socket` | `host: EntityInstanceId`, `socket: u8` | птица на ветке сакуры, шар снеговика на нижнем шаре, механоид в кабине глайдера |
| `Free` | — | летит, падает, снаряд |

`SurfaceRef` = `TaskbarTop(monitor)` | `ScreenBottom(monitor)` | `ScreenTop(monitor)` | `WindowTop(WindowInstanceId)` | `WindowBottom(WindowInstanceId)`.

Правила (выполняет `anchor_system`):
- Окно сдвинули → сущности на нём получают импульс, равный ускорению окна (раздел 6.3).
- Окно закрыли, свернули или его кромка ушла за экран → сущность переходит в `Free` и падает (системный приоритет 200+).
- Хозяин сокета исчез (`arena.get(host) == None`) → сущность переходит в `Free`.

## 4. Неизменяемые данные вида: `CompiledEntityDef`

Компилируется из `EntityDef` пака при загрузке; в тике 60 Гц строк нет: все теги — `TagId`/`TagMask`, клипы — `ClipId`, риги — `RigId`.

| Поле | Откуда |
|---|---|
| `category`, `tags`, `size_dip`, `scale_range`, `z_layer`, `genome_ranges` | как в v2 |
| `locomotion: LocomotionSpec` | раздел 5.2 |
| `behaviors: [CompiledRule]` (≤ 16) | раздел 5.4 |
| `spawn: SpawnRule` | раздел 5.1 |
| `lifecycle: LifecycleDef` | раздел 5.5 |
| `health: Option<HealthDef>` | раздел 5.6 |
| `sockets: [SocketDef]` | раздел 5.3 |
| `blueprint: Option<BlueprintId>` | раздел 5.7 |
| `emitters: [EmitterDef]` | раздел 5.8 |
| `visual: VisualDef` + `anim_slots: AnimSlot → ClipId` | раздел 7 |
| `flags` (`evictable`, `persistent`) | данные пака |

Полный формат JSON — в `02-pack-schema-v3.md`.

## 5. Кирпичики поведения (механизмы движка)

Каждый кирпичик — общий механизм, параметры которого задаёт пак. Новый кирпичик добавляется в движок только тогда, когда сценарий нельзя собрать из существующих.

### 5.1 Появление — `spawn_system`

- `count`: целевое число на монитор (по умолчанию из пака; пользователь переопределяет в настройках по id сущности). **Формул нет.**
- `surfaces`: список разрешённых поверхностей с весами (`taskbarTop`, `screenBottom`, `screenTop`, `windowTop`, `windowBottom`, `air`).
- Условия: `seasons`, `weather`, `timeOfDay` (`day` | `night` | `any`), `calendar`, `when: TriggerPredicate`.
- Редкость: `rare: { meanIntervalSec, durationSec }`: «Пирамидоголовый появляется в среднем раз в 20 минут и уходит через 90 секунд».
- Вход: `enter: inPlace | offscreenEdge | fromCover{medium, minDepthDip} | fromParent` (снежный шар рождается из сугроба, механоид — из взорванного глайдера).
- Уход: когда условие перестало выполняться, сущность уходит так же, как пришла (за край, в покров, растворение).

### 5.2 Движение — `locomotion_system`

`match` идёт **по виду движения**, а не по виду существа:

| `LocomotionSpec` | Параметры | Примеры |
|---|---|---|
| `staticAnchored` | `sway` | дерево, трон, куст |
| `walker` | `walkSpeed`, `runSpeed`, `maxJumpGap`, `crossMonitors` | кот, корги, гусь, Пирамидоголовый, медсестра |
| `hopper` | `hopDistance`, `hopHeight`, `restSec` | кузнечик, заяц, лягушка |
| `crawler` | `speed`, `canBurrow` | червяк |
| `percher` | `hopSpeed`, `flightSpeed`, `canClingVertical`, `wind` | синица, дятел, череп |
| `freeFlyer` (новое) | `maxSpeed`, `turnRateDeg`, `altitudeBandDip: [min, max]` от поверхности или низа экрана | бабочка, светлячок, глайдер |
| `wheeled` | `cruiseSpeed`, `accel`, `wheelRadius`, `crossMonitors`, `enterExitOffscreen` | трамвай, снегоочиститель, коляска |
| `ballistic` (новое) | `gravity`, `drag`, `bounce`, `restOnSurface` | упавшая шляпа, оторванный шар, обломок |
| `projectile` (новое) | `speed`, `gravity`, `homing`, `maxRangeDip` | снаряд глайдера |

- Переход между мониторами — общий, по `contiguous_horizontal_strip`, для всех видов движения с `crossMonitors`.
- Все скорости, высоты, гравитация — **только** из параметров пака, умноженных на `genome.tempo_mul`/`size_mul`.

### 5.3 Сокеты — точки взаимодействия на любой сущности

`SocketDef { id, kind, offset_dip | bone, capacity, acceptsTags }`, где `kind`: `perch` (сесть сверху), `cling` (уцепиться за ствол), `seat` (сесть внутрь/верхом), `attach` (деталь сборки), `carry` (держать груз), `muzzle` (точка выстрела), `custom:<tag>`.

Любая сущность может объявить сокеты, и любая сущность с подходящим правилом может их использовать. Птица садится на сакуру, если у сакуры есть `perch`, а у птицы — правило `useSocket{kind: perch}`. Кромки окон тоже дают виртуальные сокеты `perch` (для совместимости с нынешними птицами).

Занятость сокета — счётчик в хозяине, меняется **только** командами `WorldCommand` в фазе применения (раздел 6.1). Таблиц резервирования нет: если двое пришли к одному месту, второй получает `Failed` и выбирает другое.

### 5.4 Мозг — микрособытия `Триггер → Действие → Успех | Неудача`

- `BrainState { cooldowns: [f32; 16], active: Option<ActiveEvent>, idle_sec: f32, think_phase: u8 }`.
- `ActiveEvent { rule: u8, phase: Approach | Perform | Exit, elapsed: f32, target: Option<EntityInstanceId>, intent: MotionIntent }`.
- Триггеры проверяются не каждый тик, а каждые `think_interval_ticks` (по умолчанию 6 → 10 Гц) со сдвигом `slot % interval`: нагрузка размазана.
- Правила не клонируются: хранится индекс в `def.behaviors`.
- Полосы приоритета: Goal 0–99, Reactive 100–199 (пак), System 200–255 (только движок).
- Действие не меняет чужие сущности напрямую: оно пишет `WorldCommand` (раздел 6.1).
- Каталог триггеров, действий и эффектов — `02-pack-schema-v3.md`, раздел «Поведение».

### 5.5 Жизненный цикл — стадии

`LifecycleDef { stages: [StageDef], charges: Option<ChargeDef> }`.

`StageDef { id, clip, minSec, next: [{ to, when: StageCondition }], onEnter: [Effect], tagsAdd, tagsRemove, behaviorsEnabled: [ruleId] }`.

`StageCondition`: `timer`, `night`, `day`, `season`, `weather`, `windAbove`, `cursorPuff`, `assemblyComplete`, `assemblyBelow{count}`, `hpBelow`, `predicate`.

Примеры: одуванчик (росток → бутон → цветок → пух), сакура (почки → цветёт → листва → голая), снеговик (основание → собран → тает), дом жителей (фундамент → стены → крыша → готов). Длительность не ограничена: процесс может идти час или день.

### 5.6 Здоровье и урон

`HealthDef { max, regenPerSec, onDeath: [Effect] }`. Эффекты `damage{amount, radiusDip, targetTags}`, `heal`. При `hp ≤ 0` выполняются `onDeath`-эффекты (взрыв частиц, `spawnChild` механоидов, отрыв деталей), затем сущность удаляется.

### 5.7 Составные сущности — чертежи

`BlueprintDef { id, parts: [PartDef], stages }`.

`PartDef { id, acceptsTags, socket: offset | bone, parent: Option<partId>, strength, required }`:
- `parent` строит дерево: средний шар стоит на нижнем, голова на среднем, шляпа на голове.
- `strength` — импульс (DIP/с), выше которого деталь отрывается. Тряхнули окно слабо — слетела шляпа. Сильнее — голова. Нижний шар остался.
- Оторвалась деталь → её дети отрываются вместе с ней (каскад) или держатся за неё, если `cascade: false`.
- Деталь — **сущность** с `Anchor::Socket{host, part}`. Оторвалась — перешла в `Free` с `ballistic` и получила скорость окна/курсора.
- Кто ставит детали: любая сущность с правилом `deliverPart{partTags, toBlueprintTag}` (птицы, космодесантники) или сам корень (`selfAssemble`). Деталь берётся из уже лежащих сущностей с подходящим тегом или рождается эффектом.
- Прогресс хранится в `assembly.filled` корня. Стадии чертежа переключаются условиями `assemblyComplete` / `assemblyBelow`.
- Деталь может сама быть составной (нога робота из сегментов). Глубина вложенности ≤ 4, деталей в чертеже ≤ 256.
- Деталь, привязанная к кости рига, двигается вместе с анимацией (шагающий робот).

### 5.8 Эмиттеры частиц на сущностях

`EmitterDef { particle, ratePerSec, burst, fromSocket | bone, when: StageCondition | TriggerPredicate }`: лепестки сакуры в стадии «цветёт», дым из трубы, капли крови, искры из сопла глайдера.

### 5.9 Переноска

Действие `carry{targetTags}` → цель получает `Anchor::Socket{host: carrier, socket: carry}`; `drop` возвращает её в `Free`. Работает для предметов и живых существ (глайдер подбирает механоида).

### 5.10 Место под скрипты (не реализуется сейчас)

`BehaviorAction` — закрытый enum. Под будущее действие `script{module, entry}` (песочница WASM без доступа к ОС) зарезервировано имя варианта; в этой работе он **не** добавляется.

## 6. Тик 60 Гц: системы и порядок

Все системы — свободные функции над явными аргументами. Ни одна не знает имени вида.

| # | Система | Делает |
|---|---|---|
| 0 | `reconcile_topology` | мониторы и окна появились/исчезли |
| 1 | `climate.step` | сезон, погода, ветер, день/ночь (есть) |
| 2 | `spawn_system` | появление и уход по `SpawnRule`, рождение детей из очереди |
| 3 | `anchor_system` | позиции по якорям, импульсы от окон, отрыв по `strength`, падение при потере опоры |
| 4 | `grid_system` | **один** цикл: каждая сущность → `FlatSpatialGrid` (64 DIP) с `TagMask` |
| 5 | `brain_system` | триггеры (со сдвигом), шаг активного действия, `MotionIntent`, `WorldCommand` |
| 6 | `apply_commands` | применение команд по порядку слотов |
| 7 | `locomotion_system` | движение по `LocomotionSpec`, контакты снарядов → команды на следующий тик |
| 8 | `lifecycle_system` | стадии, заряды, TTL, здоровье, смерть |
| 9 | `emitter_system` + `particle_system` | рождение и шаг частиц, оседание в покров |
| 10 | `cover_system` | покров: осадки, таяние, кисть курсора, сдвиг окна, очистка машинами |
| 11 | `decor_system` | оформление: рост, качание, срезание курсором, падение обрывков |
| 12 | `atmosphere_system` | туман, тучи, радуга, иней, свечение |
| 13 | `animation_system` | слот анимации → клип → поза |
| 14 | `emit_frames` | кадр на монитор |
| 15 | `persistence_tick` | раз в 60 с снимок мира отдаётся I/O-потоку |

### 6.1 `WorldCommand` — единственный способ изменить чужую сущность

`Despawn`, `Damage`, `Heal`, `Impulse`, `Startle`, `Shake`, `SpawnChild`, `Attach`, `Detach`, `PickUp`, `Drop`, `OccupySocket`, `ReleaseSocket`, `ModifyCover`, `CutDecor`, `EmitParticles`, `VisualWave`. Буфер — `Vec` ёмкостью `4 × ёмкость арены`, выделенная при создании арены и переиспользуемая; команды сверх ёмкости переносятся на следующий тик (без аллокации), их число идёт в `RuntimeStatus.deferred_commands`. Применение — детерминированно по порядку (слот источника, индекс команды). Команда к исчезнувшей цели — no-op, а источник получает `Failed` на следующем тике.

### 6.2 Детерминизм

- У каждой сущности свой `rng`. Системам погоды/частиц — свой поток на монитор.
- Одинаковые seed + вход → одинаковые кадры.
- Случайные числа сущности не зависят от других сущностей: сущность на другом мониторе, с которой нет взаимодействия, не меняет кадры первого монитора.

### 6.3 Взаимодействия с окнами и курсором (общие механизмы)

| Событие | Механизм |
|---|---|
| окно двигают/трясут | `anchor_system`: импульс сущностям на окне; `cover_system`: сход пласта снега; `decor_system`: качание и обрыв |
| окно свернули/закрыли | сущности и детали падают (`Free` + `ballistic`), покров осыпается частицами |
| курсор ведут по сугробу | `cover_system`: кисть сметает слой и рождает частицы медиума |
| курсор режет сосульку/кишку | `decor_system`: сегмент обрывается и становится сущностью `ballistic` |
| курсор резко смахивает деталь | `anchor_system`: импульс от скорости курсора → отрыв по `strength` |
| курсор рядом с существом | триггер `cursorWithin` в правилах пака |

## 7. Визуал и рендер

### 7.1 Контракт кадра `MonitorFrame`

Остаются только общие списки:

| Поле | Тип |
|---|---|
| `entities` | `Vec<EntityVisual { id: EntityInstanceId, def: EntityDefId, stage: u8, tags: TagMask, visual: Rig{rig, palette, pose} / Sprite{sheet, col, row, pixel_art}, pos, scale, rotation, facing_right, z_layer, alpha }>` (`slot_tie` = `id.slot`) |
| `particles` | `Vec<ParticleVisual { shape: ParticleShapeRef, pos, size, rotation, color, alpha }>` |
| `cover` | `Vec<CoverVisual { style, heights, colors, ... }>` |
| `decor` | `Vec<DecorVisual { kind, points, ornaments, colors }>` |
| `atmosphere` | `Vec<AtmosphereVisual { kind, params }>` |
| `target`, `topology_epoch`, `width_px`, `height_px`, `dpi`, `theme`, `clear_surface` | как сейчас |

Удаляются: `agents`, `snowmen`, `hats`, `falling_branches`, `icicles`, `garlands`, `storm_clouds`, `rainbows`, `wind_streaks`, `corner_frost`, `sound_waves`, `night_lights_active`, `drifts`, `surface_media`, `world_entities` (переименовано в `entities`). Их содержимое выражается общими списками.

### 7.2 Художник

- `draw_rig` и `draw_sprite_frame` для сущностей; общие функции для частиц, покрова, оформления, атмосферы по их `style`/`kind` (это виды механизма, а не виды вещей).
- Видовых функций (`draw_goose`, `draw_tram`, `draw_snowman`, …) нет.
- `BoneShape` расширяется так, чтобы нынешние нарисованные кодом виды переносились в риги без потерь: добавить `Path` (кубические Безье), `Arc`, заливку `LinearGradient`, альфу на фигуру. Набор утверждается по факту того, какие примитивы используют нынешние `draw_*`.

### 7.3 Темы

- PixelArt — адаптер `PixelGridTarget` над всем кадром (как сейчас).
- Различия Cozy/Fluent — палитры: `palette_by_theme: { cozy, fluent, pixelArt }` у ригов, частиц, покрова, оформления.

## 8. Стабильные границы (не ломать)

| Граница | Что сохраняется |
|---|---|
| `seasonify-engine` | `SimulationWorld::new`, `step(FixedTick, &SimInput) -> Vec<MonitorFrame>`, `set_content_registry`, `set_wall_clock`, `climate_field`, `ScenePainter::draw`, `DrawTarget`, `PackHotReloader`. Правятся только места, читающие удалённые поля кадра (`main.rs` — `agents.len()`, `sandbox.rs` — `world_entities`). |
| IPC / Settings | Id сущностей каталога (`critter.mischief-goose`, `flora.spruce-tree`, …) сохраняются как id записей встроенного пака; старые id v0.8 — через поле `aliases` записи пака, а не таблицу в коде; `CategorySelection::Only{ids}` пользователей продолжает работать; `CatalogItemSummary`, `EntityPreviewData` — тот же контракт. Новые поля добавляются, старые не удаляются. |
| Флаги сцены | `SceneLayers` (20 флагов) и `EditablePreset` читаются как раньше. Движок не ветвится по именам флагов: содержимое пака несёт `gate: "<toggleId>"`, а переключатели пака объявляют `legacyLayerField` (имя serde-поля `SceneLayers`). Значения флагов берутся общим способом (сериализация `SceneLayers` в карту имя → bool). Общие множители `intensity_pct`, `drift_height_px`, `creature_scale_pct`, `creature_liveliness_pct` сохраняют смысл; `bird_count` = число для категории `bird`. |
| Seasonify.Settings | Показывает только то, что прислал движок: имена и превью из каталога, переключатели паков. Удаляются список существ и палитры птиц в `CreaturePreviewRenderer.cs`, сопоставление сезон → машина, проверки id вида (`IsHolidayEntity`), имена видов в `LocalizationService.cs`. Праздничность и прочее — по тегам из каталога. |
| Паки | `schemaVersion: 2` и `.fauna.json` v1 читаются и переводятся в v3 в памяти. |
| Поведение | Каждая строка каталога регрессии (`05-regression-catalog.md`) имеет тест через публичную границу до начала переноса и остаётся зелёной после. |
| Внешний вид | Портретные снимки каждого вида × тема совпадают после переноса. |

## 9. Настройки, которые видит пользователь (новое)

- **«Максимум объектов на экране»** — ёмкость арены (16…65 536, по умолчанию 512). Рядом живой счётчик «сейчас 37 из 512» и разбивка по пакам.
- **Подсказка нагрузки** — движок меряет время тика; `RuntimeStatus` получает `live_entities`, `entity_capacity`, `live_particles`, `sim_tick_ms_p95`, `load_level: ok | high | overload`. Настройки показывают «нормально» / «может подтормаживать» / «перегрузка» по факту, а не по угаданным числам.
- **«Плотность частиц»** — множитель 0…2 и ёмкость пула частиц.
- **Количество на вид** — число на монитор для каждой сущности каталога (переопределяет `spawn.count` пака).
- **Активные паки** — список установленных паков с переключателями; пак с `kind: "world"` может быть включён в режиме «только он» (встроенный мир выключается).
- **Сохранять мир между запусками** — вкл. по умолчанию (раздел 10).

## 10. Сохранение мира

- Раз в 60 с и при выходе симуляция копирует слоты с `persistent = true`, прогресс стадий и чертежей, покров в **заранее выделенный** зеркальный буфер (без аллокации в тике) и передаёт его I/O-потоку. Сериализация и запись в `./data/world.snapshot.json` — в I/O-потоке, **вне** мьютекса `StateService`, атомарно (временный файл + переименование).
- При запуске снимок загружается, если совпадают id и версии активных паков; сущности с исчезнувшими `def` отбрасываются; привязки к окнам заменяются на ближайшую поверхность (id окон не переживают перезапуск).
- Битый снимок → лог и пустой мир, без падения.

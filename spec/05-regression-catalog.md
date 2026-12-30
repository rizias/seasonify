# 05 · Каталог регрессии: что сейчас работает и не должно сломаться

> Источник: аудит кода и 86 существующих тестов ядра (11.12.2026). Черновик для шага 1: кодер обязан сверить каждую строку с кодом, а владелец может добавить строки.
> На каждую строку на шаге 1 пишется тест `r_NN_<имя>` через `SimulationWorld::step` + `FrameProbe`, проходящий на seed `1`, `42`, `9001`. «Нет» в колонке теста = теста сейчас нет, его пишут с нуля.
> Колонка «Флаг» — поле `EditablePreset`/`SceneLayers`, которое включает поведение.

## Погода и частицы

| ID | Поведение (дано → действие → видно) | Флаг | Тест сейчас |
|---|---|---|---|
| R-01 | снег идёт и долетает до окон и панели задач на 4K 125 % + левый монитор 100 % | `precipitation`, `intensity_pct` | `real_4k_125pct_plus_left_offset_100pct_natural_snowfall_…` |
| R-02 | ползунок интенсивности вниз → лишние снежинки гаснут за ≤ 1 с | `intensity_pct` | `v04_intensity_slider_drop_fades_excess_snowflakes_within_one_second` |
| R-03 | ползунок обратно вверх → приглушённые снежинки возвращают полную яркость | `intensity_pct` | `v04_reversing_intensity_slider_restores_dimmed_snowflakes_to_full_alpha` |
| R-04 | метель: полосы ветра, быстрый косой снег, ветер сносит летящих птиц; флаг выключает | `weather_style=Blizzard`, `layers.blizzard_wind` | `weather_style_blizzard_creates_wind_streaks_fast_snow_and_blows_flying_birds_…` |
| R-05 | оттепель: сосульки капают с брызгами, снег на окнах остаётся; флаг выключает капли | `weather_style=Thaw`, `layers.icicle_drips` | `weather_style_thaw_drips_icicles_with_splashes_while_valid_snow_stays_…` |
| R-06 | движение курсора закручивает снежинки, лепестки, листья, семена в следе | `layers.cursor_wind_wake` | нет |
| R-07 | грозовая туча с занавесом дождя над частью экрана | `layers.storm_cloud` | `v20_living_ecosystem_renders_…_storm_rainbow_…` (только рендер) |
| R-08 | мягкая вспышка молнии внутри тучи; флаг выключает | `layers.soft_lightning` | `holiday_policy_blocks_garlands_outside_new_year_and_lightning_respects_toggle` |
| R-09 | радуга после дождя днём в верхней полосе | `layers.post_rain_rainbow` | рендер v20 |
| R-10 | вид осадков следует за сезоном и погодой (снег / дождь / листья / лепестки) | `climate_mode`, `precipitation` | нет |

## Снежный покров

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-11 | на перекрытой части нижнего окна снег не копится | `layers.window_accumulation` | `req_core_c_occlude_zero_snow_on_hidden_lower_window_segment` |
| R-12 | сдвиг окна сбрасывает пласты снега, они падают каскадом на панель | `layers.slab_sliding` | `req_core_c_slab_window_shift_sheds_slabs_and_cascades_to_taskbar` |
| R-13 | активное окно, проведённое над нижним, соскребает с него снег пластами | `layers.slab_sliding` | `active_window_sweeping_across_lower_window_scrapes_snow_into_falling_slabs` |
| R-14 | свисающий за край окна снег осыпается с краёв | — | `overhanging_edge_snow_spills_off_window_edges_…` |
| R-15 | неподвижное перекрывающее окно не «течёт» пластами; пластов не больше бюджета | — | `stationary_occluder_never_leaks_slabs_and_slabs_stay_within_budget` |
| R-16 | сворачивание окна роняет его снег пластами | — | `minimizing_window_drops_snow_as_falling_slabs_…` |
| R-17 | окно ниже (даже 1 px) ловит сброшенный снег | — | `v02_pending_fg_switch_survives_cursor_peck_and_1px_lower_window_catches_shed_snow` |
| R-18 | окно, утащенное за край монитора, обрезается без ложных «водопадов» снега | — | `v04_window_dragged_past_monitor_edge_clips_quietly_without_spurious_waterfalls` |
| R-19 | курсор, проведённый по сугробу, сметает снег | `layers.cursor_snow_brush` | `v04_cursor_brushes_snowdrifts_melts_corner_frost_…` |
| R-20 | диагональный мазок курсора сметает только задетые столбцы | `layers.cursor_snow_brush` | `v04_diagonal_cursor_stroke_only_brushes_touched_columns_…` |
| R-21 | курсор растапливает иней в углах; в углах копятся сугробы без снегоочистителя | `layers.corner_frost` | `v04_cursor_brushes_snowdrifts_melts_corner_frost_and_builds_corner_snowbanks_…` |
| R-22 | высота сугроба ограничена настройкой | `drift_height_px` | нет |
| R-23 | новое поколение окна не наследует старый сугроб; флаги слоёв независимы | — | `generation_replacement_never_inherits_old_drift_and_layer_toggles_are_independent` |

## Сосульки, гирлянды, украшения

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-24 | сосульки растут на кромках окон | `layers.icicles_and_shards` | нет |
| R-25 | курсор срезает сосульку, она разбивается на осколки | `layers.icicles_and_shards` | `req_core_c_icicle_cursor_slices_icicle_and_shatters_into_shards` |
| R-26 | гирлянда раскачивается, когда окно тащат, и успокаивается | `layers.holiday_garlands` | `v05_garland_sways_smoothly_when_window_dragged_and_settles_back_to_rest` |
| R-27 | праздничные гирлянды и ёлка — только 20.12–14.01 (или по политике) | `holiday_policy` | `holiday_policy_blocks_garlands_outside_new_year_…` |
| R-28 | огоньки под карнизом окон в праздники | `holiday_policy` | `v20_flock_25_birds_sandbox_sakura_in_snow_and_holiday_calendar_gate` |

## Птицы

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-29 | стая соблюдает число и меняет виды по сезону | `bird_count` | `seasonal_bird_flock_respects_count_and_changes_species_by_season` |
| R-30 | ручной выбор региональных птиц до 10 видов; ель стабильно стоит на окне | `category_selections[Bird]` | `v07_regional_birds_manual_selection_up_to_10_and_stable_spruce_anchor` |
| R-31 | стая из 25 птиц в песочнице | `bird_count=25`, `climate_mode=Sandbox` | `v20_flock_25_birds_sandbox_…` |
| R-32 | птица подскакивает к курсору и клюёт его | `layers.titmouse_at_cursor` | `req_core_c_agents_titmouse_pecks_cursor_…` |
| R-33 | птицы не садятся в одну точку после сворачивания окна | — | `v05_birds_never_stack_on_same_point_after_window_minimize_or_fallback` |
| R-34 | птицы держат дистанцию в полётах и на широких кромках | — | `v05_birds_preserve_spacing_across_flights_and_wide_ledges` |
| R-35 | естественный прыжок: пауза на приседе, движение только в воздухе | — | `v05_bird_natural_hop_pauses_on_crouch_and_moves_only_while_airborne` |
| R-36 | смена цели в полёте без рывка скорости (плавная дуга) | — | `v063_midair_flight_retarget_preserves_c1_velocity_for_smooth_curved_turn` |
| R-37 | птица остаётся на видимом участке и перепланирует путь без телепорта | — | `bullfinch_stays_on_visible_span_and_replans_without_teleport_when_dest_moves` |
| R-38 | смена активного окна → птица перелетает на новое окно | — | `switching_active_foreground_window_makes_bullfinch_fly_to_new_window` |
| R-39 | сворачивание окна → птица улетает | — | `minimizing_window_drops_snow_as_falling_slabs_and_bullfinch_flies_away` |
| R-40 | птица ходит, летает, клюёт | — | `overhanging_edge_snow_spills_off_window_edges_and_bullfinch_walks_flies_and_pecks` |
| R-41 | два монитора не удваивают скорость птиц | — | `two_active_monitors_do_not_double_titmouse_speed_…` |
| R-42 | птицы уворачиваются от снегоочистителя | — | `v04_single_global_snowplow_crosses_two_monitors_sequentially_and_birds_evade_it` |
| R-43 | птицы охотятся на вылезших червей и клюют ягоды с куста | `layers.micro_events` | нет |
| R-44 | гусь гогочет / кот подкрадывается → сидящая птица вспугнута и улетает | `layers.micro_events` | нет |

## Снеговик

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-45 | снеговик катает 3 шара и ставит их по очереди 1 → 2 → 3, катящийся шар видно | `layers.snowman_builder` | `v05_snowman_stacks_progressively_1_then_2_then_3_with_visible_climbing_ball` |
| R-46 | птицы приносят детали (ветки-руки, морковь из сугроба), иногда промахиваются; снеговик ловит шляпу; ждёт 3-й шар после падения с края | `layers.snowman_builder` | `snowman_rolls_3_balls_receives_bird_parts_misses_and_catches_hat_…` |
| R-47 | снеговик ловит упавшую с неба ветку; птица выкапывает морковь из сугроба | — | `v06_snowman_receives_falling_sky_branch_and_bird_digs_carrot_from_drift` |
| R-48 | готовый снеговик машет веткой, медленно катается, разваливается при сворачивании окна, кулдаун до нового | — | `v04_snowman_waves_branch_rolls_slowly_breaks_apart_on_minimize_and_enforces_cooldown` |
| R-49 | сворачивание и тряска окна посреди сборки сохраняют ровно те шары, что были (новые не возникают) | — | `v05_minimize_and_shake_mid_climb_preserve_exact_balls_without_fabrication` |
| R-50 | обычное перетаскивание окна не взрывает снеговика; свободных шаров не больше лимита | — | `v061_normal_window_drag_never_explodes_snowman_and_loose_balls_stay_capped` |
| R-51 | курсор, перебивший копающую птицу, не вешает сборку снеговика | — | `v06_cursor_hover_preempting_digging_bird_never_deadlocks_snowman` |
| R-52 | в метель шляпа падает с поправкой на ветер, неподвижный снеговик её ловит | — | `v04_blizzard_hat_drop_compensates_wind_…` |
| R-53 | упавшие шляпа и ветка лежат > 20 с, пока снегоочиститель их не сметёт | — | `v063_resting_hat_and_branch_persist_past_20s_until_snowplow_sweeps_both_over_taskbar` |
| R-54 | на приостановленном мониторе снеговик замирает | — | `v04_diagonal_cursor_stroke_…_and_paused_monitor_freezes_snowman` |

## Транспорт

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-55 | снегоочиститель глубоко чистит сугроб на панели и бросает дугу снега | `layers.taskbar_cleaner` | `snowplow_clears_drift_deeply_and_sprays_arcing_snow_fountain` |
| R-56 | один снегоочиститель проезжает два монитора по очереди | `layers.taskbar_cleaner` | `v04_single_global_snowplow_crosses_two_monitors_sequentially_…` |
| R-57 | снегоочиститель срабатывает даже при сугробе 4–5 px на 96 DPI на обоих мониторах | — | `plow_triggers_and_clears_on_both_monitors_even_at_4px_and_5px_96dpi` |
| R-58 | снегоочиститель отбрасывает снег и лежащую шляпу за низ экрана | — | `v04_snowplow_flings_snow_and_resting_hat_over_taskbar_past_screen_bottom` |
| R-59 | сезонная машина: весна — трамвай, лето — косилка (стрижёт траву), осень — подметалка/воздуходувка (убирают листья); сметают лежащие предметы | `layers.taskbar_cleaner` | `unified_arena_runs_goose_worms_frog_cat_corgi_lawnmower_and_woodpecker_…` (частично) |

## Существа

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-60 | гусь ходит вразвалку, бросается на жуков (поймал / промахнулся), подкрадывается и гогочет на птиц, уворачивается от машин | `layers.micro_events` | `unified_arena_…` (частично) |
| R-61 | черви вылезают, ползут, прячутся от курсора и машин | — | `unified_arena_…` (частично) |
| R-62 | лягушка приседает и прыгает, пугается курсора и машин, переходит между мониторами | — | частично |
| R-63 | кузнечики прыгают, пугаются, появляются снова | — | нет |
| R-64 | заяц прыгает, прячется у машины, зимой белый, переходит между мониторами | — | нет |
| R-65 | бабочки порхают и отлетают от курсора | — | нет |
| R-66 | светлячки только ночью | `solar_rhythm` | `arena_headroom_guard_blocks_maximized_trees_and_night_spawns_fireflies` |
| R-67 | кот спит, просыпается от курсора, гуляет, подкрадывается к птице и спугивает её, убегает от машин | `category_selections[Pet]` | частично |
| R-68 | корги радостно виляет хвостом у курсора, гуляет, убегает от машин | `category_selections[Pet]` | частично |
| R-69 | дятел садится на ствол настоящего дерева (не на ёлку), стучит с щепками, улетает, отдыхает | `layers.titmouse_at_cursor` + дятел в ростере | частично |
| R-70 | питомцы появляются только при явном выборе | `category_selections[Pet]` | нет |

## Растения

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-71 | ель стоит на окне, держит привязку, включается отдельно | `layers.spruce_tree` | `v04_spruce_tree_toggles_independently_and_waxwing_appears_in_winter_flock` |
| R-72 | сезонное дерево / сакура занимают окно с запасом высоты; у развёрнутых окон не растут | `layers.flora_growth` | `arena_headroom_guard_blocks_maximized_trees_…` |
| R-73 | сакура роняет лепестки весной; сезонное дерево роняет листья осенью | `layers.flora_growth` | нет |
| R-74 | одуванчик: росток → бутон ночью / цветок днём → пух; пух разлетается от курсора или ветра; посев ≤ 6 на монитор | `layers.seed_dispersal` | нет |
| R-75 | ягодный куст: ягоды, их клюют, отрастают | `layers.flora_growth` | нет |
| R-76 | трава и листва по сезону; косилка стрижёт, подметалка/воздуходувка убирают | — | нет |
| R-77 | закреплённое вне сезона (сакура в снегу) | `pinned_out_of_season` | `v20_flock_25_birds_sandbox_sakura_in_snow_…` |

## Климат, мониторы, система

| ID | Поведение | Флаг | Тест сейчас |
|---|---|---|---|
| R-78 | калейдоскоп проходит 4 сезона со сменой | `climate_mode=Kaleidoscope` | `kaleidoscope_advances_through_all_four_seasons_and_triggers_handover` |
| R-79 | выход из песочницы в тот же сезон запускает смену | `climate_mode` | `exiting_sandbox_to_same_season_always_runs_handover_bug14` |
| R-80 | ночью активны ночные (светлячки, сова, огни трамвая) | `solar_rhythm` | нет |
| R-81 | монитор слева с отрицательными координатами; полноэкранное приложение приостанавливает только свой монитор | — | `negative_left_monitor_and_fullscreen_pause_isolation` |
| R-82 | пустой выбор мониторов — пауза, тики заморожены | — | `empty_only_monitor_selection_pauses_and_freezes_ticks` |
| R-83 | безрамочная игра приостанавливает свой монитор | — | `two_active_monitors_…_and_borderless_game_pauses_monitor2` |
| R-84 | тик отвергает NaN и гигантские паузы | — | `fixed_tick_rejects_nan_and_huge_sleep_deltas` |
| R-85 | отключили монитор → его сущности, покров, частицы исчезают без утечек | — | нет |
| R-86 | ничего не рисуется поверх панели задач ни на одном из 4 краёв | — | тесты движка |

## Рендер и темы

| ID | Поведение | Тест сейчас |
|---|---|---|
| R-87 | два монитора со смешанным DPI 125/100 и отрицательным началом | `req_render_c_offscreen_mixed_dpi_125_and_100_dual_monitor_with_negative_origin` |
| R-88 | перекрытая область прозрачна; `clear_surface` чистит буфер | `req_render_c_occluded_region_renders_transparent_and_clear_surface_wipes_buffer` |
| R-89 | кристаллические снежинки, сужающиеся сугробы, ель на окне (Cozy) | `visual_snapshot_renders_crystal_snowflakes_tapered_drifts_and_spruce_on_window` |
| R-90 | PixelArt на экстремальных координатах и 4K-гирлянде без переполнения | `v05_pixel_art_handles_extreme_coords_and_4k_garland_without_overflow` |
| R-91 | витрины экосистемы в Cozy и PixelArt | 3 теста `v095_…`, `v100_…`, `v20_…` |
| R-92 | тема Fluent рисует все виды | нет |

## Паки

| ID | Поведение | Тест сейчас |
|---|---|---|
| R-93 | встроенные паки разбираются, региональные ростеры различаются | `built_in_packs_parse_cleanly_and_resolve_distinct_regional_rosters` |
| R-94 | внешний JSON-пак добавляет птицу; неверный цвет отвергается | `external_custom_json_pack_registers_custom_bird_and_rejects_bad_hex` |
| R-95 | защита: подмена встроенных id, лимит предупреждений, загрузчик с диска | `v08_pack_security_…`, `v08_disk_loader_blocks_spoofing_…` |
| R-96 | сущность внешнего пака выполняет правила и эффект неудачи | `external_pack_v2_entity_executes_behavior_rules_and_on_fail_effect_in_arena` |
| R-97 | многотиковое «подойти и взаимодействовать», предмет падает под гравитацией | `approach_and_interact_succeeds_over_multiple_ticks_and_drops_physical_prop_…` |
| R-98 | свой риг и анимированный спрайтшит рисуются | `custom_procedural_rig_and_animated_spritesheet_pack_entities_render_honestly` |
| R-99 | горячая перезагрузка оставляет последнюю рабочую версию при ошибке | тесты `pack_reloader` |
| R-100 | превью PNG для каталога настроек | `content_registry_compiles_…_and_prebakes_png_previews` |

## Отменяемые решением владельца (11.12.2026)

Эти тесты проверяют ограничения, которые владелец отменил. Они удаляются **контролёром** на шаге 2 вместе с заменой стражей:

| Тест | Чем заменён |
|---|---|
| `fixed_gen_arena_enforces_128_physical_cap` | тест ёмкости `GenArena` из настроек (шаг 3) |
| `multi_monitor_spawning_distributes_quotas_and_respects_128_generational_cap` | тест спавна по `count` и ёмкости (шаг 6) |
| `pack_agents_rate_limiter_caps_external_pack_events_to_four_per_second` | кулдауны правил + ёмкость арены |
| `behavior_rule_enforces_v2_stability_barriers_on_cooldown_duration_and_particles` (части 30 с / 0.5 с) | валидация `02` §2 |

use super::*;

pub fn is_gate_and_category_enabled(
    ctx: &SystemTickCtx<'_>,
    topology: &TopologyState,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
) -> bool {
    if !ctx
        .registry
        .pack_entities_active(compiled.pack_index, &topology.scope)
    {
        return false;
    }
    if let Some((rule, _)) = resolve_entity_population_rule(ctx.scene, def) {
        return match rule {
            PopulationRule::Off => false,
            PopulationRule::Desktop { count } | PopulationRule::PerMonitor { count } => count > 0,
            PopulationRule::Auto => {
                let auto_perch_ok = compiled.category != EntityCategory::Bird
                    || ctx
                        .scene
                        .composition
                        .as_ref()
                        .is_some_and(|c| c.auto_percher_total > 0);
                compiled
                    .gate
                    .is_none_or(|id| topology.is_non_legacy_gate_enabled(ctx.registry, id))
                    && !def.spawn.explicit_only
                    && auto_perch_ok
            }
        };
    }
    if !topology.entity_enabled(ctx.registry, compiled) {
        return false;
    }
    if compiled.category == EntityCategory::Bird
        && (ctx.scene.bird_count == 0
            || !ctx
                .active_bird_ids
                .iter()
                .any(|id| entity_matches_name(def, id)))
    {
        return false;
    }
    if ctx.registry.is_taskbar_cleaner(def) {
        return ctx
            .registry
            .selected_vehicle(ctx.scene, ctx.climate.effective_season, &topology.scope)
            .is_some_and(|selected| selected.id == def.id);
    }
    match ctx
        .registry
        .category_filter(ctx.scene, compiled.category, topology.scope.exclusive)
    {
        Some(ids) => ids.iter().any(|wanted| entity_matches_name(def, wanted)),
        None => !def.spawn.explicit_only,
    }
}

fn entity_matches_name(def: &EntityDef, raw: &str) -> bool {
    def.id.eq_ignore_ascii_case(raw) || def.aliases.iter().any(|a| a.eq_ignore_ascii_case(raw))
}

pub(crate) fn collect_flock(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    flock: &mut super::super::percher_system::DesktopFlock,
) {
    let out = &mut flock.roster;
    out.clear();
    if ctx.scene.composition.is_none() && ctx.scene.bird_count == 0 {
        return;
    }
    let check = if flock.awaiting_clock
        && (ctx.scene.composition.is_some()
            || ctx
                .registry
                .category_filter(ctx.scene, EntityCategory::Bird, topology.scope.exclusive)
                .is_some())
        && ctx.scene.climate_mode == crate::config::ClimateMode::LiveWeather
        && ctx.scene.solar_rhythm == crate::config::SolarRhythmMode::AutoSolar
    {
        SpawnCheck::UnclockedPreview
    } else {
        SpawnCheck::Entering
    };
    out.reserve(
        ctx.active_bird_ids
            .len()
            .saturating_mul(ctx.active_monitors.len()),
    );
    for name in ctx.active_bird_ids {
        let Some(compiled) = ctx.registry.compiled_for(name) else {
            continue;
        };
        let Some(def) = ctx.registry.entity_by_id(compiled.def_id) else {
            continue;
        };
        if spawn_count(ctx, def) == 0
            || matches!(def.spawn.enter, SpawnTransition::FromParent)
            || !manages_as_flock_for_scene(ctx.scene, compiled, def)
            || !is_gate_and_category_enabled(ctx, topology, compiled, def)
        {
            continue;
        }
        for mon in ctx.active_monitors {
            if is_climate_and_world_spawn_allowed(ctx, mon, arena, grid, topology, compiled, check)
            {
                out.push((mon.id, compiled.def_id));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SpawnCheck {
    Entering,
    Present,
    UnclockedPreview,
}

pub(super) fn is_climate_and_world_spawn_allowed(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    compiled: &CompiledEntityDef,
    check: SpawnCheck,
) -> bool {
    let Some(def) = ctx.registry.entity_by_id(compiled.def_id) else {
        return false;
    };
    let comp_rule = resolve_entity_population_rule(ctx.scene, def);
    let comp_manual = comp_rule.is_some_and(|(r, _)| is_explicit_manual_rule(r));
    let comp_ignore_season = comp_rule.is_some_and(|(_, ignore)| ignore);
    let manual_roster = def.category == EntityCategory::Bird
        && ctx
            .registry
            .category_filter(ctx.scene, def.category, topology.scope.exclusive)
            .is_some();
    let pinned = ctx
        .scene
        .pinned_out_of_season
        .iter()
        .any(|p| entity_matches_name(def, p));
    let season = ctx.climate.effective_season;
    let seasons = if def.spawn.seasons.is_empty() {
        &def.seasons
    } else {
        &def.spawn.seasons
    };
    let season_ok = ctx.registry.is_taskbar_cleaner(def)
        || ctx.climate.is_sandbox
        || comp_ignore_season
        || comp_manual
        || manual_roster
        || pinned
        || seasons.is_empty()
        || seasons.contains(&season);
    if !season_ok || (def.spawn.requires_holiday && !ctx.climate.holiday_active) {
        return false;
    }
    let weather_ok = ctx.climate.is_sandbox
        || comp_manual
        || def.spawn.weather.is_empty()
        || def
            .spawn
            .weather
            .iter()
            .any(|w| w.matches_runtime(ctx.scene.weather_style, season));
    if !weather_ok {
        return false;
    }
    let tod_ok = comp_manual
        || match def.spawn.time_of_day {
            TimeOfDayFilter::Any => true,
            TimeOfDayFilter::Day => !ctx.climate.solar_is_night,
            TimeOfDayFilter::Night => ctx.climate.solar_is_night,
        };
    if !tod_ok && check != SpawnCheck::UnclockedPreview {
        return false;
    }
    if check == SpawnCheck::Present
        && matches!(
            def.locomotion,
            LocomotionSpec::Wheeled {
                enter_exit_offscreen: true,
                ..
            }
        )
    {
        return true;
    }
    if comp_manual && matches!(def.locomotion, LocomotionSpec::Percher { .. }) {
        return true;
    }
    eval_world_spawn_predicate(ctx, mon, arena, grid, topology, compiled, &def.spawn.when)
}

fn eval_world_spawn_predicate(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    compiled: &CompiledEntityDef,
    pred: &TriggerPredicate,
) -> bool {
    if matches!(pred, TriggerPredicate::Always) {
        return true;
    }
    let s = monitor_dpi_scale(mon);
    let center = LocalPointPx {
        x: mon.bounds.width().max(1) as f32 * 0.5,
        y: monitor_ground_local_y(mon),
    };
    let query = |tag: &str, radius_dip: f32| {
        ctx.registry.tags().lookup(tag).map(|tid| SpatialQuery {
            monitor: mon.id,
            origin_px: center,
            radius_dip,
            tag_mask_or_id: u32::from(tid.0),
            dpi_scale: s,
            exclude: None,
        })
    };
    let near_tag = |tag: &str, radius: f32, socket: Option<_>| {
        query(tag, radius).is_some_and(|q| {
            grid.query_any_where(q, |host| {
                socket.is_none_or(|kind| {
                    super::super::brain_system::find_free_socket_on_host(
                        ctx,
                        arena,
                        host,
                        kind,
                        compiled.tag_mask,
                    )
                    .is_some()
                })
            })
        })
    };
    let approaching_tag =
        |tag: &str, radius| query(tag, radius).is_some_and(|q| grid.query_approaching(q));
    let medium_above = |med: &str, min_dip| {
        ctx.cover_depth_dip(mon.id, med, [0.0, mon.bounds.width() as f32]) >= min_dip
    };
    let rng = std::cell::Cell::new(SplitMix64::from_entity_seed(
        ctx.world_seed,
        mon.id,
        compiled.seed_key,
        ctx.tick_index,
    ));
    let chance = |per_sec| {
        let mut state = rng.get();
        let hit = state.chance(per_sec * ctx.dt_sec);
        rng.set(state);
        hit
    };
    eval_trigger_predicate(
        pred,
        &MicroEventTriggerCtx {
            actor_pos: center,
            dpi_scale: s,
            idle_sec: 0.0,
            weather_style: ctx.scene.weather_style,
            effective_season: ctx.climate.effective_season,
            solar_is_night: ctx.climate.solar_is_night,
            chance: &chance,
            cursor_local: topology.cursor_in_monitor(mon),
            cursor_speed_dip_s: topology.cursor_speed_dip_s,
            host_events: crate::world::behavior::HostWindowEventFlags::default(),
            near_tag: &near_tag,
            approaching_tag: &approaching_tag,
            medium_above: &medium_above,
        },
    )
}

pub(super) struct SpawnSurfaces {
    pub(super) window: Option<(WindowInstanceId, DesktopRectPx)>,
    pub(super) ground: bool,
    pub(super) covered: Option<CoveredSites>,
}

#[derive(Default)]
pub(super) struct CoveredSites {
    pub(super) ground_x: Option<f32>,
    pub(super) window_x: Option<f32>,
}

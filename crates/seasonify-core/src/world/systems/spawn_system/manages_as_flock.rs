use super::*;

pub(crate) fn manages_as_flock_for_scene(
    scene: &EditablePreset,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
) -> bool {
    if manages_as_flock(compiled, def) {
        return true;
    }
    scene.composition.is_some()
        && matches!(def.locomotion, LocomotionSpec::Percher { .. })
        && def.spawn.rare.is_none()
        && !matches!(
            def.spawn.enter,
            SpawnTransition::FromCover { .. } | SpawnTransition::FromParent
        )
        && resolve_entity_population_rule(scene, def)
            .is_some_and(|(rule, _)| is_explicit_manual_rule(rule))
}

pub(super) fn starts_at_left(def: &EntityDef) -> bool {
    def.spawn.positions.first().map_or_else(
        || {
            !matches!(
                def.locomotion,
                LocomotionSpec::Wheeled {
                    direction: crate::world::WheelDirection::RightToLeft,
                    ..
                }
            )
        },
        |start| start.facing_right,
    )
}

pub(super) fn population_room(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    (monitor, rank): (MonitorInstanceId, usize),
    budget: &mut usize,
    excess: &mut Vec<EntityInstanceId>,
) -> (usize, usize) {
    let is_rare = effective_rare_rule_for_scene(ctx.scene, def, ctx.ambient_cadence).is_some();
    let explicit_manual = resolve_entity_population_rule(ctx.scene, def)
        .is_some_and(|(r, _)| is_explicit_manual_rule(r));
    let crosses = !explicit_manual && locomotion_crosses_monitors(&compiled.locomotion);
    let (target, global_cap) = spawn_targets(ctx, compiled, def, rank);
    let limit = if crosses { global_cap } else { target };
    let (on_mon, global) = count_population(arena, compiled.def_id, monitor, is_rare);
    let population = if crosses { global } else { on_mon };
    if population > limit {
        excess.extend(
            population_instances(arena, compiled.def_id, is_rare)
                .filter(|(_, ent)| !ent.flags.contains(EntityFlags::EXITING))
                .filter(|(_, ent)| crosses || ent.monitor == monitor)
                .skip(limit)
                .filter(|(_, ent)| {
                    explicit_manual
                        || ctx.scene.entity_counts.contains_key(&def.id)
                        || !persists_with_world(ent, arena, ctx.registry)
                })
                .map(|(id, _)| id),
        );
        *budget = budget.saturating_add(excess.len());
        for id in excess.drain(..) {
            begin_entity_exit(ctx, arena, id);
        }
    }
    let eff_budget = if explicit_manual { usize::MAX } else { *budget };
    let missing = target
        .saturating_sub(on_mon)
        .min(limit.saturating_sub(population))
        .min(eff_budget);
    (on_mon, missing)
}

pub(crate) fn spawn_count(ctx: &SystemTickCtx<'_>, def: &EntityDef) -> u16 {
    if let Some((rule, _)) = resolve_entity_population_rule(ctx.scene, def) {
        return match rule {
            PopulationRule::Off => 0,
            PopulationRule::Desktop { count } | PopulationRule::PerMonitor { count } => count,
            PopulationRule::Auto => def.spawn.count,
        };
    }
    ctx.scene
        .entity_counts
        .get(&def.id)
        .copied()
        .unwrap_or(def.spawn.count)
}

fn spawn_targets(
    ctx: &SystemTickCtx<'_>,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    monitor_rank: usize,
) -> (usize, usize) {
    if let Some((rule, _)) = resolve_entity_population_rule(ctx.scene, def) {
        let monitors = ctx.active_monitors.len();
        match rule {
            PopulationRule::Off => return (0, 0),
            PopulationRule::Desktop { count } => {
                let total = usize::from(count);
                let on_mon = desktop_monitor_share(
                    total,
                    monitor_rank,
                    monitors,
                    compiled.seed_key as usize,
                );
                return (on_mon, total);
            }
            PopulationRule::PerMonitor { count } => {
                let per_mon = usize::from(count);
                return (per_mon, per_mon * monitors);
            }
            PopulationRule::Auto => {}
        }
    } else if let Some(&count) = ctx.scene.entity_counts.get(&def.id) {
        return (
            usize::from(count),
            usize::from(count) * ctx.active_monitors.len(),
        );
    }
    let count = usize::from(def.spawn.count);
    let floor = usize::from(def.spawn.min_per_monitor);
    let monitors = ctx.active_monitors.len();
    let cap = ctx.scene.category_caps.get(&def.category).copied();
    if effective_rare_rule(def, ctx.ambient_cadence).is_some()
        && locomotion_crosses_monitors(&def.locomotion)
    {
        let total = if def.spawn.count_from_category_cap {
            count.min(
                usize::from(cap.unwrap_or_else(|| def.category.default_cap()))
                    .div_ceil(usize::from(def.spawn.category_cap_divisor)),
            )
        } else {
            count
        };
        return (
            total.min(usize::from(def.spawn.max_per_monitor.unwrap_or(u16::MAX))),
            total,
        );
    }
    if def.spawn.count_from_category_cap {
        let desired = usize::from(cap.unwrap_or_else(|| def.category.default_cap()));
        let share = desired.div_ceil(usize::from(def.spawn.category_cap_divisor.max(1)));
        let total = share
            .max(floor * monitors)
            .min(count)
            .min(usize::from(def.spawn.max_per_monitor.unwrap_or(u16::MAX)) * monitors);
        if total == 1
            && matches!(
                def.locomotion,
                LocomotionSpec::Wheeled {
                    cross_monitors: true,
                    ..
                }
            )
        {
            return (1, 1);
        }
        return (
            total / monitors + usize::from(monitor_rank < total % monitors),
            total,
        );
    }
    let per_monitor = if let Some(cap) = cap
        && floor > 0
    {
        count.min(usize::from(cap).div_ceil(monitors).max(floor))
    } else {
        count
    }
    .min(usize::from(def.spawn.max_per_monitor.unwrap_or(u16::MAX)));
    (per_monitor, per_monitor * monitors)
}

pub(crate) fn count_population(
    arena: &GenArena<EntityInstance>,
    def_id: crate::world::types::EntityDefId,
    mon_id: MonitorInstanceId,
    rare: bool,
) -> (usize, usize) {
    let mut on_mon = 0usize;
    let mut total = 0usize;
    for (_, ent) in population_instances(arena, def_id, rare) {
        total += 1;
        if ent.monitor == mon_id {
            on_mon += 1;
        }
    }
    (on_mon, total)
}

fn population_instances(
    arena: &GenArena<EntityInstance>,
    def_id: crate::world::types::EntityDefId,
    rare: bool,
) -> impl Iterator<Item = (EntityInstanceId, &EntityInstance)> {
    arena.iter().filter(move |(_, ent)| {
        ent.def == def_id
            && (rare
                || (!ent.flags.contains(EntityFlags::FROM_PARENT)
                    && !ent.flags.contains(EntityFlags::EXITING)))
    })
}

pub(crate) fn locomotion_crosses_monitors(loco: &LocomotionSpec) -> bool {
    matches!(
        loco,
        LocomotionSpec::Walker {
            cross_monitors: true,
            ..
        } | LocomotionSpec::Hopper {
            cross_monitors: true,
            ..
        } | LocomotionSpec::Wheeled {
            cross_monitors: true,
            ..
        }
    )
}

pub(crate) fn try_spawn_one(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    arena: &mut GenArena<EntityInstance>,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    ordinal: usize,
    child: Option<([f32; 2], [f32; 2])>,
) -> Option<EntityInstanceId> {
    spawn_instance_with_room(ctx, mon, arena, compiled, def, (ordinal, None), child)
}

pub(super) fn spawn_instance_with_room(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    arena: &mut GenArena<EntityInstance>,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    (ordinal, manual_cap_override): (usize, Option<usize>),
    child: Option<([f32; 2], [f32; 2])>,
) -> Option<EntityInstanceId> {
    if arena.is_full() && compiled.flags.contains(EntityFlags::EVICTABLE) {
        return None;
    }
    let (_, victim) = arena.insertion_slot(EntityInstance::eviction_score)?;
    let flags = if child.is_some() {
        EntityFlags::FROM_PARENT
    } else {
        EntityFlags::NONE
    };
    let mut ent = arena.spawn_instance(compiled, mon.id, ctx.world_seed, flags);
    if let LocomotionSpec::Hopper {
        initial_rest_sec: Some([min, max]),
        crouch_sec,
        ..
    } = def.locomotion
        && let crate::world::LocomotionState::Hopping { phase_t, .. } = &mut ent.loco
    {
        let span = spawn_count(ctx, def).saturating_sub(1).max(1);
        *phase_t = min + (max - min) * ordinal as f32 / f32::from(span) + crouch_sec;
    }
    let preferred = matches!(def.spawn.enter, SpawnTransition::FromCover { .. }).then(|| {
        child.map_or_else(
            || initial_fraction(mon, &mut ent, compiled, def, ordinal),
            |(pos, _)| pos[0] / mon.bounds.width().max(1) as f32,
        )
    });
    let sites = SpawnSurfaces::available(ctx, mon, arena, compiled, def, preferred, victim);
    place_spawned_entity(
        mon,
        &mut ent,
        compiled,
        def,
        ordinal,
        sites,
        ctx.ambient_cadence,
    )?;
    if let Some((_, vel)) = child {
        ent.kin.vel = vel;
    }
    if let LocomotionSpec::Projectile { speed_dip_s, .. } = compiled.locomotion {
        ent.anchor = Anchor::Free;
        ent.kin.grounded = false;
        let speed = speed_dip_s * monitor_dpi_scale(mon);
        ent.kin.vel[0] = if ent.kin.facing_right { speed } else { -speed };
    }
    if !has_spawn_room(
        arena,
        victim,
        compiled.def_id,
        mon,
        ent.kin.pos,
        def,
        manual_cap_override,
    ) {
        return None;
    }
    if let Some(victim) = victim {
        remove_entity_cleanly(arena, victim);
    }
    arena.insert_entity(ent)
}

pub(crate) fn has_spawn_room(
    arena: &GenArena<EntityInstance>,
    exclude: Option<EntityInstanceId>,
    def_id: crate::world::EntityDefId,
    mon: &MonitorState,
    pos: [f32; 2],
    def: &EntityDef,
    manual_cap_override: Option<usize>,
) -> bool {
    let dpi = monitor_dpi_scale(mon);
    let spacing = match manual_cap_override {
        Some(target) if target > 24 => 0.0,
        Some(target) => {
            let fit = (mon.bounds.width().max(1) as f32 * 0.5) / target.max(1) as f32;
            (def.spawn.min_spacing_dip * dpi).min(fit)
        }
        None => def.spawn.min_spacing_dip * dpi,
    };
    if spacing == 0.0 && (manual_cap_override.is_some() || def.spawn.max_per_monitor.is_none()) {
        return true;
    }
    let mut count = 0;
    for (id, ent) in arena.iter() {
        if Some(id) == exclude || ent.def != def_id || ent.monitor != mon.id {
            continue;
        }
        count += 1;
        if spacing > 0.0 && (ent.kin.pos[0] - pos[0]).hypot(ent.kin.pos[1] - pos[1]) < spacing {
            return false;
        }
    }
    manual_cap_override.is_some()
        || def
            .spawn
            .max_per_monitor
            .is_none_or(|cap| count < usize::from(cap))
}

use super::*;

pub(super) fn dependent_gate_blocked(
    ctx: &SystemTickCtx<'_>,
    topology: &TopologyState,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
) -> bool {
    let Some(gate) = compiled.gate else {
        return false;
    };
    if ctx.scene.composition.is_some() {
        let is_manual = resolve_entity_population_rule(ctx.scene, def)
            .is_some_and(|(rule, _)| is_explicit_manual_rule(rule));
        !is_manual && !topology.is_non_legacy_gate_enabled(ctx.registry, gate)
    } else {
        !topology.is_toggle_enabled(gate)
    }
}

pub(super) fn enabled_for_instance(
    ctx: &SystemTickCtx<'_>,
    topology: &TopologyState,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    ent: &EntityInstance,
) -> bool {
    (ent.flags.contains(EntityFlags::FROM_PARENT)
        && def.spawn.explicit_only
        && ctx
            .registry
            .category_filter(ctx.scene, compiled.category, topology.scope.exclusive)
            .is_none())
        || is_gate_and_category_enabled(ctx, topology, compiled, def)
}

pub(crate) const FADE_SEC: f32 = 0.25;

pub(crate) const RETURN_SEC: f32 = 0.4;

pub(crate) fn finish_removal(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
) {
    let mut victim = Some(id);
    if arena.get(id).is_some_and(|e| {
        e.flags.contains(EntityFlags::EXITING)
            && e.life.hp > 0.0
            && ctx.registry.entity_by_id(e.def).is_some_and(|def| {
                matches!(
                    effective_exit_transition(def, ctx.ambient_cadence),
                    SpawnTransition::OffscreenEdge
                )
            })
    }) {
        while let Some(key) = victim {
            victim = arena.get(key).and_then(|e| e.carry).filter(|&guest| {
                arena
                    .get(guest)
                    .is_some_and(|e| e.carried_by.is_some_and(|(host, _)| host == key))
            });
            remove_entity_cleanly(arena, key);
        }
    } else {
        remove_entity_cleanly(arena, id);
    }
}

pub(crate) fn begin_entity_exit(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
) {
    let Some((def_id, mon_id)) = arena
        .get(id)
        .filter(|e| !e.flags.contains(EntityFlags::EXITING))
        .map(|e| (e.def, e.monitor))
    else {
        return;
    };
    let Some(def) = ctx.registry.entity_by_id(def_id) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(mon_id) else {
        return;
    };
    if matches!(
        effective_exit_transition(def, ctx.ambient_cadence),
        SpawnTransition::InPlace
    ) {
        remove_entity_cleanly(arena, id);
        return;
    }
    super::super::command_system::release_behavior_socket(arena, id);
    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    ent.flags.insert(EntityFlags::EXITING);
    ent.brain.active = None;
    ent.kin.vel = [0.0; 2];
    ent.life.ttl = Some(match effective_exit_transition(def, ctx.ambient_cadence) {
        SpawnTransition::OffscreenEdge => {
            if !locomotion_crosses_monitors(&def.locomotion) {
                ent.kin.facing_right = ent.kin.pos[0] >= mon.bounds.width() as f32 * 0.5;
            }
            ent.anchor = Anchor::Free;
            let speed = super::super::locomotion_system::exit_speed(&def.locomotion)
                .unwrap_or_default()
                * ent.genome.tempo_mul;
            if speed <= 0.0 {
                FADE_SEC
            } else {
                let distance = ctx
                    .active_monitors
                    .iter()
                    .map(|m| m.bounds.width() as f32)
                    .sum::<f32>();
                ((distance / 0.75 + def.size_dip[0] * ent.genome.size_mul * 4.0 + 160.0) / speed
                    + 1.0)
                    .min(600.0)
            }
        }
        SpawnTransition::FromCover {
            medium,
            min_depth_dip,
        } => {
            if let Anchor::Surface { surface, offset_x } = ent.anchor
                && let Some(mid) = ctx.registry.medium_id_for(medium)
                && ctx.cover.depth_dip(mon, surface, mid, [offset_x; 2]) >= *min_depth_dip
            {
                ent.flags.insert(EntityFlags::SINKING);
            }
            FADE_SEC
        }
        SpawnTransition::FromParent => {
            ent.anchor = Anchor::Free;
            RETURN_SEC
        }
        SpawnTransition::Dissolve | SpawnTransition::InPlace => FADE_SEC,
    });
}

fn resolve_rare_clock<'a>(
    ctx: &SystemTickCtx<'_>,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    mon_id: MonitorInstanceId,
    shared_clock: bool,
    rare_rule: Option<RareSpawnDef>,
    rare_clocks: &'a mut HashMap<(crate::world::EntityDefId, Option<MonitorInstanceId>), RareClock>,
) -> Option<&'a mut RareClock> {
    let rare = rare_rule?;
    let scope = (!shared_clock).then_some(mon_id);
    Some(
        rare_clocks
            .entry((compiled.def_id, scope))
            .or_insert_with(|| {
                if def.spawn.rare.is_none() {
                    RareClock::new_cadence(
                        ctx.world_seed,
                        scope,
                        compiled.seed_key,
                        ctx.ambient_cadence,
                    )
                } else {
                    RareClock::new(
                        ctx.world_seed,
                        scope,
                        compiled.seed_key,
                        rare.mean_interval_sec,
                    )
                }
            }),
    )
}

struct PopulationPass<'a> {
    compiled: &'a CompiledEntityDef,
    def: &'a EntityDef,
    enabled: bool,
    explicit_manual: bool,
    shared_clock: bool,
    rare_rule: Option<RareSpawnDef>,
}

enum MonitorSpawnOutcome {
    Continue,
    Break,
    StopAll,
}

fn spawn_population_on_monitor(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    pass: &PopulationPass<'_>,
    (monitor_rank, budget): (usize, &mut usize),
    effects: &mut SystemSideEffects,
) -> MonitorSpawnOutcome {
    let mon = ctx.active_monitors[effects.monitor_idx_scratch[monitor_rank]];
    if pass.shared_clock
        && monitor_rank != 0
        && matches!(
            effective_enter_transition(pass.def, ctx.ambient_cadence),
            SpawnTransition::OffscreenEdge
        )
    {
        return MonitorSpawnOutcome::Break;
    }
    let mut clock = resolve_rare_clock(
        ctx,
        pass.compiled,
        pass.def,
        mon.id,
        pass.shared_clock,
        pass.rare_rule,
        &mut effects.rare_clocks,
    );
    if !can_attempt_monitor_spawn(ctx, arena, grid, topology, pass, mon, *budget) {
        return MonitorSpawnOutcome::Continue;
    }
    let (on_mon, missing) = population_room(
        ctx,
        arena,
        pass.compiled,
        pass.def,
        (mon.id, monitor_rank),
        budget,
        &mut effects.id_scratch,
    );
    if missing == 0 {
        return MonitorSpawnOutcome::Continue;
    }
    if clock.as_deref_mut().is_some_and(|c| !c.ready(ctx.dt_sec)) {
        return if pass.shared_clock {
            MonitorSpawnOutcome::Break
        } else {
            MonitorSpawnOutcome::Continue
        };
    }
    let target_on_mon = on_mon + missing;
    let ctx_spawn = SpawnMissingCtx {
        compiled: pass.compiled,
        def: pass.def,
        mon,
        monitor_rank,
        on_mon,
        target_on_mon,
        explicit_manual: pass.explicit_manual,
        manual_cap_override: pass.explicit_manual.then_some(target_on_mon),
        shared_clock: pass.shared_clock,
        rare_rule: pass.rare_rule,
    };
    if spawn_missing_instances(ctx, arena, &ctx_spawn, budget, clock) {
        MonitorSpawnOutcome::StopAll
    } else {
        MonitorSpawnOutcome::Continue
    }
}

fn can_attempt_monitor_spawn(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    pass: &PopulationPass<'_>,
    mon: &MonitorState,
    budget: usize,
) -> bool {
    pass.enabled
        && (pass.explicit_manual
            || budget > 0
            || pass.def.spawn.count_from_category_cap
            || ctx.scene.entity_counts.contains_key(&pass.def.id))
        && is_climate_and_world_spawn_allowed(
            ctx,
            mon,
            arena,
            grid,
            topology,
            pass.compiled,
            SpawnCheck::Entering,
        )
}

pub(super) fn spawn_population(
    ctx: &SystemTickCtx<'_>,
    compiled: &CompiledEntityDef,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    budget: &mut usize,
    effects: &mut SystemSideEffects,
) {
    let Some(def) = ctx.registry.entity_by_id(compiled.def_id) else {
        return;
    };
    if spawn_count(ctx, def) == 0
        || matches!(def.spawn.enter, SpawnTransition::FromParent)
        || manages_as_flock_for_scene(ctx.scene, compiled, def)
    {
        return;
    }
    let rare_rule = effective_rare_rule_for_scene(ctx.scene, def, ctx.ambient_cadence);
    let enabled = is_gate_and_category_enabled(ctx, topology, compiled, def);
    if !enabled && rare_rule.is_none() {
        return;
    }
    let shared_clock = locomotion_crosses_monitors(&compiled.locomotion) && rare_rule.is_some();
    order_spawn_monitors(ctx, def, shared_clock, &mut effects.monitor_idx_scratch);
    let explicit_manual = resolve_entity_population_rule(ctx.scene, def)
        .is_some_and(|(r, _)| is_explicit_manual_rule(r));
    let pass = PopulationPass {
        compiled,
        def,
        enabled,
        explicit_manual,
        shared_clock,
        rare_rule,
    };
    for monitor_rank in 0..effects.monitor_idx_scratch.len() {
        match spawn_population_on_monitor(
            ctx,
            arena,
            grid,
            topology,
            &pass,
            (monitor_rank, budget),
            effects,
        ) {
            MonitorSpawnOutcome::Continue => {}
            MonitorSpawnOutcome::Break => break,
            MonitorSpawnOutcome::StopAll => return,
        }
    }
}

struct SpawnMissingCtx<'a> {
    pub(super) compiled: &'a CompiledEntityDef,
    pub(super) def: &'a EntityDef,
    pub(super) mon: &'a MonitorState,
    pub(super) monitor_rank: usize,
    pub(super) on_mon: usize,
    pub(super) target_on_mon: usize,
    pub(super) explicit_manual: bool,
    pub(super) manual_cap_override: Option<usize>,
    pub(super) shared_clock: bool,
    pub(super) rare_rule: Option<RareSpawnDef>,
}

fn spawn_missing_instances(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    sctx: &SpawnMissingCtx<'_>,
    budget: &mut usize,
    mut clock: Option<&mut RareClock>,
) -> bool {
    let ordinals = (sctx.on_mon..sctx.target_on_mon).map(|local| {
        if sctx.def.spawn.count_from_category_cap {
            local * ctx.active_monitors.len() + sctx.monitor_rank
        } else {
            local
        }
    });
    for ordinal in ordinals {
        if spawn_instance_with_room(
            ctx,
            sctx.mon,
            arena,
            sctx.compiled,
            sctx.def,
            (ordinal, sctx.manual_cap_override),
            None,
        )
        .is_none()
        {
            break;
        }
        if !sctx.explicit_manual {
            *budget = budget.saturating_sub(1);
        }
        if let (Some(clock), Some(rare)) = (clock.as_deref_mut(), sctx.rare_rule) {
            clock.restart(rare.mean_interval_sec);
            if sctx.shared_clock {
                return true;
            }
            break;
        }
    }
    false
}

fn order_spawn_monitors(
    ctx: &SystemTickCtx<'_>,
    def: &EntityDef,
    shared_clock: bool,
    indices: &mut [usize],
) {
    let desktop_pass = shared_clock
        || matches!(
            def.locomotion,
            LocomotionSpec::Wheeled {
                cross_monitors: true,
                ..
            }
        );
    indices.sort_unstable_by_key(|&idx| {
        let mon = ctx.active_monitors[idx];
        if desktop_pass {
            (mon.bounds.left, mon.bounds.top, mon.id.0)
        } else {
            (0, 0, mon.id.0)
        }
    });
    if shared_clock && !starts_at_left(def) {
        indices.reverse();
    }
}

pub(super) fn manages_as_flock(compiled: &CompiledEntityDef, def: &EntityDef) -> bool {
    compiled.flocking
        && def.spawn.rare.is_none()
        && !matches!(def.spawn.enter, SpawnTransition::FromCover { .. })
}

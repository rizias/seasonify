use super::*;

#[derive(Debug, Clone, Copy)]
pub(crate) struct RareClock {
    pub(super) rng: SplitMix64,
    pub(super) remaining_sec: f64,
}

impl RareClock {
    pub(super) fn new(
        world_seed: u64,
        scope: Option<MonitorInstanceId>,
        key: u64,
        mean: f32,
    ) -> Self {
        let rng = SplitMix64::from_entity_seed(
            world_seed,
            scope.unwrap_or(MonitorInstanceId(0)),
            key,
            u64::MAX,
        );
        let mut clock = Self {
            rng,
            remaining_sec: 0.0,
        };
        clock.restart(mean);
        clock
    }

    pub(super) fn new_cadence(
        world_seed: u64,
        scope: Option<MonitorInstanceId>,
        key: u64,
        cadence: AmbientCadence,
    ) -> Self {
        let mut rng = SplitMix64::from_entity_seed(
            world_seed,
            scope.unwrap_or(MonitorInstanceId(0)),
            key,
            u64::MAX - 1,
        );
        let [lo, hi] = match cadence {
            AmbientCadence::Occasional => [2.0, 12.0],
            AmbientCadence::Rare => [4.0, 20.0],
            AmbientCadence::Always => [0.0, 0.0],
        };
        Self {
            rng,
            remaining_sec: f64::from(rng.range_f32(lo, hi)),
        }
    }

    pub(super) fn restart(&mut self, mean: f32) {
        self.remaining_sec = -f64::from(mean) * (-f64::from(self.rng.next_f32())).ln_1p();
    }

    pub(super) fn ready(&mut self, dt: f32) -> bool {
        if self.remaining_sec > 0.0 {
            self.remaining_sec -= f64::from(dt);
        }
        self.remaining_sec <= 0.0
    }
}

fn is_cadence_eligible(def: &EntityDef) -> bool {
    !def.spawn.explicit_only
        && !matches!(
            def.category,
            EntityCategory::Flora
                | EntityCategory::Structure
                | EntityCategory::Prop
                | EntityCategory::Part
                | EntityCategory::Projectile
        )
}

fn is_mobile_transition_locomotion(loco: &LocomotionSpec) -> bool {
    matches!(
        loco,
        LocomotionSpec::Walker { .. }
            | LocomotionSpec::Hopper { .. }
            | LocomotionSpec::Wheeled { .. }
            | LocomotionSpec::FreeFlyer { .. }
            | LocomotionSpec::Percher { .. }
    )
}

pub(crate) fn resolve_entity_population_rule(
    scene: &EditablePreset,
    def: &EntityDef,
) -> Option<(PopulationRule, bool)> {
    let comp = scene.composition.as_ref()?;
    match comp.find_pack(&def.pack_id) {
        Some(pack) => Some((pack.resolve_entity(&def.id), pack.ignore_season)),
        None => Some((PopulationRule::Off, false)),
    }
}

pub(crate) fn is_explicit_manual_rule(rule: PopulationRule) -> bool {
    matches!(
        rule,
        PopulationRule::Desktop { .. } | PopulationRule::PerMonitor { .. }
    )
}

pub(crate) fn desktop_monitor_share(
    total: usize,
    monitor_rank: usize,
    monitor_count: usize,
    seed_offset: usize,
) -> usize {
    if monitor_count == 0 || total == 0 {
        return 0;
    }
    let base = total / monitor_count;
    let rem = total % monitor_count;
    let rot = (monitor_rank + (seed_offset % monitor_count)) % monitor_count;
    base + usize::from(rot < rem)
}

pub(crate) fn effective_rare_rule_for_scene(
    scene: &EditablePreset,
    def: &EntityDef,
    cadence: AmbientCadence,
) -> Option<RareSpawnDef> {
    if resolve_entity_population_rule(scene, def).is_some_and(|(r, _)| is_explicit_manual_rule(r)) {
        return None;
    }
    let effective_cadence = scene
        .composition
        .as_ref()
        .map_or(cadence, |c| c.ambient_cadence);
    effective_rare_rule(def, effective_cadence)
}

pub(crate) fn effective_rare_rule(
    def: &EntityDef,
    cadence: AmbientCadence,
) -> Option<RareSpawnDef> {
    if def.spawn.rare.is_some() {
        return def.spawn.rare;
    }
    if !is_cadence_eligible(def) {
        return None;
    }
    match cadence {
        AmbientCadence::Always => None,
        AmbientCadence::Occasional => Some(RareSpawnDef {
            mean_interval_sec: 70.0,
            duration_sec: 42.0,
        }),
        AmbientCadence::Rare => Some(RareSpawnDef {
            mean_interval_sec: 180.0,
            duration_sec: 45.0,
        }),
    }
}

pub(crate) fn effective_enter_transition(
    def: &EntityDef,
    cadence: AmbientCadence,
) -> &SpawnTransition {
    if cadence != AmbientCadence::Always
        && def.spawn.rare.is_none()
        && matches!(def.spawn.enter, SpawnTransition::InPlace)
        && is_cadence_eligible(def)
        && is_mobile_transition_locomotion(&def.locomotion)
    {
        &SpawnTransition::OffscreenEdge
    } else {
        &def.spawn.enter
    }
}

pub(crate) fn effective_exit_transition(
    def: &EntityDef,
    cadence: AmbientCadence,
) -> &SpawnTransition {
    if cadence != AmbientCadence::Always
        && def.spawn.rare.is_none()
        && matches!(def.spawn.exit, SpawnTransition::InPlace)
        && is_cadence_eligible(def)
        && is_mobile_transition_locomotion(&def.locomotion)
    {
        &SpawnTransition::OffscreenEdge
    } else {
        &def.spawn.exit
    }
}

pub fn spawn_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
) {
    if ctx.active_monitors.is_empty() {
        return;
    }
    process_exits_and_despawns(ctx, arena, grid, topology, effects);
    let mut remaining = reconcile_ambient_caps(ctx, arena, topology, effects);

    effects.monitor_idx_scratch.clear();
    effects
        .monitor_idx_scratch
        .extend(0..ctx.active_monitors.len());
    effects
        .monitor_idx_scratch
        .sort_unstable_by_key(|&i| ctx.active_monitors[i].id.0);

    for compiled in ctx.registry.compiled() {
        if !ctx
            .registry
            .pack_entities_active(compiled.pack_index, &topology.scope)
        {
            continue;
        }
        spawn_population(
            ctx,
            compiled,
            arena,
            grid,
            topology,
            &mut remaining[compiled.category as usize],
            effects,
        );
    }
    effects.monitor_idx_scratch.clear();
}

fn reconcile_ambient_caps(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
) -> [usize; EntityCategory::ALL.len()] {
    let mut remaining = [usize::MAX; EntityCategory::ALL.len()];
    if ctx.scene.category_caps.is_empty() {
        return remaining;
    }
    for (&category, &cap) in &ctx.scene.category_caps {
        let floor = ctx
            .registry
            .compiled()
            .iter()
            .filter(|c| c.category == category && cap > 0)
            .filter_map(|c| {
                let def = ctx.registry.entity_by_id(c.def_id)?;
                (def.spawn.min_per_monitor > 0
                    && is_gate_and_category_enabled(ctx, topology, c, def))
                .then_some(usize::from(def.spawn.min_per_monitor))
            })
            .max()
            .unwrap_or(0);
        remaining[category as usize] = usize::from(cap).max(floor * ctx.active_monitors.len());
    }
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        if matches!(ent.loco, crate::world::LocomotionState::Perching(_))
            || ent.flags.contains(EntityFlags::FROM_PARENT)
            || ent.flags.contains(EntityFlags::EXITING)
        {
            continue;
        }
        if let Some(compiled) = ctx.registry.compiled_by_id(ent.def) {
            let budget = &mut remaining[compiled.category as usize];
            if *budget > 0 {
                *budget -= 1;
            } else if !persists_with_world(ent, arena, ctx.registry) {
                effects.id_scratch.push(id);
            }
        }
    }
    for &id in &effects.id_scratch {
        begin_entity_exit(ctx, arena, id);
    }
    effects.id_scratch.clear();
    remaining
}

fn process_exits_and_despawns(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    effects.secondary_ids.clear();

    for (id, ent) in arena.iter() {
        let Some((compiled, def)) = ctx
            .registry
            .compiled_by_id(ent.def)
            .zip(ctx.registry.entity_by_id(ent.def))
        else {
            effects.id_scratch.push(id);
            continue;
        };
        let Some(mon) = ctx.find_monitor(ent.monitor) else {
            continue;
        };
        if !ctx
            .registry
            .pack_entities_active(compiled.pack_index, &topology.scope)
        {
            effects.id_scratch.push(id);
            continue;
        }
        let independent = !matches!(ent.loco, crate::world::LocomotionState::Perching(_))
            && ent.assembly.motion == crate::world::entity::ConstructionMotion::None
            && ent.assembly.parent.is_none()
            && ent.carried_by.is_none()
            && ent.loco.cut_piece().is_none();
        if !independent && dependent_gate_blocked(ctx, topology, compiled, def) {
            effects.id_scratch.push(id);
            continue;
        }
        if independent && !enabled_for_instance(ctx, topology, compiled, def, ent) {
            effects.id_scratch.push(id);
            continue;
        }
        if ent.is_respawning() || ent.flags.contains(EntityFlags::EXITING) {
            continue;
        }
        if effective_rare_rule_for_scene(ctx.scene, def, ctx.ambient_cadence)
            .is_some_and(|r| ent.life.age_sec >= f64::from(r.duration_sec))
        {
            effects.secondary_ids.push(id);
            continue;
        }
        if !independent {
            continue;
        }
        let child = ent.flags.contains(EntityFlags::FROM_PARENT);
        let check_conditions = !child
            || matches!(def.spawn.enter, SpawnTransition::FromParent)
            || matches!(def.spawn.exit, SpawnTransition::FromParent)
            || matches!(def.locomotion, LocomotionSpec::StaticAnchored { .. });
        if (!child && spawn_count(ctx, def) == 0)
            || !window_layout_host_is_current(ctx, mon, def, ent)
            || (check_conditions
                && !is_climate_and_world_spawn_allowed(
                    ctx,
                    mon,
                    arena,
                    grid,
                    topology,
                    compiled,
                    SpawnCheck::Present,
                ))
        {
            effects.secondary_ids.push(id);
        }
    }

    for &victim in &effects.id_scratch {
        finish_removal(ctx, arena, victim);
    }
    for &exiting_id in &effects.secondary_ids {
        begin_entity_exit(ctx, arena, exiting_id);
    }
    effects.id_scratch.clear();
    effects.secondary_ids.clear();
}

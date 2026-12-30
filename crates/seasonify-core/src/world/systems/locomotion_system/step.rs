use super::*;

pub fn locomotion_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    commands: &mut WorldCommandBuffer,
    effects: &mut SystemSideEffects,
) {
    if ctx.active_monitors.is_empty() || ctx.dt_sec <= 0.0 {
        return;
    }
    let mut stack_mons = [ctx.active_monitors[0]; 16];
    let ordered_mons = ordered_monitors(ctx.active_monitors, &mut stack_mons);

    let mut has_retained = false;
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        has_retained |= matches!(
            ent.assembly.motion,
            crate::world::entity::ConstructionMotion::Retained { .. }
        );
        if ent.assembly.motion == crate::world::entity::ConstructionMotion::None
            && ent.carried_by.is_none()
            && (!matches!(ent.loco, LocomotionState::Perching(_))
                || has_directed_action(ctx.registry, ent))
            && !ent.is_respawning()
            && ent.life.hp > 0.0
            && ctx.find_monitor(ent.monitor).is_some()
        {
            effects.id_scratch.push(id);
        }
    }

    let mut queues = EffectQueues {
        commands,
        topology,
        particles: &mut effects.particles,
    };
    for idx in 0..effects.id_scratch.len() {
        let id = effects.id_scratch[idx];
        step_single_locomotion(ctx, ordered_mons, arena, grid, &mut queues, id);
    }
    if has_retained {
        super::super::anchor_system::sync_retained(ctx, arena, &mut effects.id_scratch);
    }
    effects.id_scratch.clear();
}

fn step_single_locomotion(
    ctx: &SystemTickCtx<'_>,
    ordered_mons: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let Some(ent) = arena.get(id) else { return };
    if matches!(ent.anchor, Anchor::Socket { .. }) {
        return;
    }
    let intent = ent.brain.active.map_or(MotionIntent::None, |a| a.intent);
    let resolved_intent = resolve_follow_intent(arena, intent);
    let Some(compiled) = ctx.registry.compiled_by_id(ent.def) else {
        return;
    };
    let loco_spec = &compiled.locomotion;

    let is_free_ballistic =
        matches!(ent.anchor, Anchor::Free) && matches!(ent.loco, LocomotionState::Ballistic { .. });
    if ent.flags.contains(EntityFlags::EXITING) {
        step_exit(ctx, ordered_mons, arena, id);
        return;
    }
    if let Some(def) = ctx.registry.entity_by_id(ent.def)
        && matches!(def.spawn.enter, SpawnTransition::FromCover { .. })
        && ent.life.age_sec < f64::from(super::super::spawn_system::FADE_SEC)
    {
        return;
    }
    if is_free_ballistic && !matches!(loco_spec, LocomotionSpec::Ballistic { .. }) {
        step_ballistic_locomotion(ctx, arena, id, (520.0, 0.05, 0.0, 0.0, true), queues);
        if let Some(ent) = arena.get_mut(id).filter(|e| e.kin.grounded)
            && !matches!(loco_spec, LocomotionSpec::StaticAnchored { .. })
        {
            let mut facing = ent.kin.facing_right;
            ent.loco = super::super::system_ctx::initial_locomotion_state(
                loco_spec,
                &mut ent.rng,
                &mut facing,
            );
        }
        return;
    }

    match loco_spec {
        LocomotionSpec::StaticAnchored {
            sway_stiffness,
            sway_damping,
            ..
        } => step_static_locomotion(ctx, arena, id, *sway_stiffness, *sway_damping),
        LocomotionSpec::Walker {
            walk_speed_dip_s,
            run_speed_dip_s,
            cross_monitors,
            ..
        } => step_walker_locomotion(
            ctx,
            ordered_mons,
            arena,
            id,
            resolved_intent,
            (*walk_speed_dip_s, *run_speed_dip_s, *cross_monitors),
        ),
        LocomotionSpec::Hopper { .. } => {
            step_hopper_locomotion(ctx, ordered_mons, arena, id, resolved_intent, loco_spec);
        }
        LocomotionSpec::Crawler {
            crawl_speed_dip_s, ..
        } => step_crawler_locomotion(ctx, arena, id, resolved_intent, *crawl_speed_dip_s),
        LocomotionSpec::Wheeled { .. } => {
            step_wheeled_locomotion(ctx, ordered_mons, arena, id, resolved_intent, loco_spec);
        }
        LocomotionSpec::Ballistic {
            gravity_dip_s2,
            drag,
            bounce,
            spin,
            rest_on_surface,
        } => step_ballistic_locomotion(
            ctx,
            arena,
            id,
            (*gravity_dip_s2, *drag, *bounce, *spin, *rest_on_surface),
            queues,
        ),
        other => step_aerial_spec(ctx, arena, grid, queues, id, resolved_intent, other),
    }

    update_idle_timer(ctx.dt_sec, arena, id);
}

pub(crate) fn has_directed_action(
    registry: &crate::world::ContentRegistry,
    ent: &EntityInstance,
) -> bool {
    let active = ent.brain.active.and_then(|event| {
        registry
            .entity_by_id(ent.def)?
            .behaviors
            .get(usize::from(event.rule))
    });
    ent.flags.contains(EntityFlags::EXITING)
        || matches!(
            active.map(|rule| &rule.action),
            Some(
                BehaviorAction::Carry { .. }
                    | BehaviorAction::DropCarried { .. }
                    | BehaviorAction::FollowTarget { .. }
                    | BehaviorAction::Patrol { .. }
            )
        )
}

fn step_exit(
    ctx: &SystemTickCtx<'_>,
    monitors: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
) {
    let Some(ent) = arena.get(id) else { return };
    let Some(def) = ctx.registry.entity_by_id(ent.def) else {
        return;
    };
    if matches!(def.spawn.exit, SpawnTransition::FromParent) {
        if let Some(parent) = ent.spawn_parent.and_then(|key| arena.get(key))
            && parent.is_live_target()
            && parent.monitor == ent.monitor
        {
            let target = parent.kin.pos;
            let fraction = ctx.dt_sec / ent.life.ttl.unwrap_or_default().max(ctx.dt_sec);
            if let Some(child) = arena.get_mut(id) {
                for (pos, goal) in child.kin.pos.iter_mut().zip(target) {
                    *pos += (goal - *pos) * fraction;
                }
            }
        }
        return;
    }
    if !matches!(
        super::super::spawn_system::effective_exit_transition(def, ctx.ambient_cadence),
        SpawnTransition::OffscreenEdge
    ) {
        return;
    }
    let Some(speed) = exit_speed(&def.locomotion) else {
        return;
    };
    let Some(ent) = arena.get_mut(id) else { return };
    let dir = if ent.kin.facing_right { 1.0 } else { -1.0 };
    ent.kin.vel = [
        dir * speed * ent.genome.tempo_mul * ctx.dpi_scale_for(ent.monitor),
        0.0,
    ];
    ent.kin.pos[0] += ent.kin.vel[0] * ctx.dt_sec;
    if let LocomotionState::Wheeled {
        wheel_angle_rad, ..
    } = &mut ent.loco
        && let LocomotionSpec::Wheeled {
            wheel_radius_dip, ..
        } = def.locomotion
    {
        *wheel_angle_rad +=
            dir * speed * ent.genome.tempo_mul * ctx.dt_sec / wheel_radius_dip.max(1.0);
    }
    advance_offscreen_pass(
        ctx,
        monitors,
        arena,
        id,
        super::super::spawn_system::locomotion_crosses_monitors(&def.locomotion),
    );
}

pub(crate) fn exit_speed(spec: &LocomotionSpec) -> Option<f32> {
    Some(match *spec {
        LocomotionSpec::Walker {
            run_speed_dip_s,
            walk_speed_dip_s,
            ..
        } => run_speed_dip_s.max(walk_speed_dip_s),
        LocomotionSpec::Hopper {
            hop_distance_dip,
            hop_height_dip,
            gravity_dip_s2,
            ..
        } => hop_distance_dip / hop_duration(hop_height_dip, gravity_dip_s2),
        LocomotionSpec::Crawler {
            crawl_speed_dip_s, ..
        } => crawl_speed_dip_s,
        LocomotionSpec::Wheeled {
            cruise_speed_dip_s, ..
        } => cruise_speed_dip_s,
        LocomotionSpec::Percher {
            flight_speed_dip_s, ..
        } => flight_speed_dip_s,
        LocomotionSpec::FreeFlyer {
            max_speed_dip_s, ..
        } => max_speed_dip_s,
        _ => return None,
    })
}

fn step_aerial_spec(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    resolved_intent: MotionIntent,
    loco_spec: &LocomotionSpec,
) {
    if let Some(ent) = arena.get_mut(id)
        && has_directed_action(ctx.registry, ent)
        && let Some(mon) = ctx.find_monitor(ent.monitor)
        && step_directed_flight(ctx, mon, ent, resolved_intent, loco_spec)
    {
        return;
    }
    match loco_spec {
        LocomotionSpec::Percher {
            hop_speed_dip_s,
            flight_speed_dip_s,
            affected_by_wind,
            ..
        } => step_percher_locomotion(
            ctx,
            arena,
            id,
            resolved_intent,
            (*hop_speed_dip_s, *flight_speed_dip_s, *affected_by_wind),
        ),
        LocomotionSpec::FreeFlyer {
            max_speed_dip_s,
            cruise_speed_dip_s,
            turn_rate_deg_s,
            altitude_band_dip,
            altitude_from,
            wander,
        } => step_free_flyer_locomotion(
            ctx,
            arena,
            id,
            resolved_intent,
            (
                match resolved_intent {
                    MotionIntent::FleeFrom { run: true, .. }
                    | MotionIntent::MoveToPoint { run: true, .. } => *max_speed_dip_s,
                    _ => cruise_speed_dip_s.unwrap_or(*max_speed_dip_s),
                },
                *turn_rate_deg_s,
                *altitude_band_dip,
                *altitude_from,
                *wander,
            ),
        ),
        LocomotionSpec::Projectile { .. } => {
            step_projectile_locomotion(ctx, arena, grid, queues, id, loco_spec);
        }
        _ => {}
    }
}

use super::*;

pub fn apply_commands(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
) {
    commands.sort_active();
    let batch_len = commands.len();
    let mut index = 0;
    while let Some(queued) = commands.queued(index) {
        index += 1;
        if let WorldCommand::SetStage { source, stage } = queued.cmd {
            if index > batch_len {
                commands.defer(queued);
                continue;
            }
            if let Some(ent) = arena.get(source)
                && ent.life.hp > 0.0
                && ent.life.stage != stage
            {
                super::super::lifecycle_system::apply_stage_transition(
                    ctx,
                    arena,
                    grid,
                    &mut EffectQueues {
                        commands,
                        topology,
                        particles: &mut effects.particles,
                    },
                    source,
                    ent.def,
                    (usize::from(stage), &[]),
                );
            }
            continue;
        }
        if let Some(rule) = queued.rule
            && let WorldCommand::PickUp { carrier, .. } | WorldCommand::DropCarried { carrier, .. } =
                queued.cmd
            && !arena.get(carrier).is_some_and(|e| {
                e.carried_by.is_none() && e.brain.active.is_some_and(|a| a.rule == rule)
            })
        {
            continue;
        }
        let origin = queued.rule.zip(queued.cmd.source()).filter(|(_, id)| {
            arena
                .get(*id)
                .is_some_and(|src| !src.brain.last_command_failed)
        });
        apply_single_command(ctx, arena, topology, effects, queued.cmd);
        if let Some((rule, id)) = origin
            && let Some(src) = arena.get_mut(id)
            && src.brain.last_command_failed
        {
            src.brain.failed_rule = Some(rule);
        }
    }
    commands.finish_batch();
}

fn apply_single_command(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
    cmd: WorldCommand,
) {
    match cmd {
        WorldCommand::Despawn { target, .. } | WorldCommand::SweepDebris { target, .. }
            if arena.get(target).is_some_and(|ent| ent.life.hp <= 0.0) => {}
        WorldCommand::SweepDebris { target, .. }
            if !arena
                .get(target)
                .is_some_and(super::super::brain_system::can_sweep) => {}
        WorldCommand::Despawn { source, target } | WorldCommand::SweepDebris { source, target } => {
            if !super::super::decor_system::shatter_piece(
                ctx,
                arena,
                target,
                topology,
                &mut effects.particles,
            ) && !consume_entity(arena, ctx.registry, ctx.world_seed, target)
            {
                mark_source_failed(arena, source);
            }
        }
        WorldCommand::Damage {
            source,
            target,
            amount,
        } => apply_health(ctx, arena, source, target, amount, true),
        WorldCommand::Heal {
            source,
            target,
            amount,
        } => apply_health(ctx, arena, source, target, amount, false),
        WorldCommand::Impulse {
            source,
            target,
            delta_vel,
        } => apply_impulse(arena, source, target, delta_vel),
        WorldCommand::Startle { source, target } => {
            apply_startle(ctx, arena, source, target);
        }
        WorldCommand::Shake {
            source,
            target,
            intensity,
        } => apply_shake(arena, source, target, intensity),
        WorldCommand::LaunchProjectile { .. } | WorldCommand::SpawnChild { .. } => {
            apply_spawn_command(ctx, arena, topology, cmd);
        }
        WorldCommand::DeliverPart { .. }
        | WorldCommand::DetachPart { .. }
        | WorldCommand::PickUp { .. }
        | WorldCommand::Drop { .. }
        | WorldCommand::DropCarried { .. }
        | WorldCommand::OccupySocket { .. }
        | WorldCommand::ReleaseSocket { .. } => apply_part_or_carry_command(ctx, arena, cmd),
        other => record_world_layer_command(ctx, topology, effects, other),
    }
}

fn apply_part_or_carry_command(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    cmd: WorldCommand,
) {
    match cmd {
        WorldCommand::DeliverPart {
            source,
            host,
            part_entity,
            part_index,
        } => apply_attach(ctx, arena, source, host, part_entity, part_index),
        WorldCommand::DetachPart {
            source,
            host,
            part_index,
            impulse,
            cascade,
        } => apply_detach(ctx, arena, source, host, part_index, impulse, cascade),
        WorldCommand::PickUp {
            carrier,
            target,
            socket,
        } => apply_pick_up(ctx, arena, carrier, target, socket),
        WorldCommand::Drop {
            carrier,
            release_vel,
        } => apply_drop(ctx, arena, carrier, release_vel),
        WorldCommand::DropCarried {
            carrier,
            guest,
            dock,
        } => {
            let dropped = drop_carried(ctx, arena, carrier, guest, dock);
            if !dropped {
                mark_source_failed(arena, Some(carrier));
            }
        }
        WorldCommand::OccupySocket {
            guest,
            host,
            socket,
        } => apply_occupy_socket(ctx, arena, guest, host, socket),
        WorldCommand::ReleaseSocket {
            guest,
            host,
            socket,
        } => apply_release_socket(arena, guest, host, socket),
        _ => {}
    }
}

fn apply_spawn_command(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    cmd: WorldCommand,
) {
    match cmd {
        WorldCommand::SpawnChild {
            source: Some(host),
            blueprint_slot: Some(slot),
            def,
            ..
        } if enabled_child(ctx, topology, def).is_some() => {
            super::super::assembly_system::spawn_assembly_child(ctx, arena, topology, host, slot);
        }
        WorldCommand::LaunchProjectile {
            source,
            target,
            def,
            monitor,
            pos,
            vel,
        } => {
            if arena
                .get(source)
                .is_some_and(|e| e.life.hp > 0.0 && e.monitor == monitor)
                && let Some(id) = apply_spawn_child(ctx, arena, topology, def, monitor, pos, vel)
            {
                bind_projectile(ctx, arena, id, Some(source), target);
            }
        }
        WorldCommand::SpawnChild {
            source,
            def,
            monitor,
            pos,
            vel,
            blueprint_slot: None,
        } => {
            if let Some(id) = apply_spawn_child(ctx, arena, topology, def, monitor, pos, vel) {
                if let Some(child) = arena.get_mut(id) {
                    child.spawn_parent = source;
                }
                bind_projectile(ctx, arena, id, source, None);
            }
        }
        _ => {}
    }
}

pub(super) fn mark_source_failed(
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
) {
    if let Some(src_id) = source
        && let Some(src) = arena.get_mut(src_id)
    {
        src.brain.last_command_failed = true;
    }
}

pub(crate) fn consume_entity(
    arena: &mut GenArena<EntityInstance>,
    registry: &crate::world::registry::ContentRegistry,
    world_seed: u64,
    target: EntityInstanceId,
) -> bool {
    if !arena.get(target).is_some_and(EntityInstance::is_targetable) {
        return false;
    }
    if let Some(ent) = arena.get_mut(target)
        && registry
            .compiled_by_id(ent.def)
            .is_some_and(|c| c.max_charges > 0)
    {
        if ent.life.charges == 0 {
            return false;
        }
        ent.life.charges -= 1;
        return true;
    }
    let Some(removed) = remove_entity_cleanly(arena, target) else {
        return false;
    };
    if let Some(def) = registry.entity_by_id(removed.def)
        && !removed.flags.contains(EntityFlags::FROM_PARENT)
        && def.spawn.respawn_delay_sec > 0.0
    {
        let mut pending = EntityInstance::new(removed.def, 0, removed.monitor, world_seed);
        pending.flags = EntityFlags::RESPAWNING.with(EntityFlags::NO_BRAIN);
        pending.life.ttl = Some(def.spawn.respawn_delay_sec);
        let _ = arena.insert_entity(pending);
    }
    true
}

fn apply_health(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
    target: EntityInstanceId,
    amount: f32,
    damage: bool,
) {
    let Some(ent) = arena.get_mut(target) else {
        mark_source_failed(arena, source);
        return;
    };
    let Some(max_hp) = ctx.registry.compiled_by_id(ent.def).and_then(|c| c.max_hp) else {
        return;
    };
    if amount.is_finite() && amount > 0.0 && ent.life.hp > 0.0 {
        let delta = if damage { -amount } else { amount };
        ent.life.hp = (ent.life.hp + delta).clamp(0.0, max_hp);
    }
}

fn bind_projectile(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    source: Option<EntityInstanceId>,
    target: Option<EntityInstanceId>,
) {
    let teams = source
        .and_then(|id| arena.get(id))
        .map_or(TagMask::EMPTY, |e| ctx.registry.tags().teams(e.tags));
    if let Some(LocomotionState::Projectile {
        owner,
        target: lock,
        ..
    }) = arena.get_mut(id).map(|e| &mut e.loco)
    {
        *owner = ProjectileOwner { source, teams };
        *lock = target;
    }
}

fn apply_impulse(
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
    target: EntityInstanceId,
    delta_vel: [f32; 2],
) {
    let Some(ent) = arena.get_mut(target) else {
        mark_source_failed(arena, source);
        return;
    };
    ent.kin.vel[0] += delta_vel[0];
    ent.kin.vel[1] += delta_vel[1];
    if delta_vel[1] < -5.0 {
        ent.kin.grounded = false;
    }
}

fn apply_startle(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
    target: EntityInstanceId,
) {
    let origin_x = source.and_then(|id| arena.get(id)).map(|e| e.kin.pos[0]);
    let Some(ent) = arena.get(target) else {
        mark_source_failed(arena, source);
        return;
    };
    let can_interrupt = ent.brain.active.is_none_or(|act| {
        ctx.registry
            .compiled_by_id(ent.def)
            .and_then(|c| c.behaviors.get(usize::from(act.rule)))
            .is_none_or(|r| {
                r.interruptible && PriorityBand::from_priority(r.priority) == PriorityBand::Goal
            })
    });
    if can_interrupt {
        release_behavior_socket(arena, target);
    }
    let Some(ent) = arena.get_mut(target) else {
        return;
    };
    if can_interrupt {
        ent.brain.active = None;
    }
    if matches!(ent.loco, LocomotionState::Perching(_)) {
        if let Some(mon) = ctx.find_monitor(ent.monitor) {
            startle_percher(ent, mon, origin_x);
        }
        return;
    }
    let dir = if ent.kin.facing_right { 1.0 } else { -1.0 };
    ent.kin.vel[0] += dir * 48.0;
    if let LocomotionState::Hopping {
        airborne: false,
        phase_t,
        ..
    } = &mut ent.loco
    {
        *phase_t = 0.0;
    }
}

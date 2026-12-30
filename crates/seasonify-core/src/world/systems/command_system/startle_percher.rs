use super::*;

pub(super) fn startle_percher(
    ent: &mut EntityInstance,
    mon: &crate::MonitorState,
    origin_x: Option<f32>,
) {
    use crate::geometry::WorldPointPx;
    use crate::world::entity::perch::{FlightArc, PerchActivity};
    let LocomotionState::Perching(motion) = &mut ent.loco else {
        return;
    };
    if motion.flight.is_some() || motion.delivery.is_some() {
        return;
    }
    let scale = super::super::system_ctx::monitor_dpi_scale(mon);
    let start = WorldPointPx {
        x: mon.bounds.left as f32 + ent.kin.pos[0],
        y: mon.bounds.top as f32 + ent.kin.pos[1],
    };
    let right = origin_x.map_or(ent.kin.facing_right, |x| ent.kin.pos[0] >= x);
    let delta = if right { 75.0 } else { -75.0 } * scale;
    motion.flight = Some(FlightArc::takeoff(
        start,
        WorldPointPx {
            x: start.x + delta,
            y: start.y,
        },
        60.0 * scale,
        0.55,
        245.0 * scale,
    ));
    motion.offset_x += delta;
    motion.stroll_target_x = None;
    motion.state = PerchActivity::Flying;
    ent.kin.grounded = false;
}

pub(super) fn apply_shake(
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
    target: EntityInstanceId,
    intensity: f32,
) {
    if let Some(ent) = arena.get_mut(target) {
        ent.life.charges = ent.life.charges.saturating_sub(1);
        let add = (intensity * 0.04).clamp(0.02, 0.35);
        ent.kin.spin_rad_s = (ent.kin.spin_rad_s + add * 6.0).clamp(-8.0, 8.0);
        return;
    }
    mark_source_failed(arena, source);
}

pub(super) fn enabled_child<'a>(
    ctx: &SystemTickCtx<'a>,
    topology: &TopologyState,
    def_id: EntityDefId,
) -> Option<&'a crate::world::registry::CompiledEntityDef> {
    ctx.registry
        .compiled_by_id(def_id)
        .filter(|child| topology.entity_enabled(ctx.registry, child))
}

pub(crate) fn apply_spawn_child(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    def_id: EntityDefId,
    monitor: MonitorInstanceId,
    pos: [f32; 2],
    vel: [f32; 2],
) -> Option<EntityInstanceId> {
    let compiled = enabled_child(ctx, topology, def_id)?;
    let mon = ctx.find_monitor(monitor)?;
    let def = ctx.registry.entity_by_id(def_id)?;
    if def.spawn.rare.is_some() && compiled.spawn_count > 0 {
        let (local, total) =
            super::super::spawn_system::count_population(arena, def_id, monitor, true);
        let crosses = super::super::spawn_system::locomotion_crosses_monitors(&compiled.locomotion);
        if (if crosses { total } else { local }) >= usize::from(compiled.spawn_count) {
            return None;
        }
    }
    if matches!(
        def.spawn.enter,
        crate::world::SpawnTransition::FromCover { .. }
    ) {
        return super::super::spawn_system::try_spawn_one(
            ctx,
            mon,
            arena,
            compiled,
            def,
            0,
            Some((pos, vel)),
        );
    }
    let mut pos = pos;
    if !matches!(compiled.locomotion, LocomotionSpec::Projectile { .. }) {
        pos[0] = pos[0].clamp(4.0, mon.bounds.width().max(32) as f32 - 4.0);
    }
    if !super::super::spawn_system::has_spawn_room(arena, None, def_id, mon, pos, def, None) {
        return None;
    }
    if arena.is_full()
        && (compiled.flags.contains(EntityFlags::EVICTABLE) || !try_evict_one_cleanly(arena))
    {
        return None;
    }
    let mut child =
        arena.spawn_instance(compiled, mon.id, ctx.world_seed, EntityFlags::FROM_PARENT);
    position_spawned_child(mon, &mut child, compiled, pos, vel);
    if matches!(child.loco, LocomotionState::Static)
        && let Some(start) = def.spawn.positions.first()
    {
        child.kin.facing_right = start.facing_right;
    }
    arena.insert_entity(child)
}

fn position_spawned_child(
    mon: &crate::geometry::MonitorState,
    child: &mut EntityInstance,
    compiled: &crate::world::registry::CompiledEntityDef,
    pos: [f32; 2],
    vel: [f32; 2],
) {
    let mw = mon.bounds.width().max(32) as f32;
    let ground_y = monitor_ground_local_y(mon);
    let clamped_x = pos[0].clamp(4.0, (mw - 4.0).max(4.0));
    child.kin.vel = vel;
    if vel[0].abs() > 0.1 {
        child.kin.facing_right = vel[0] >= 0.0;
    }

    match &compiled.locomotion {
        LocomotionSpec::Ballistic { .. } => {
            child.anchor = Anchor::Free;
            child.kin.pos = [clamped_x, pos[1].min(ground_y - 2.0)];
            child.kin.grounded = false;
            child.loco = LocomotionState::FALLING;
            if child.is_evictable() && compiled.stages.is_empty() {
                child.life.ttl = Some(18.0);
            }
        }
        LocomotionSpec::Projectile { .. } | LocomotionSpec::FreeFlyer { .. } => {
            child.anchor = Anchor::Free;
            child.kin.pos = pos;
            child.kin.grounded = false;
        }
        _ => {
            if vel[1].abs() > 5.0 || pos[1] < ground_y - 6.0 {
                child.anchor = Anchor::Free;
                child.kin.pos = [clamped_x, pos[1]];
                child.kin.grounded = false;
            } else {
                child.anchor = Anchor::Surface {
                    surface: SurfaceRef::TaskbarTop(mon.id),
                    offset_x: clamped_x,
                };
                child.kin.pos = [clamped_x, ground_y];
                child.kin.grounded = true;
            }
        }
    }
}

pub(super) fn is_unclaimed(part: &EntityInstance) -> bool {
    part.assembly.parent.is_none()
        && part.carried_by.is_none()
        && !matches!(part.anchor, Anchor::Socket { .. })
}

pub(crate) fn apply_attach(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
    host: EntityInstanceId,
    part_entity: EntityInstanceId,
    part_index: u8,
) {
    if host == part_entity || !arena.get(part_entity).is_some_and(is_unclaimed) {
        mark_source_failed(arena, source);
        return;
    }
    let Some(host_def) = arena.get(host).map(|h| h.def) else {
        mark_source_failed(arena, source);
        return;
    };
    let Some(bp) = ctx
        .registry
        .compiled_by_id(host_def)
        .and_then(|c| c.blueprint_id)
        .and_then(|bid| ctx.registry.blueprint(bid))
    else {
        mark_source_failed(arena, source);
        return;
    };
    let max_parts = bp.parts.len();
    let idx = usize::from(part_index);
    let already_filled = arena
        .get(host)
        .is_none_or(|h| idx >= max_parts || h.assembly.filled.contains(idx));
    if already_filled {
        mark_source_failed(arena, source);
        return;
    }
    let mut construction = false;
    let mut monitor = None;
    if let Some(h) = arena.get_mut(host) {
        h.assembly.filled.insert(idx);
        construction = h.assembly.motion == ConstructionMotion::Building;
        monitor = Some(h.monitor);
    }
    if let Some(p) = arena.get_mut(part_entity) {
        if construction {
            p.assembly.motion = ConstructionMotion::Attached;
            p.genome.size_mul = 1.0;
        } else if matches!(
            p.assembly.motion,
            ConstructionMotion::Loose { .. } | ConstructionMotion::Swept
        ) {
            p.assembly.motion = ConstructionMotion::None;
        }
        if let Some(mid) = monitor {
            p.monitor = mid;
        }
        p.assembly.parent = Some(host);
        p.assembly.parent_part = part_index;
        p.anchor = Anchor::Socket {
            host,
            socket: part_index,
        };
        p.kin.vel = [0.0, 0.0];
        p.kin.grounded = true;
    }
}

pub(crate) fn apply_detach(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    source: Option<EntityInstanceId>,
    host: EntityInstanceId,
    part_index: Option<u8>,
    impulse: [f32; 2],
    cascade: bool,
) {
    let Some(host_def) = arena.get(host).map(|h| h.def) else {
        mark_source_failed(arena, source);
        return;
    };
    let Some(bp) = ctx
        .registry
        .compiled_by_id(host_def)
        .and_then(|c| c.blueprint_id)
        .and_then(|bid| ctx.registry.blueprint(bid))
    else {
        mark_source_failed(arena, source);
        return;
    };
    if part_index.is_some_and(|i| {
        arena
            .get(host)
            .is_none_or(|h| !h.assembly.filled.contains(usize::from(i)))
    }) {
        return;
    }
    detach_blueprint_subtree(arena, bp, host, part_index, impulse, cascade);
    if let Some(h) = arena
        .get_mut(host)
        .filter(|h| h.assembly.motion == crate::world::entity::ConstructionMotion::Building)
    {
        super::super::assembly_system::set_cooldown(h, 2.4);
    }
}

pub(super) fn claim_socket(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    host: EntityInstanceId,
    socket: u8,
    kind: SocketKind,
    tags: TagMask,
) -> Option<bool> {
    if !super::super::brain_system::socket_available(ctx, arena, host, socket, kind, tags) {
        return None;
    }
    let host = arena.get_mut(host)?;
    let idx = usize::from(socket);
    let def = ctx.registry.compiled_by_id(host.def)?.sockets.get(idx)?;
    let occupied = host.assembly.socket_occupancy.get_mut(idx)?;
    *occupied += 1;
    Some(host.kin.facing_right == def.facing_right)
}

pub(super) fn apply_pick_up(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    carrier: EntityInstanceId,
    target: EntityInstanceId,
    socket: u8,
) {
    let Some(tags) = arena
        .get(target)
        .filter(|e| e.can_pick_up())
        .map(|e| e.tags)
    else {
        mark_source_failed(arena, Some(carrier));
        return;
    };
    if would_cycle(arena, target, carrier)
        || arena
            .get(carrier)
            .is_none_or(|c| c.carry.is_some() || c.life.hp <= 0.0)
        || claim_socket(ctx, arena, carrier, socket, SocketKind::Carry, tags).is_none()
    {
        mark_source_failed(arena, Some(carrier));
        return;
    }
    if let Some(c) = arena.get_mut(carrier) {
        c.carry = Some(target);
    }
    if let Some(t) = arena.get_mut(target) {
        t.carried_by = Some((carrier, socket));
        t.tags.insert_tag(crate::world::TagInterner::CARRIED);
        if let LocomotionState::Perching(motion) = &mut t.loco {
            motion.flight = None;
            motion.state = crate::world::entity::perch::PerchActivity::OnSocket;
        }
        if t.assembly.motion == ConstructionMotion::Swept {
            t.assembly.motion = ConstructionMotion::Loose { fragile: false };
        }
        t.anchor = Anchor::Socket {
            host: carrier,
            socket,
        };
        t.kin.vel = [0.0, 0.0];
        t.kin.grounded = true;
    }
}

pub(super) fn would_cycle(
    arena: &GenArena<EntityInstance>,
    guest: EntityInstanceId,
    mut host: EntityInstanceId,
) -> bool {
    for _ in 0..arena.len() {
        if guest == host {
            return true;
        }
        let Some(Anchor::Socket { host: parent, .. }) = arena.get(host).map(|e| e.anchor) else {
            return false;
        };
        host = parent;
    }
    true
}

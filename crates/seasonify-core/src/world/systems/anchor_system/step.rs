use super::*;

pub fn anchor_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        if follows_anchor(ent) {
            effects.id_scratch.push(id);
        }
    }

    for i in 0..effects.id_scratch.len() {
        let id = effects.id_scratch[i];
        resolve_surface_anchor_for(ctx, arena, topology, id);
    }

    for i in 0..effects.id_scratch.len() {
        let id = effects.id_scratch[i];
        resolve_socket_anchor_for(ctx, arena, topology, id);
    }
    effects.id_scratch.clear();
}

fn follows_anchor(ent: &EntityInstance) -> bool {
    ent.assembly.motion == ConstructionMotion::None || ent.carried_by.is_some()
}

pub(crate) fn sync_passengers(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    scratch: &mut Vec<EntityInstanceId>,
) {
    scratch.clear();
    scratch.extend(arena.iter().filter_map(|(id, e)| {
        let docked = e.assembly.parent.is_none() && matches!(e.anchor, Anchor::Socket { .. });
        (e.carried_by.is_none() && (docked || e.carry.is_some())).then_some(id)
    }));
    for &root in scratch.iter() {
        if arena.get(root).is_some_and(|e| e.assembly.parent.is_none()) {
            resolve_socket_anchor_for(ctx, arena, topology, root);
        }
        let mut host = root;
        while let Some(guest) = arena.get(host).and_then(|h| h.carry) {
            if arena
                .get(guest)
                .and_then(|e| e.carried_by)
                .is_none_or(|(owner, _)| owner != host)
            {
                break;
            }
            resolve_socket_anchor_for(ctx, arena, topology, guest);
            host = guest;
        }
    }
    scratch.clear();
}

fn resolve_surface_anchor_for(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    id: EntityInstanceId,
) {
    let Some(ent) = arena.get(id) else { return };
    if matches!(ent.loco, LocomotionState::Hopping { airborne: true, .. }) {
        return;
    }
    let anchor = ent.anchor;
    let Anchor::Surface { surface, offset_x } = anchor else {
        return;
    };
    match surface {
        SurfaceRef::TaskbarTop(mon_id) | SurfaceRef::ScreenBottom(mon_id) => {
            if let Some(mon) = ctx.find_monitor(mon_id)
                && let Some(ent) = arena.get_mut(id)
            {
                ent.monitor = mon.id;
                ent.kin.pos = [offset_x, monitor_ground_local_y(mon)];
                ent.kin.grounded = true;
            }
        }
        SurfaceRef::ScreenTop(mon_id) => {
            if let Some(mon) = ctx.find_monitor(mon_id)
                && let Some(ent) = arena.get_mut(id)
            {
                ent.monitor = mon.id;
                ent.kin.pos = [offset_x, 0.0];
                ent.kin.grounded = true;
            }
        }
        SurfaceRef::WindowTop(win_id) => {
            resolve_window_surface(ctx, arena, topology, id, win_id, offset_x, true);
        }
        SurfaceRef::WindowBottom(win_id) => {
            resolve_window_surface(ctx, arena, topology, id, win_id, offset_x, false);
        }
    }
}

fn resolve_window_surface(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    id: EntityInstanceId,
    win_id: WindowInstanceId,
    offset_x: f32,
    is_top: bool,
) {
    let Some(sample) = topology.window_motion(win_id) else {
        drop_entity_to_free_fall(arena, id, [0.0, 0.0]);
        return;
    };
    let w_px = sample.rect.width() as f32;
    let placement = arena.get(id).and_then(|ent| {
        let def = ctx.registry.entity_by_id(ent.def)?;
        let layout = def.spawn.window_layout?;
        let start = def.spawn.positions.get(usize::from(ent.window_position?))?;
        let scale = ctx.dpi_scale_for(ent.monitor);
        let x = if layout.min_visible_span_dip > 0.0 {
            let (left, right) = super::super::spawn_system::visible_window_span(
                ctx,
                ent.monitor,
                win_id,
                layout.min_visible_span_dip * scale,
            )?;
            let width = (i64::from(right) - i64::from(left)) as f32;
            let inset = (def.size_dip[0] * scale * 0.5).min(width * 0.5);
            let within =
                (width * start.x_fraction + start.offset_x_dip * scale).clamp(inset, width - inset);
            (i64::from(left) - i64::from(sample.rect.left)) as f32 + within
        } else {
            w_px * start.x_fraction + start.offset_x_dip * scale
        };
        Some((x, layout.offset_y_dip * scale))
    });
    let (offset_x, offset_y) = placement.unwrap_or((offset_x, 0.0));
    if !sample.participating || sample.minimized || offset_x < -8.0 || offset_x > w_px + 8.0 {
        drop_entity_to_free_fall(arena, id, sample.vel_px_s);
        return;
    }
    let world_x = sample.rect.left as f32 + offset_x;
    let world_y = if is_top {
        sample.rect.top as f32 + offset_y
    } else {
        sample.rect.bottom as f32 + offset_y
    };
    let Some(mon) = find_monitor_containing(ctx, world_x, world_y) else {
        drop_entity_to_free_fall(arena, id, sample.vel_px_s);
        return;
    };
    if let Some(ent) = arena.get_mut(id) {
        ent.monitor = mon.id;
        ent.kin.pos = [
            world_x - mon.bounds.left as f32,
            world_y - mon.bounds.top as f32,
        ];
        ent.kin.grounded = true;
    }
    let is_building = arena
        .get(id)
        .is_some_and(|e| e.assembly.motion == ConstructionMotion::Building);
    if sample.impulse_dip_s > 1.0 && !is_building {
        check_blueprint_impulse_detach(ctx, arena, id, sample.impulse_dip_s, sample.vel_px_s);
    }
}

fn find_monitor_containing<'a>(
    ctx: &SystemTickCtx<'a>,
    world_x: f32,
    world_y: f32,
) -> Option<&'a crate::geometry::MonitorState> {
    let wx = world_x.round() as i32;
    let wy = world_y.round() as i32;
    ctx.active_monitors.iter().copied().find(|m| {
        wx >= m.bounds.left && wx < m.bounds.right && wy >= m.bounds.top && wy < m.bounds.bottom
    })
}

fn drop_entity_to_free_fall(
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    inherited_vel: [f32; 2],
) {
    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    ent.anchor = Anchor::Free;
    ent.kin.grounded = false;
    ent.kin.vel = [inherited_vel[0] * 0.35, inherited_vel[1].max(0.0)];
    if !matches!(
        ent.loco,
        LocomotionState::Perching(_)
            | LocomotionState::FreeFlying { .. }
            | LocomotionState::PerchingFlight { .. }
            | LocomotionState::Projectile { .. }
    ) {
        ent.loco = LocomotionState::FALLING;
    }
}

fn resolve_socket_anchor_for(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    id: EntityInstanceId,
) {
    let Some((anchor, parent, parent_part)) = arena
        .get(id)
        .filter(|e| follows_anchor(e))
        .map(|e| (e.anchor, e.assembly.parent, e.assembly.parent_part))
    else {
        return;
    };
    let Anchor::Socket { host, socket } = anchor else {
        return;
    };
    let Some(host_snap) = read_host_socket_world(ctx, arena, host, socket, parent == Some(host))
    else {
        if let Some(ent) = arena.get_mut(id) {
            release_orphaned_guest(ent);
        }
        return;
    };

    let facing = arena.get(host).map(|h| h.kin.facing_right);
    if let Some(ent) = arena.get_mut(id) {
        if ent.carried_by.is_some()
            && let Some(facing) = facing
        {
            ent.kin.facing_right = facing;
        }
        ent.monitor = host_snap.0;
        ent.kin.pos = host_snap.1;
        ent.kin.vel = [0.0, 0.0];
        ent.kin.grounded = true;
    }

    if parent == Some(host) {
        check_cursor_swipe_part_detach(ctx, arena, topology, host, id, parent_part);
    }
}

pub(crate) fn release_orphaned_guest(ent: &mut EntityInstance) {
    if ent.carried_by.is_some() {
        ent.release_passenger(ent.monitor, ent.kin.pos, [0.0; 2]);
        return;
    }
    ent.anchor = Anchor::Free;
    ent.assembly.parent = None;
    ent.kin.grounded = false;
    if !matches!(
        ent.loco,
        LocomotionState::Perching(_)
            | LocomotionState::FreeFlying { .. }
            | LocomotionState::PerchingFlight { .. }
            | LocomotionState::Projectile { .. }
    ) {
        ent.loco = LocomotionState::FALLING;
    }
}

pub(super) fn read_host_socket_world(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    socket_idx: u8,
    is_blueprint_part: bool,
) -> Option<(MonitorInstanceId, [f32; 2])> {
    let host = arena.get(host_id)?;
    let growth = ctx
        .registry
        .entity_by_id(host.def)?
        .growth_at(host.life.age_sec)
        .unwrap_or(1.0);
    let scale = (f32::from(ctx.scene.creature_scale_pct) / 100.0).clamp(0.8, 1.6);
    let s =
        ctx.dpi_scale_for(host.monitor) * (scale * host.genome.size_mul * growth).clamp(0.2, 4.0);
    let dir = if host.kin.facing_right { 1.0 } else { -1.0 };
    let compiled = ctx.registry.compiled_by_id(host.def)?;

    let (off_dip, bone_idx) = if is_blueprint_part {
        let bp_id = compiled.blueprint_id?;
        let bp = ctx.registry.blueprint(bp_id)?;
        let part = bp.parts.get(usize::from(socket_idx))?;
        let b_idx = part.socket.bone.as_deref().and_then(|bname| {
            compiled
                .rig_id
                .and_then(|rid| ctx.registry.rig_by_id(rid)?.bone_index(bname))
        });
        (part.socket.offset_dip, b_idx)
    } else if let Some(sock) = compiled.sockets.get(usize::from(socket_idx)) {
        (sock.offset_dip, sock.bone_index)
    } else {
        ([0.0, -8.0], None)
    };

    let bone_off = bone_idx
        .and_then(|bi| host.anim.bone_offsets.get(usize::from(bi)))
        .copied()
        .unwrap_or_default();
    let px = host.kin.pos[0] + (off_dip[0] + bone_off[0]) * s * dir;
    let py = host.kin.pos[1] + (off_dip[1] + bone_off[1]) * s;
    Some((host.monitor, [px, py]))
}

fn check_cursor_swipe_part_detach(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &TopologyState,
    host_id: EntityInstanceId,
    part_ent_id: EntityInstanceId,
    part_idx: u8,
) {
    if topology.cursor_speed_dip_s <= 40.0 {
        return;
    }
    let Some((mon_id, pos, host_def)) = arena
        .get(part_ent_id)
        .zip(arena.get(host_id))
        .map(|(p, h)| (p.monitor, p.kin.pos, h.def))
    else {
        return;
    };
    let Some(mon) = ctx.find_monitor(mon_id) else {
        return;
    };
    let Some(cur_local) = topology.cursor_in_monitor(mon) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    if (cur_local.x - pos[0]).hypot(cur_local.y - pos[1]) > 24.0 * s {
        return;
    }
    let Some(bp) = lookup_entity_blueprint(ctx, host_def) else {
        return;
    };
    let Some(pdef) = bp.parts.get(usize::from(part_idx)) else {
        return;
    };
    if topology.cursor_speed_dip_s > pdef.strength {
        let cascade = pdef.cascade.unwrap_or(bp.cascade);
        detach_blueprint_subtree(
            arena,
            bp,
            host_id,
            Some(part_idx),
            topology.cursor_vel_px_s,
            cascade,
        );
    }
}

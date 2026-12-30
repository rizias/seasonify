use super::*;

pub(super) fn step_carry_action(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (stop_dist_dip, clip, max_dur): (f32, &str, f32),
) -> ActionStepResult {
    let Some(owner) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    if act.phase == EventPhase::Transferring {
        return if owner.carry.is_some() && owner.carry == act.target {
            ActionStepResult::Succeeded
        } else {
            ActionStepResult::Failed
        };
    }
    if owner.carry.is_some() || act.elapsed >= max_dur {
        return ActionStepResult::Failed;
    }
    let Some((target, pos)) = track_entity(env, arena, id, act, |_, e, _| {
        e.can_pick_up()
            && find_free_socket_on_host(env.ctx, arena, id, SocketKind::Carry, e.tags).is_some()
    }) else {
        return ActionStepResult::Failed;
    };
    let [x, y] = owner.kin.pos;
    let distance = (x - pos[0]).hypot(y - pos[1]);
    if distance > stop_dist_dip * env.ctx.dpi_scale_for(owner.monitor) + 0.001 {
        let Some(guest) = arena.get(target) else {
            return ActionStepResult::Failed;
        };
        let dt = env.ctx.dt_sec;
        return approach(
            act,
            [
                pos[0] + guest.kin.vel[0] * dt,
                pos[1] + guest.kin.vel[1] * dt,
            ],
        );
    }
    act.intent = MotionIntent::HoldInPlace;
    if !commands.has_active_room(owner.monitor) {
        return ActionStepResult::Running;
    }
    act.phase = EventPhase::Transferring;
    set_entity_clip_by_name(env.ctx, arena, id, clip);
    queue_pickup(env.ctx, arena, commands, id, target)
}

fn queue_pickup(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    carrier: EntityInstanceId,
    target: EntityInstanceId,
) -> ActionStepResult {
    let Some((owner, part)) = arena.get(carrier).zip(arena.get(target)) else {
        return ActionStepResult::Failed;
    };
    let Some(socket) = find_free_socket_on_host(ctx, arena, carrier, SocketKind::Carry, part.tags)
    else {
        return ActionStepResult::Failed;
    };
    commands.push_for(
        owner.monitor,
        WorldCommand::PickUp {
            carrier,
            target,
            socket,
        },
    );
    ActionStepResult::Running
}

pub(super) fn step_drop_carried(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    location: &DropLocation,
    max_dur: f32,
) -> ActionStepResult {
    let Some(owner) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    if act.phase == EventPhase::Transferring {
        return if owner.carry.is_none() {
            ActionStepResult::Succeeded
        } else {
            ActionStepResult::Failed
        };
    }
    let Some(guest) = owner.carry else {
        return ActionStepResult::Failed;
    };
    let Some(passenger) = arena
        .get(guest)
        .filter(|e| e.carried_by.is_some_and(|(host, _)| host == id))
    else {
        return ActionStepResult::Failed;
    };
    if act.elapsed >= max_dur {
        return ActionStepResult::Failed;
    }
    let dock = match *location {
        DropLocation::Here => {
            act.target = Some(guest);
            None
        }
        DropLocation::Socket { socket_kind, .. } => {
            let Some((host, socket, pos)) =
                delivery_socket(env, arena, id, act, guest, passenger.tags, socket_kind)
            else {
                return ActionStepResult::Failed;
            };
            if !in_dock_range(
                owner.kin.pos,
                pos,
                owner.kin.grounded,
                env.ctx.dpi_scale_for(owner.monitor),
            ) {
                return approach(act, pos);
            }
            Some((host, socket, socket_kind))
        }
    };
    act.intent = MotionIntent::HoldInPlace;
    if commands.has_active_room(owner.monitor) {
        commands.push_for(
            owner.monitor,
            WorldCommand::DropCarried {
                carrier: id,
                guest,
                dock,
            },
        );
        act.phase = EventPhase::Transferring;
    }
    ActionStepResult::Running
}

fn delivery_socket(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    guest: EntityInstanceId,
    tags: TagMask,
    kind: SocketKind,
) -> Option<(EntityInstanceId, u8, [f32; 2])> {
    let chosen = act.socket;
    let select = |host| match chosen {
        Some(idx) => socket_available(env.ctx, arena, host, idx, kind, tags).then_some(idx),
        None => find_free_socket_on_host(env.ctx, arena, host, kind, tags),
    };
    let (host, local) = track_entity(env, arena, id, act, |host, e, _| {
        host != guest && e.carried_by.is_none() && select(host).is_some()
    })?;
    let socket = select(host)?;
    act.socket = Some(socket);
    let (_, pos) = resolve_socket_position(env.ctx, arena, host, socket)?;
    let origin = arena.get(host)?.kin.pos;
    Some((
        host,
        socket,
        [
            local[0] + (pos[0] - origin[0]),
            local[1] + (pos[1] - origin[1]),
        ],
    ))
}

fn approach(act: &mut ActiveEvent, target: [f32; 2]) -> ActionStepResult {
    act.intent = MotionIntent::MoveToPoint {
        target,
        run: true,
        stop_dist_dip: 0.0,
    };
    ActionStepResult::Running
}

fn available_part(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    carrier: EntityInstanceId,
    host: EntityInstanceId,
    tags: &[String],
) -> Option<SpatialHit> {
    let owner = arena.get(carrier)?;
    let [x, y] = owner.kin.pos;
    let query = SpatialMaskQuery {
        monitor: owner.monitor,
        origin_px: LocalPointPx { x, y },
        radius_dip: 2400.0,
        mask: env.ctx.registry.tags().mask(tags),
        dpi_scale: env.ctx.dpi_scale_for(owner.monitor),
        exclude: Some(carrier),
    };
    env.grid.query_nearest_mask_where(query, |entry| {
        arena.get(entry.id).is_some_and(EntityInstance::can_pick_up)
            && find_matching_blueprint_part_index(env.ctx, arena, host, entry.id).is_some()
    })
}

pub(super) fn step_deliver_part(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (part_tags, to_bp_tag, max_travel_sec): (&[String], &str, f32),
) -> ActionStepResult {
    if arena
        .get(id)
        .is_some_and(|e| matches!(e.loco, LocomotionState::Perching(_)))
        && env
            .ctx
            .registry
            .tags()
            .lookup(to_bp_tag)
            .is_some_and(|tag| {
                arena.iter().any(|(_, h)| {
                    h.assembly.motion == crate::world::entity::ConstructionMotion::Building
                        && h.tags.contains_tag(tag)
                })
            })
    {
        return if act.phase == EventPhase::Exit {
            ActionStepResult::Succeeded
        } else if act.elapsed >= max_travel_sec {
            ActionStepResult::Failed
        } else {
            ActionStepResult::Running
        };
    }
    if act.elapsed >= max_travel_sec.max(0.3) {
        return ActionStepResult::Failed;
    }
    let Some((mon_id, pos, carried_opt)) = arena.get(id).map(|e| (e.monitor, e.kin.pos, e.carry))
    else {
        return ActionStepResult::Failed;
    };
    let s = env.ctx.dpi_scale_for(mon_id);

    let bp_tags = [to_bp_tag];
    let Some(bp_hit) = find_nearest_matching_tags(env, mon_id, pos, &bp_tags, 2400.0, id) else {
        return ActionStepResult::Failed;
    };
    let Some(part_id) = carried_opt else {
        let Some(hit) = available_part(env, arena, id, bp_hit.id, part_tags) else {
            return ActionStepResult::Failed;
        };
        if hit.dist_px <= 18.0 * s {
            return queue_pickup(env.ctx, arena, commands, id, hit.id);
        }
        act.intent = MotionIntent::MoveToPoint {
            target: [hit.pos_px.x, hit.pos_px.y],
            run: true,
            stop_dist_dip: 12.0,
        };
        return ActionStepResult::Running;
    };

    let Some(slot_idx) = find_matching_blueprint_part_index(env.ctx, arena, bp_hit.id, part_id)
    else {
        return ActionStepResult::Failed;
    };
    if bp_hit.dist_px <= 22.0 * s {
        let _ = commands.push_for(
            mon_id,
            WorldCommand::Drop {
                carrier: id,
                release_vel: [0.0, 0.0],
            },
        );
        let _ = commands.push_for(
            mon_id,
            WorldCommand::DeliverPart {
                source: Some(id),
                host: bp_hit.id,
                part_entity: part_id,
                part_index: slot_idx,
            },
        );
        return ActionStepResult::Succeeded;
    }
    act.intent = MotionIntent::MoveToPoint {
        target: [bp_hit.pos_px.x, bp_hit.pos_px.y],
        run: true,
        stop_dist_dip: 16.0,
    };
    ActionStepResult::Running
}

pub(super) fn step_self_assemble(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    part_tags: &[String],
    search_radius_dip: f32,
) -> ActionStepResult {
    let Some(host) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    let Some(hit) = find_nearest_matching_tags(
        env,
        host.monitor,
        host.kin.pos,
        part_tags,
        search_radius_dip,
        id,
    ) else {
        return ActionStepResult::Failed;
    };
    let Some(part_idx) = find_matching_blueprint_part_index(env.ctx, arena, id, hit.id) else {
        return ActionStepResult::Failed;
    };
    let _ = commands.push_for(
        host.monitor,
        WorldCommand::DeliverPart {
            source: Some(id),
            host: id,
            part_entity: hit.id,
            part_index: part_idx,
        },
    );
    ActionStepResult::Succeeded
}

fn find_matching_blueprint_part_index(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    part_ent_id: EntityInstanceId,
) -> Option<u8> {
    let host = arena.get(host_id)?;
    let part_ent = arena.get(part_ent_id)?;
    let bid = ctx.registry.compiled_by_id(host.def)?.blueprint_id?;
    let bp = ctx.registry.blueprint(bid)?;
    for (idx, pdef) in bp.parts.iter().enumerate() {
        if host.assembly.filled.contains(idx) {
            continue;
        }
        let parent_ready = pdef.parent.as_deref().is_none_or(|pname| {
            bp.parts
                .iter()
                .position(|cand| cand.id == pname)
                .is_some_and(|pidx| host.assembly.filled.contains(pidx))
        });
        if !parent_ready {
            continue;
        }
        let tag_ok = pdef.accepts_tags.is_empty()
            || pdef.accepts_tags.iter().any(|t| {
                ctx.registry
                    .tags()
                    .lookup(t)
                    .is_some_and(|tid| part_ent.tags.contains_tag(tid))
            });
        if tag_ok && let Ok(idx_u8) = u8::try_from(idx) {
            return Some(idx_u8);
        }
    }
    None
}

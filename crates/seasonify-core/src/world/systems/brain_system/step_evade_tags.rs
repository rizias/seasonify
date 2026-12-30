use super::*;

pub(super) fn step_evade_tags(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (threat_tags, exit_radius_dip, flee_mode, max_dur): (&[String], f32, FleeMode, f32),
) -> ActionStepResult {
    let Some((mon_id, pos)) = arena.get(id).map(|e| (e.monitor, e.kin.pos)) else {
        return ActionStepResult::Failed;
    };
    let mut mask = TagMask::EMPTY;
    for raw in threat_tags {
        if let Some(tid) = env.ctx.registry.tags().lookup(raw) {
            mask.insert_tag(tid);
        }
    }
    let s = env.ctx.dpi_scale_for(mon_id);
    let nearest = env.grid.query_nearest_mask(SpatialMaskQuery {
        monitor: mon_id,
        origin_px: LocalPointPx {
            x: pos[0],
            y: pos[1],
        },
        radius_dip: exit_radius_dip.max(32.0),
        mask,
        dpi_scale: s,
        exclude: Some(id),
    });

    let Some(hit) = nearest else {
        return if act.elapsed > env.ctx.dt_sec * 1.5 {
            ActionStepResult::Succeeded
        } else {
            ActionStepResult::Failed
        };
    };

    if flee_mode == FleeMode::Burrow {
        if let Some(ent) = arena.get_mut(id) {
            let frac = (1.0 - act.elapsed / 0.35).clamp(0.0, 1.0);
            ent.loco = LocomotionState::Crawling {
                burrowed: frac < 0.25,
                emerge_frac: frac,
                phase_t: act.elapsed,
            };
        }
        act.intent = MotionIntent::HoldInPlace;
    } else {
        act.intent = MotionIntent::FleeFrom {
            threat_pos: [hit.pos_px.x, hit.pos_px.y],
            run: true,
        };
    }

    if act.elapsed >= max_dur {
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Running
    }
}

pub(super) fn step_use_socket(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (target_tag, socket_kind, max_travel_sec, dwell_sec, perform_clip, undock_mode): (
        &str,
        SocketKind,
        f32,
        f32,
        &str,
        UndockMode,
    ),
) -> ActionStepResult {
    match act.phase {
        EventPhase::Approach => step_socket_approach(
            env,
            arena,
            commands,
            id,
            act,
            (target_tag, socket_kind, max_travel_sec, perform_clip),
        ),
        EventPhase::Perform => step_socket_perform(
            env,
            arena,
            commands,
            id,
            act,
            (socket_kind, dwell_sec, perform_clip),
        ),
        EventPhase::Exit => step_socket_exit(env.ctx, arena, id, act, undock_mode),
        EventPhase::Firing { .. }
        | EventPhase::Tracking
        | EventPhase::Transferring
        | EventPhase::Patrolling { .. } => ActionStepResult::Failed,
    }
}

pub(super) fn in_dock_range(pos: [f32; 2], target: [f32; 2], grounded: bool, scale: f32) -> bool {
    let dx = (target[0] - pos[0]).abs();
    let dy = (target[1] - pos[1]).abs();
    dx.hypot(dy) <= 16.0 * scale || (grounded && dx <= 14.0 * scale && dy <= 36.0 * scale)
}

fn step_socket_approach(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (target_tag, socket_kind, max_travel_sec, perform_clip): (&str, SocketKind, f32, &str),
) -> ActionStepResult {
    if act.target.is_none() {
        let Some((host_id, sock_idx)) =
            acquire_candidate_socket_host(env, arena, id, target_tag, socket_kind)
        else {
            return ActionStepResult::Failed;
        };
        act.target = Some(host_id);
        act.socket = Some(sock_idx);
    }
    let (Some(host_id), Some(sock_idx)) = (act.target, act.socket) else {
        return ActionStepResult::Failed;
    };
    if socket_kind == SocketKind::Cling && !socket_is_exposed(env.ctx, arena, host_id, sock_idx) {
        if let Some(guest) = arena.get_mut(id)
            && matches!(guest.loco, LocomotionState::PerchingFlight { .. })
        {
            guest.loco = LocomotionState::Static;
        }
        act.target = None;
        act.phase = EventPhase::Exit;
        act.elapsed = 0.0;
        return ActionStepResult::Running;
    }
    let Some((host_mon, sock_pos)) = resolve_socket_position(env.ctx, arena, host_id, sock_idx)
    else {
        return ActionStepResult::Failed;
    };
    let Some((ent_mon, pos, grounded)) = arena
        .get(id)
        .map(|e| (e.monitor, e.kin.pos, e.kin.grounded))
    else {
        return ActionStepResult::Failed;
    };
    if ent_mon != host_mon {
        return ActionStepResult::Failed;
    }
    let s = env.ctx.dpi_scale_for(ent_mon);
    if in_dock_range(pos, sock_pos, grounded, s) {
        if !commands.has_active_room(ent_mon) {
            return ActionStepResult::Running;
        }
        act.phase = EventPhase::Perform;
        act.elapsed = 0.0;
        act.intent = MotionIntent::HoldInPlace;
        set_entity_clip_by_name(env.ctx, arena, id, perform_clip);
        let _ = commands.push_for(
            ent_mon,
            WorldCommand::OccupySocket {
                guest: id,
                host: host_id,
                socket: sock_idx,
            },
        );
        return ActionStepResult::Running;
    }
    if act.elapsed >= max_travel_sec.max(0.25) {
        return ActionStepResult::Failed;
    }
    act.intent = MotionIntent::MoveToPoint {
        target: sock_pos,
        run: true,
        stop_dist_dip: 8.0,
    };
    ActionStepResult::Running
}

fn step_socket_perform(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (kind, dwell_sec, perform_clip): (SocketKind, f32, &str),
) -> ActionStepResult {
    let (Some(host_id), Some(sock_idx)) = (act.target, act.socket) else {
        return ActionStepResult::Failed;
    };
    let Some(guest) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    if arena.get(host_id).is_none()
        || guest.anchor
            != (Anchor::Socket {
                host: host_id,
                socket: sock_idx,
            })
    {
        return ActionStepResult::Failed;
    }
    let monitor = guest.monitor;
    act.intent = MotionIntent::HoldInPlace;
    set_entity_clip_by_name(env.ctx, arena, id, perform_clip);
    let interrupted =
        kind == SocketKind::Cling && !socket_is_exposed(env.ctx, arena, host_id, sock_idx);
    if interrupted || act.elapsed >= dwell_sec.max(0.1) {
        let _ = commands.push_for(
            monitor,
            WorldCommand::ReleaseSocket {
                guest: id,
                host: host_id,
                socket: sock_idx,
            },
        );
        if interrupted {
            act.target = None;
        }
        act.phase = EventPhase::Exit;
        act.elapsed = 0.0;
    }
    ActionStepResult::Running
}

fn step_socket_exit(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    undock_mode: UndockMode,
) -> ActionStepResult {
    let Some(guest) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    if matches!(guest.anchor, Anchor::Socket { .. }) {
        act.intent = MotionIntent::HoldInPlace;
        return ActionStepResult::Running;
    }
    let [x, y] = guest.kin.pos;
    let s = ctx.dpi_scale_for(guest.monitor);
    let percher = ctx
        .registry
        .compiled_by_id(guest.def)
        .is_some_and(|c| matches!(c.locomotion, crate::world::LocomotionSpec::Percher { .. }));
    let target = match undock_mode {
        UndockMode::FlyAway if percher => {
            let Some(mon) = ctx.find_monitor(guest.monitor) else {
                return ActionStepResult::Failed;
            };
            let width = mon.bounds.width() as f32;
            let edge = if x < width * 0.5 {
                -48.0 * s
            } else {
                width + 48.0 * s
            };
            [edge, (y - 72.0 * s).max(12.0 * s)]
        }
        UndockMode::FlyAway => [x + 48.0 * s, (y - 36.0 * s).max(12.0 * s)],
        UndockMode::HopOff => [x + 36.0 * s, y],
    };
    act.intent = MotionIntent::MoveToPoint {
        target,
        run: true,
        stop_dist_dip: 4.0,
    };
    if act.elapsed < 0.15 {
        ActionStepResult::Running
    } else if act.target.is_some() {
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Failed
    }
}

fn acquire_candidate_socket_host(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    guest_id: EntityInstanceId,
    target_tag: &str,
    socket_kind: SocketKind,
) -> Option<(EntityInstanceId, u8)> {
    let guest = arena.get(guest_id)?;
    let tid = env.ctx.registry.tags().lookup(target_tag)?;
    let mut best: Option<(f32, EntityInstanceId, u8)> = None;
    env.grid.visit_within(
        SpatialQuery {
            monitor: guest.monitor,
            origin_px: LocalPointPx {
                x: guest.kin.pos[0],
                y: guest.kin.pos[1],
            },
            radius_dip: 2400.0,
            tag_mask_or_id: u32::from(tid.0),
            dpi_scale: env.ctx.dpi_scale_for(guest.monitor),
            exclude: Some(guest_id),
        },
        |h| {
            if best.is_none_or(|(dist, id, _)| (h.dist_px, h.id.slot) < (dist, id.slot))
                && let Some(socket) =
                    find_free_socket_on_host(env.ctx, arena, h.id, socket_kind, guest.tags)
            {
                best = Some((h.dist_px, h.id, socket));
            }
        },
    );
    best.map(|(_, id, socket)| (id, socket))
}

pub(super) fn step_traverse_clear(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    action: &BehaviorAction,
    elapsed: f32,
    max_dur: f32,
) -> ActionStepResult {
    let Some(ent) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    let BehaviorAction::TraverseAndClearMedium {
        target_media,
        target_residual_dip,
        sweep_debris_tags,
        spray_particle,
        blade_offset_dip,
    } = action
    else {
        return ActionStepResult::Failed;
    };
    let Some(owner) = env.ctx.find_monitor(ent.monitor) else {
        return ActionStepResult::Failed;
    };
    let direction = if ent.kin.facing_right { 1.0 } else { -1.0 };
    let scale = monitor_dpi_scale(owner);
    let world_x = owner.bounds.left as f32 + ent.kin.pos[0] + direction * blade_offset_dip * scale;
    for &mon in env.ctx.active_monitors {
        if owner.id != mon.id && !super::super::locomotion_system::share_ground_seam(owner, mon) {
            continue;
        }
        let x = world_x - mon.bounds.left as f32;
        let half_width = 14.0 * monitor_dpi_scale(mon);
        if x + half_width < 0.0 || x - half_width > mon.bounds.width() as f32 {
            continue;
        }
        for medium in target_media {
            clear_blade_footprint(
                env.ctx,
                commands,
                (id, owner.id),
                mon,
                x,
                medium,
                (*target_residual_dip, spray_particle),
            );
        }
    }
    sweep_tagged_debris(env, arena, commands, id, sweep_debris_tags);
    if elapsed >= max_dur {
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Running
    }
}

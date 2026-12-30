use super::*;

struct ProjectileBurst {
    def_id: crate::world::EntityDefId,
    pos: [f32; 2],
    speed: f32,
    angle: f32,
    spread_deg: f32,
    burst: u8,
    burst_interval_sec: f32,
    time: f32,
    target: Option<EntityInstanceId>,
}

fn aim_projectile_angle(
    env: BrainEnv<'_>,
    id: EntityInstanceId,
    ent: &EntityInstance,
    pos: [f32; 2],
    target_tags: &[String],
    range_dip: f32,
) -> Option<(f32, Option<EntityInstanceId>)> {
    if target_tags.is_empty() {
        let angle = if ent.kin.facing_right {
            0.0
        } else {
            std::f32::consts::PI
        };
        return Some((angle, None));
    }
    let scale = env.ctx.dpi_scale_for(ent.monitor);
    let teams = env.ctx.registry.tags().teams(ent.tags);
    let query = SpatialMaskQuery {
        monitor: ent.monitor,
        origin_px: LocalPointPx {
            x: ent.kin.pos[0],
            y: ent.kin.pos[1],
        },
        radius_dip: range_dip,
        mask: env.ctx.registry.tags().mask(target_tags),
        dpi_scale: scale,
        exclude: Some(id),
    };
    let hit = env
        .grid
        .query_nearest_mask_where(query, |entry| !teams.intersects(&entry.tags))?;
    Some((
        (hit.pos_px.y - pos[1]).atan2(hit.pos_px.x - pos[0]),
        Some(hit.id),
    ))
}

fn queue_projectile_burst(
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    ent: &mut EntityInstance,
    mut fired: u8,
    spec: &ProjectileBurst,
) -> u8 {
    let monitor = ent.monitor;
    while fired < spec.burst && spec.time + 1e-6 >= f32::from(fired) * spec.burst_interval_sec {
        let jitter = ent
            .rng
            .range_f32(-spec.spread_deg, spec.spread_deg)
            .to_radians();
        let (sin, cos) = (spec.angle + jitter).sin_cos();
        commands.push_for(
            monitor,
            WorldCommand::LaunchProjectile {
                source: id,
                target: spec.target,
                def: spec.def_id,
                monitor,
                pos: spec.pos,
                vel: [cos * spec.speed, sin * spec.speed],
            },
        );
        fired += 1;
    }
    fired
}

fn resolve_projectile_muzzle(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    projectile: &str,
    muzzle_socket: Option<&str>,
    muzzle_offset_dip: [f32; 2],
) -> Option<(crate::world::EntityDefId, f32, [f32; 2])> {
    let def = ctx.registry.compiled_for(projectile)?;
    let crate::world::types::LocomotionSpec::Projectile {
        speed_dip_s: default_speed,
        ..
    } = def.locomotion
    else {
        return None;
    };
    let pos = muzzle_position(ctx, arena, id, muzzle_socket, muzzle_offset_dip)?;
    Some((def.def_id, default_speed, pos))
}

pub(super) fn step_fire_projectile(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    action: &BehaviorAction,
    max_dur: f32,
) -> ActionStepResult {
    let BehaviorAction::FireProjectile {
        projectile,
        target_tags,
        speed_dip_s,
        range_dip,
        spread_deg,
        muzzle_socket,
        muzzle_offset_dip,
        burst,
        burst_interval_sec,
    } = action
    else {
        return ActionStepResult::Failed;
    };
    let fired = match act.phase {
        EventPhase::Firing { fired } => fired,
        _ => 0,
    };
    let time = (act.elapsed - env.ctx.dt_sec).max(0.0);
    if time > max_dur {
        return ActionStepResult::Failed;
    }
    if time + 1e-6 < f32::from(fired) * burst_interval_sec {
        return ActionStepResult::Running;
    }
    let Some((def_id, default_speed, pos)) = resolve_projectile_muzzle(
        env.ctx,
        arena,
        id,
        projectile,
        muzzle_socket.as_deref(),
        *muzzle_offset_dip,
    ) else {
        return ActionStepResult::Failed;
    };
    let Some(ent) = arena.get_mut(id) else {
        return ActionStepResult::Failed;
    };
    let speed = speed_dip_s.unwrap_or(default_speed) * env.ctx.dpi_scale_for(ent.monitor);
    let Some((angle, locked)) = aim_projectile_angle(env, id, ent, pos, target_tags, *range_dip)
    else {
        return ActionStepResult::Failed;
    };
    if locked.is_some() {
        act.target = locked;
    }
    let spec = ProjectileBurst {
        def_id,
        pos,
        speed,
        angle,
        spread_deg: *spread_deg,
        burst: *burst,
        burst_interval_sec: *burst_interval_sec,
        time,
        target: act.target,
    };
    let next_fired = queue_projectile_burst(commands, id, ent, fired, &spec);
    if next_fired == *burst {
        ActionStepResult::Succeeded
    } else {
        act.phase = EventPhase::Firing { fired: next_fired };
        ActionStepResult::Running
    }
}

fn muzzle_position(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    socket: Option<&str>,
    offset: [f32; 2],
) -> Option<[f32; 2]> {
    let ent = arena.get(id)?;
    let base = if let Some(name) = socket {
        let sockets = &ctx.registry.entity_by_id(ent.def)?.sockets;
        let index = sockets.iter().position(|s| s.id == name)?;
        resolve_socket_position(ctx, arena, id, u8::try_from(index).ok()?)?.1
    } else {
        ent.kin.pos
    };
    let scale = ctx.dpi_scale_for(ent.monitor);
    let forward = if ent.kin.facing_right { scale } else { -scale };
    Some([base[0] + offset[0] * forward, base[1] + offset[1] * scale])
}

pub(super) fn step_follow_target(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    keep_dist_dip: f32,
    max_dur: f32,
) -> ActionStepResult {
    let Some((_, target)) = track_entity(env, arena, id, act, |_, e, mask| {
        e.carried_by.is_none() || mask.contains_tag(crate::world::TagInterner::CARRIED)
    }) else {
        return ActionStepResult::Failed;
    };
    act.intent = MotionIntent::MoveToPoint {
        target,
        run: true,
        stop_dist_dip: keep_dist_dip,
    };
    if act.elapsed >= max_dur {
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Running
    }
}

pub(super) fn track_entity(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    eligible: impl Fn(EntityInstanceId, &EntityInstance, TagMask) -> bool,
) -> Option<(EntityInstanceId, [f32; 2])> {
    let actor = arena.get(id)?;
    let def = env.ctx.registry.compiled_by_id(actor.def)?;
    let mask = def.behaviors.get(usize::from(act.rule))?.target_mask;
    let origin = env.ctx.find_monitor(actor.monitor)?;
    let reaches = |mon: &crate::geometry::MonitorState| {
        origin.id == mon.id
            || (super::super::spawn_system::locomotion_crosses_monitors(&def.locomotion)
                && super::super::locomotion_system::same_strip(env.ctx, origin, mon))
    };
    let accepts = |key| {
        arena.get(key).is_some_and(|e| {
            e.is_live_target() && e.tags.contains_all(&mask) && eligible(key, e, mask)
        })
    };
    let target = if act.phase == EventPhase::Tracking {
        act.target.filter(|&key| accepts(key))?
    } else {
        nearest_live(env, id, actor, mask, reaches, accepts)?
    };
    let ent = arena.get(target)?;
    let mon = env.ctx.find_monitor(ent.monitor)?;
    if !reaches(mon) {
        return None;
    }
    act.phase = EventPhase::Tracking;
    act.target = Some(target);
    Some((
        target,
        [
            ent.kin.pos[0] + (mon.bounds.left - origin.bounds.left) as f32,
            ent.kin.pos[1] + (mon.bounds.top - origin.bounds.top) as f32,
        ],
    ))
}

fn nearest_live(
    env: BrainEnv<'_>,
    id: EntityInstanceId,
    actor: &EntityInstance,
    mask: TagMask,
    reaches: impl Fn(&crate::geometry::MonitorState) -> bool,
    accepts: impl Fn(EntityInstanceId) -> bool,
) -> Option<EntityInstanceId> {
    let origin = env.ctx.find_monitor(actor.monitor)?;
    env.ctx
        .active_monitors
        .iter()
        .copied()
        .filter(|mon| reaches(mon))
        .filter_map(|mon| {
            let x = actor.kin.pos[0] + (origin.bounds.left - mon.bounds.left) as f32;
            let y = actor.kin.pos[1] + (origin.bounds.top - mon.bounds.top) as f32;
            let scale = monitor_dpi_scale(mon);
            let radius = x.abs() + y.abs() + mon.bounds.width() as f32 + mon.bounds.height() as f32;
            env.grid.query_nearest_mask_where(
                SpatialMaskQuery {
                    monitor: mon.id,
                    origin_px: LocalPointPx { x, y },
                    radius_dip: radius / scale,
                    mask,
                    dpi_scale: scale,
                    exclude: Some(id),
                },
                |e| accepts(e.id),
            )
        })
        .min_by(|a, b| {
            a.dist_px
                .total_cmp(&b.dist_px)
                .then(a.id.slot.cmp(&b.id.slot))
        })
        .map(|hit| hit.id)
}

pub(super) fn step_patrol(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    waypoints: &PatrolWaypoints,
    pause_sec: f32,
    max_dur: f32,
) -> ActionStepResult {
    if act.elapsed >= max_dur {
        return ActionStepResult::Succeeded;
    }
    let Some(ent) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    let Some(mon) = env.ctx.find_monitor(ent.monitor) else {
        return ActionStepResult::Failed;
    };
    let (left, right) =
        super::super::locomotion_system::patrol_bounds(env.ctx, mon, ent, waypoints);
    let (mut heading, mut resume_at) = match act.phase {
        EventPhase::Patrolling { right, resume_at } => (right, resume_at),
        _ => (ent.kin.facing_right, 0.0),
    };
    let [x, y] = ent.kin.pos;
    let endpoint = |heading| if heading { right } else { left };
    if act.elapsed >= resume_at && (endpoint(heading) - x).abs() <= 0.001 {
        if extracts_at_edge(env.ctx, ent, waypoints, heading) {
            super::super::spawn_system::begin_entity_exit(env.ctx, arena, id);
            return ActionStepResult::Succeeded;
        }
        heading = !heading;
        resume_at = act.elapsed + pause_sec;
    }
    act.phase = EventPhase::Patrolling {
        right: heading,
        resume_at,
    };
    act.intent = if act.elapsed < resume_at || (left == right && (left - x).abs() <= 0.001) {
        MotionIntent::HoldInPlace
    } else {
        MotionIntent::MoveToPoint {
            target: [endpoint(heading), y],
            run: false,
            stop_dist_dip: 0.0,
        }
    };
    ActionStepResult::Running
}

fn extracts_at_edge(
    ctx: &SystemTickCtx<'_>,
    ent: &EntityInstance,
    waypoints: &PatrolWaypoints,
    right: bool,
) -> bool {
    let at_edge = match *waypoints {
        PatrolWaypoints::Surface => true,
        PatrolWaypoints::Band {
            min_fraction,
            max_fraction,
        } => {
            if right {
                max_fraction >= 1.0
            } else {
                min_fraction <= 0.0
            }
        }
    };
    at_edge
        && ent.carry.is_some()
        && !matches!(ent.anchor, Anchor::Surface {surface, ..} if surface.window().is_some())
        && ctx.registry.entity_by_id(ent.def).is_some_and(|def| {
            matches!(def.spawn.exit, crate::world::SpawnTransition::OffscreenEdge)
        })
}

pub(super) fn find_nearest_matching_tags(
    env: BrainEnv<'_>,
    mon_id: crate::geometry::MonitorInstanceId,
    pos: [f32; 2],
    tags: &[impl AsRef<str>],
    radius_dip: f32,
    exclude_id: EntityInstanceId,
) -> Option<SpatialHit> {
    let mask = env.ctx.registry.tags().mask(tags);
    env.grid.query_nearest_mask(SpatialMaskQuery {
        monitor: mon_id,
        origin_px: LocalPointPx {
            x: pos[0],
            y: pos[1],
        },
        radius_dip,
        mask,
        dpi_scale: env.ctx.dpi_scale_for(mon_id),
        exclude: Some(exclude_id),
    })
}

pub(super) fn set_entity_clip_by_name(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    clip_name: &str,
) {
    if clip_name.is_empty() {
        return;
    }
    let Some((cid, _)) = ctx.registry.clip_by_name(clip_name) else {
        return;
    };
    if let Some(ent) = arena.get_mut(id)
        && ent.anim.clip != cid
    {
        ent.anim.clip = cid;
        ent.anim.t = 0.0;
    }
}

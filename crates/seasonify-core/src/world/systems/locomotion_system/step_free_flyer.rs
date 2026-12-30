use super::*;

pub(super) fn step_free_flyer_locomotion(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    intent: MotionIntent,
    (speed_dip_s, turn_deg_s, band_dip, alt_origin, wander): (
        f32,
        f32,
        [f32; 2],
        AltitudeOrigin,
        f32,
    ),
) {
    let Some(mon_id) = arena.get(id).map(|e| e.monitor) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(mon_id) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let mw = mon.bounds.width().max(64) as f32;
    let ground_y = monitor_ground_local_y(mon);
    let (min_y, max_y) = compute_altitude_band_y(mon, ground_y, band_dip, alt_origin);
    let dt = ctx.dt_sec;

    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    let (mut heading, mut wander_t) = match ent.loco {
        LocomotionState::FreeFlying {
            heading_rad,
            wander_t,
        } => (heading_rad, wander_t),
        _ => (0.0, 1.0),
    };

    if speed_dip_s <= 0.0 || matches!(intent, MotionIntent::HoldInPlace) {
        ent.kin.vel = [0.0, 0.0];
        return;
    }

    let max_turn = turn_deg_s.max(0.0).to_radians() * dt;
    if let Some(desired_ang) = flyer_intent_angle(ent, intent, (mw, min_y, max_y, 28.0 * s)) {
        heading = steer_angle(heading, desired_ang, max_turn);
    } else if max_turn > 0.0 {
        wander_t -= dt;
        if wander_t <= 0.0 {
            wander_t = ent.rng.range_f32(0.45, 1.6);
            let delta = ent.rng.range_f32(-1.2, 1.2) * wander.clamp(0.15, 2.0);
            heading = wrap_angle_pi(heading + delta);
        }
    }

    let spd = speed_dip_s * ent.genome.tempo_mul * s;
    let (sn, cs) = heading.sin_cos();
    ent.kin.vel = [cs * spd, sn * spd];
    ent.kin.pos[0] += ent.kin.vel[0] * dt;
    ent.kin.pos[1] += ent.kin.vel[1] * dt;
    if !entering_edge(ctx, mon, ent, 12.0 * s) {
        ent.kin.pos[0] = ent.kin.pos[0].clamp(12.0 * s, (mw - 12.0 * s).max(12.0 * s));
        ent.kin.pos[1] = ent.kin.pos[1].clamp(min_y, max_y.max(min_y));
    }
    if ent.kin.vel[0].abs() > 1.0 {
        ent.kin.facing_right = ent.kin.vel[0] >= 0.0;
    }
    ent.kin.grounded = false;
    ent.loco = LocomotionState::FreeFlying {
        heading_rad: heading,
        wander_t,
    };
}

fn compute_altitude_band_y(
    mon: &MonitorState,
    ground_y: f32,
    band_dip: [f32; 2],
    origin: AltitudeOrigin,
) -> (f32, f32) {
    let band = [band_dip[0], band_dip[1].max(band_dip[0] + 8.0)];
    let (top, bottom) = altitude_range(mon, band, origin);
    match origin {
        AltitudeOrigin::ScreenTop => (top.max(8.0), bottom.min(ground_y - 8.0).max(top + 4.0)),
        AltitudeOrigin::ScreenBottom => (top.max(8.0), bottom.min(ground_y).max(12.0)),
        AltitudeOrigin::Surface => (top.max(8.0), bottom.max(12.0)),
    }
}

fn flyer_intent_angle(
    ent: &EntityInstance,
    intent: MotionIntent,
    (mw, min_y, max_y, margin): (f32, f32, f32, f32),
) -> Option<f32> {
    if ent.flags.contains(EntityFlags::EXITING) {
        return Some(if ent.kin.facing_right {
            0.0
        } else {
            std::f32::consts::PI
        });
    }
    match intent {
        MotionIntent::MoveToPoint { target, .. } => {
            Some((target[1] - ent.kin.pos[1]).atan2(target[0] - ent.kin.pos[0]))
        }
        MotionIntent::FleeFrom { threat_pos, .. } => {
            Some((ent.kin.pos[1] - threat_pos[1]).atan2(ent.kin.pos[0] - threat_pos[0]))
        }
        _ => {
            let x = ent.kin.pos[0];
            let y = ent.kin.pos[1];
            if x < margin {
                Some(0.0)
            } else if x > mw - margin {
                Some(std::f32::consts::PI)
            } else if y < min_y + 6.0 {
                Some(std::f32::consts::FRAC_PI_2)
            } else if y > max_y - 6.0 {
                Some(-std::f32::consts::FRAC_PI_2)
            } else {
                None
            }
        }
    }
}

pub(super) fn steer_angle(cur: f32, target: f32, max_step: f32) -> f32 {
    let diff = wrap_angle_pi(target - cur);
    wrap_angle_pi(cur + diff.clamp(-max_step, max_step))
}

pub(super) fn wrap_angle_pi(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

pub(super) fn step_wheeled_locomotion(
    ctx: &SystemTickCtx<'_>,
    ordered_mons: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    intent: MotionIntent,
    spec: &LocomotionSpec,
) {
    let LocomotionSpec::Wheeled {
        cruise_speed_dip_s,
        accel_dip_s2,
        wheel_radius_dip,
        cross_monitors,
        enter_exit_offscreen,
        ..
    } = *spec
    else {
        return;
    };
    let Some(ent) = arena.get_mut(id) else { return };
    let Some(mon) = ctx.find_monitor(ent.monitor) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let dt = ctx.dt_sec;
    let (span_min_x, span_max_x) =
        surface_local_x_bounds(ctx, mon, ordered_mons, ent, cross_monitors);
    let (mut cur_spd, mut wheel_ang) = match ent.loco {
        LocomotionState::Wheeled {
            speed_dip_s,
            wheel_angle_rad,
        } => (speed_dip_s, wheel_angle_rad),
        _ => (0.0, 0.0),
    };

    let target_spd = cruise_speed_dip_s * ent.genome.tempo_mul;
    let step_dv = accel_dip_s2.max(60.0) * dt;
    if cur_spd < target_spd {
        cur_spd = (cur_spd + step_dv).min(target_spd);
    } else {
        cur_spd = (cur_spd - step_dv).max(target_spd);
    }

    let vx = match intent {
        MotionIntent::MoveToPoint {
            target,
            stop_dist_dip,
            ..
        } => {
            ground_step(
                ent,
                target,
                stop_dist_dip * s,
                (span_min_x, span_max_x),
                cur_spd * s * dt,
            ) / dt
        }
        MotionIntent::HoldInPlace => 0.0,
        _ if ent.kin.facing_right => cur_spd * s,
        _ => -cur_spd * s,
    };
    ent.kin.vel = [vx, 0.0];
    ent.kin.pos[0] += vx * dt;
    let r_px = (wheel_radius_dip.max(1.0) * s).max(1.0);
    wheel_ang = (wheel_ang + (vx * dt) / r_px).rem_euclid(std::f32::consts::TAU);
    ent.loco = LocomotionState::Wheeled {
        speed_dip_s: vx.abs() / s,
        wheel_angle_rad: wheel_ang,
    };

    let directed = matches!(
        intent,
        MotionIntent::MoveToPoint { .. } | MotionIntent::HoldInPlace
    );
    if !directed && enter_exit_offscreen {
        sync_surface_anchor_x(ctx, mon, ent);
        advance_offscreen_pass(ctx, ordered_mons, arena, id, cross_monitors);
        return;
    }
    if !directed && !entering_edge(ctx, mon, ent, 16.0 * s) {
        clamp_or_wrap_within_bounds(ent, span_min_x, span_max_x, 16.0 * s, false);
    }
    sync_surface_anchor_x(ctx, mon, ent);

    if cross_monitors {
        try_transfer_across_monitor_seam(ordered_mons, arena, id);
    }
}

pub(super) fn advance_offscreen_pass(
    ctx: &SystemTickCtx<'_>,
    monitors: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    crosses: bool,
) {
    let Some(ent) = arena.get(id) else { return };
    let Some(idx) = monitors.iter().position(|m| m.id == ent.monitor) else {
        return;
    };
    let mon = monitors[idx];
    let x = ent.kin.pos[0];
    let width = mon.bounds.width() as f32;
    let right = ent.kin.facing_right;
    let over = if right { x - width } else { -x };
    if over < 0.0 {
        return;
    }
    let next = if right {
        monitors.get(idx + 1)
    } else {
        idx.checked_sub(1).and_then(|i| monitors.get(i))
    }
    .filter(|_| crosses);
    let adjacent = next.is_some_and(|n| {
        if right {
            monitors_are_adjacent(mon, n)
        } else {
            monitors_are_adjacent(n, mon)
        }
    });
    let finishing = ent.flags.contains(EntityFlags::EXITING)
        || ctx.registry.entity_by_id(ent.def).is_some_and(|def| {
            def.spawn.rare.is_some() && matches!(def.spawn.exit, SpawnTransition::OffscreenEdge)
        });
    let margin = if finishing {
        ctx.registry.compiled_by_id(ent.def).map_or(48.0, |c| {
            let scale = (f32::from(ctx.scene.creature_scale_pct) / 100.0).clamp(0.8, 1.6);
            (c.size_dip[0] * ent.genome.size_mul * scale).max(48.0)
        })
    } else {
        76.0
    } * monitor_dpi_scale(mon);
    if !adjacent && over < margin {
        return;
    }
    let Some(next) = next else {
        if finishing {
            super::super::spawn_system::finish_removal(ctx, arena, id);
        } else {
            super::super::command_system::consume_entity(arena, ctx.registry, ctx.world_seed, id);
        }
        return;
    };
    let nx = if adjacent {
        x + (mon.bounds.left - next.bounds.left) as f32
    } else if right {
        -64.0 * monitor_dpi_scale(next)
    } else {
        next.bounds.width() as f32 + 64.0 * monitor_dpi_scale(next)
    };
    if let Some(ent) = arena.get_mut(id) {
        ent.monitor = next.id;
        ent.kin.pos = [nx, remap_surface_y(next, ent.anchor)];
        ent.anchor = remap_anchor_monitor(ent.anchor, next.id, nx);
    }
}

pub(super) fn step_ballistic_locomotion(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    (gravity_dip_s2, drag, bounce, spin_deg_s, rest_on_surface): (f32, f32, f32, f32, bool),
    queues: &mut EffectQueues<'_>,
) {
    let Some(mon_id) = arena.get(id).map(|e| e.monitor) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(mon_id) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let ground_y = monitor_ground_local_y(mon);
    let dt = ctx.dt_sec;

    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    if matches!(ent.loco, LocomotionState::Ballistic { resting: true, .. }) {
        ent.kin.vel = [0.0, 0.0];
        return;
    }

    let previous_y = ent.kin.pos[1];
    let damp = 1.0 / (1.0 + drag.max(0.0) * dt);
    ent.kin.vel[0] *= damp;
    ent.kin.vel[1] = (ent.kin.vel[1] + gravity_dip_s2.max(0.0) * s * dt) * damp;
    ent.kin.pos[0] += ent.kin.vel[0] * dt;
    ent.kin.pos[1] += ent.kin.vel[1] * dt;
    let spin_rad = spin_deg_s.to_radians() + ent.kin.vel[0] * 0.015;
    ent.kin.rotation_rad = (ent.kin.rotation_rad + spin_rad * dt) % std::f32::consts::TAU;

    if ent.loco.cut_piece().is_some() {
        let [x, y] = ent.kin.pos;
        let screen_x = x + mon.bounds.left as f32;
        let floor = ctx
            .visible_ledges
            .iter()
            .filter(|l| {
                l.monitor == mon.id && (l.x_start as f32..l.x_end as f32).contains(&screen_x)
            })
            .map(|l| l.baseline_y as f32 - mon.bounds.top as f32)
            .filter(|&ledge_y| ledge_y >= previous_y)
            .fold(ground_y, f32::min);
        if y >= floor || ent.life.ttl.is_some_and(|ttl| ttl <= dt) {
            ent.kin.pos[1] = y.min(floor);
            super::super::decor_system::shatter_piece(
                ctx,
                arena,
                id,
                queues.topology,
                queues.particles,
            );
        }
        return;
    }

    if rest_on_surface && ent.kin.pos[1] >= ground_y {
        ent.kin.pos[1] = ground_y;
        if bounce > 0.05 && ent.kin.vel[1].abs() > 48.0 * s {
            ent.kin.vel[1] = -ent.kin.vel[1].abs() * bounce.clamp(0.0, 0.9);
            ent.kin.vel[0] *= 0.7;
        } else {
            ent.kin.vel = [0.0, 0.0];
            ent.kin.grounded = true;
            ent.loco = LocomotionState::RESTING;
            ent.anchor = Anchor::Surface {
                surface: SurfaceRef::TaskbarTop(mon.id),
                offset_x: ent.kin.pos[0],
            };
        }
    }
}

pub(super) const CONTACT_RADIUS_DIP: f32 = 18.0;

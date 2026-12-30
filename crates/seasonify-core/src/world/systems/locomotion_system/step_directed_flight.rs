use super::*;

fn directed_flight_params(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ent: &mut EntityInstance,
    spec: &LocomotionSpec,
    patrol: bool,
) -> Option<(f32, Option<f32>)> {
    let ground = monitor_ground_local_y(mon);
    match *spec {
        LocomotionSpec::Percher {
            flight_speed_dip_s, ..
        } => {
            if let LocomotionState::Perching(motion) = &mut ent.loco {
                motion.flight = None;
                motion.stroll_target_x = None;
                motion.state = crate::world::entity::perch::PerchActivity::ToSocket;
                motion.anim_phase += ctx.dt_sec * 22.0;
            } else if matches!(ent.loco, LocomotionState::PerchingFlight { .. }) {
                ent.loco = LocomotionState::Static;
            }
            if patrol {
                ent.kin.pos[1] = ent.kin.pos[1].clamp(10.0, (ground - 10.0).max(10.0));
            }
            Some((flight_speed_dip_s, None))
        }
        LocomotionSpec::FreeFlyer {
            max_speed_dip_s,
            cruise_speed_dip_s,
            turn_rate_deg_s,
            altitude_band_dip,
            altitude_from,
            ..
        } => {
            if patrol {
                let (top, bottom) = altitude_range(mon, altitude_band_dip, altitude_from);
                ent.kin.pos[1] = ent.kin.pos[1]
                    .clamp(top, bottom.max(top))
                    .clamp(0.0, ground.max(0.0));
                Some((cruise_speed_dip_s.unwrap_or(max_speed_dip_s), None))
            } else {
                let turn = turn_rate_deg_s.to_radians() * ctx.dt_sec;
                Some((max_speed_dip_s, (turn > 0.0).then_some(turn)))
            }
        }
        _ => None,
    }
}

pub(super) fn step_directed_flight(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ent: &mut EntityInstance,
    intent: MotionIntent,
    spec: &LocomotionSpec,
) -> bool {
    let scale = monitor_dpi_scale(mon);
    let patrol = ent
        .brain
        .active
        .is_some_and(|act| matches!(act.phase, crate::world::EventPhase::Patrolling { .. }));
    let Some((speed, turn)) = directed_flight_params(ctx, mon, ent, spec, patrol) else {
        return false;
    };
    ent.kin.vel = [0.0; 2];
    let MotionIntent::MoveToPoint {
        target,
        stop_dist_dip,
        ..
    } = intent
    else {
        return true;
    };
    let dy = if patrol {
        0.0
    } else {
        target[1] - ent.kin.pos[1]
    };
    let delta = [target[0] - ent.kin.pos[0], dy];
    if delta[0] != 0.0 {
        ent.kin.facing_right = delta[0] > 0.0;
    }
    let distance = delta[0].hypot(delta[1]);
    let step =
        (distance - stop_dist_dip * scale).min(speed * ent.genome.tempo_mul * scale * ctx.dt_sec);
    if step <= 0.0 {
        return true;
    }
    ent.anchor = Anchor::Free;
    ent.kin.grounded = false;
    let desired = delta[1].atan2(delta[0]);
    match &mut ent.loco {
        LocomotionState::Perching(_) => {}
        LocomotionState::FreeFlying { heading_rad, .. } => {
            *heading_rad = turn.map_or(desired, |angle| steer_angle(*heading_rad, desired, angle));
            if wrap_angle_pi(*heading_rad - desired).abs() > 0.001 {
                return true;
            }
        }
        _ => {
            ent.loco = LocomotionState::FreeFlying {
                heading_rad: desired,
                wander_t: 0.0,
            }
        }
    }
    let travel = delta.map(|v| v * (step / distance));
    ent.kin.vel = travel.map(|v| v / ctx.dt_sec);
    ent.kin.pos[0] += travel[0];
    ent.kin.pos[1] += travel[1];
    true
}

pub(super) fn altitude_range(
    mon: &MonitorState,
    band: [f32; 2],
    origin: AltitudeOrigin,
) -> (f32, f32) {
    let [lo, hi] = band.map(|dip| dip * monitor_dpi_scale(mon));
    let baseline = match origin {
        AltitudeOrigin::ScreenTop => return (lo, hi),
        AltitudeOrigin::ScreenBottom => mon.bounds.height() as f32,
        AltitudeOrigin::Surface => monitor_ground_local_y(mon),
    };
    (baseline - hi, baseline - lo)
}

pub(super) fn resolve_follow_intent(
    arena: &GenArena<EntityInstance>,
    intent: MotionIntent,
) -> MotionIntent {
    let MotionIntent::FollowEntity {
        target,
        keep_dist_dip,
    } = intent
    else {
        return intent;
    };
    let Some(t_ent) = arena.get(target) else {
        return MotionIntent::None;
    };
    MotionIntent::MoveToPoint {
        target: t_ent.kin.pos,
        run: true,
        stop_dist_dip: keep_dist_dip,
    }
}

pub(super) fn update_idle_timer(
    dt_sec: f32,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
) {
    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    let speed = ent.kin.vel[0].hypot(ent.kin.vel[1]);
    if speed < 2.5 && ent.brain.active.is_none() {
        ent.brain.idle_sec += dt_sec;
    } else {
        ent.brain.idle_sec = 0.0;
    }
}

pub(super) fn step_static_locomotion(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    stiffness: f32,
    damping: f32,
) {
    let dt = ctx.dt_sec;
    let wind = ctx.climate.wind_vx_dip_s * 0.0006;
    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    ent.kin.vel = [0.0, 0.0];
    if stiffness > 0.01 {
        let accel = wind * stiffness
            - ent.kin.rotation_rad * stiffness
            - ent.kin.spin_rad_s * damping.max(1.0);
        ent.kin.spin_rad_s = (ent.kin.spin_rad_s + accel * dt).clamp(-4.0, 4.0);
        ent.kin.rotation_rad = (ent.kin.rotation_rad + ent.kin.spin_rad_s * dt).clamp(-0.35, 0.35);
    } else {
        ent.kin.spin_rad_s *= (1.0 - 4.0 * dt).max(0.0);
        ent.kin.rotation_rad *= (1.0 - 4.0 * dt).max(0.0);
    }
}

pub(super) fn step_walker_locomotion(
    ctx: &SystemTickCtx<'_>,
    ordered_mons: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    intent: MotionIntent,
    (walk_dip_s, run_dip_s, cross_monitors): (f32, f32, bool),
) {
    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(ent.monitor) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let dt = ctx.dt_sec;
    let (span_min_x, span_max_x) =
        surface_local_x_bounds(ctx, mon, ordered_mons, ent, cross_monitors);
    let traversing = cross_monitors
        && ctx.registry.entity_by_id(ent.def).is_some_and(|def| {
            def.spawn.rare.is_some()
                && matches!(def.spawn.enter, SpawnTransition::OffscreenEdge)
                && matches!(def.spawn.exit, SpawnTransition::OffscreenEdge)
        });
    let tempo = ent.genome.tempo_mul;
    let walk_px_s = walk_dip_s.max(0.0) * tempo * s;
    let run_px_s = run_dip_s.max(walk_dip_s) * tempo * s;

    let vx = compute_horizontal_velocity(
        ent,
        if traversing {
            MotionIntent::WalkForward
        } else {
            intent
        },
        (walk_px_s, run_px_s),
        (span_min_x, span_max_x, 24.0 * s),
        (dt, s),
    );
    ent.kin.vel = [vx, 0.0];
    ent.kin.pos[0] += vx * dt;
    if vx.abs() > 0.5 {
        ent.kin.facing_right = vx >= 0.0;
    }

    if traversing {
        sync_surface_anchor_x(ctx, mon, ent);
        advance_offscreen_pass(ctx, ordered_mons, arena, id, true);
        return;
    }
    if !entering_edge(ctx, mon, ent, 20.0 * s)
        && !matches!(
            intent,
            MotionIntent::MoveToPoint { .. } | MotionIntent::HoldInPlace
        )
    {
        clamp_or_wrap_within_bounds(ent, span_min_x, span_max_x, 20.0 * s, cross_monitors);
    }
    sync_surface_anchor_x(ctx, mon, ent);

    if cross_monitors {
        try_transfer_across_monitor_seam(ordered_mons, arena, id);
    }
}

pub(super) fn ground_step(
    ent: &mut EntityInstance,
    target: [f32; 2],
    stop_px: f32,
    (left, right): (f32, f32),
    max_step: f32,
) -> f32 {
    let [x, y] = ent.kin.pos;
    let dx = target[0] - x;
    if dx != 0.0 {
        ent.kin.facing_right = dx > 0.0;
    }
    let surface_y = match ent.loco {
        LocomotionState::Hopping {
            airborne: true,
            target,
            ..
        } => target[1],
        _ => y,
    };
    let dy = target[1] - surface_y;
    let clearance = (stop_px * stop_px - dy * dy).max(0.0).sqrt();
    let remaining = (dx.abs() - clearance).max(0.0);
    let goal = (x + dx.signum() * remaining).clamp(left, right.max(left));
    let max_step = max_step.max(0.0);
    if x != goal && max_step > 0.0 {
        ent.window_position = None;
    }
    (goal - x).clamp(-max_step, max_step)
}

fn compute_horizontal_velocity(
    ent: &mut EntityInstance,
    intent: MotionIntent,
    (walk_px_s, run_px_s): (f32, f32),
    (min_x, max_x, margin): (f32, f32, f32),
    (dt, scale): (f32, f32),
) -> f32 {
    match intent {
        MotionIntent::WalkForward => {
            if ent.kin.facing_right {
                walk_px_s
            } else {
                -walk_px_s
            }
        }
        MotionIntent::HoldInPlace => 0.0,
        MotionIntent::MoveToPoint {
            target,
            run,
            stop_dist_dip,
        } => {
            let speed = if run { run_px_s } else { walk_px_s };
            ground_step(
                ent,
                target,
                stop_dist_dip * scale,
                (min_x, max_x),
                speed * dt,
            ) / dt
        }
        MotionIntent::FleeFrom { threat_pos, run } => {
            let dir = if ent.kin.pos[0] >= threat_pos[0] {
                1.0
            } else {
                -1.0
            };
            dir * (if run { run_px_s } else { walk_px_s }).max(32.0)
        }
        MotionIntent::None | MotionIntent::FollowEntity { .. } => {
            if walk_px_s <= 0.1 {
                return 0.0;
            }
            let lo = (min_x + margin).min(max_x);
            let hi = (max_x - margin).max(lo);
            let cur_target = match ent.loco {
                LocomotionState::Walking { target_x, .. } if target_x >= lo && target_x <= hi => {
                    target_x
                }
                _ => {
                    let next_tx = ent.rng.range_f32(lo, hi);
                    ent.loco = LocomotionState::Walking {
                        target_x: next_tx,
                        running: false,
                    };
                    next_tx
                }
            };
            let dx = cur_target - ent.kin.pos[0];
            if dx.abs() <= 8.0 {
                let next_tx = ent.rng.range_f32(lo, hi);
                ent.loco = LocomotionState::Walking {
                    target_x: next_tx,
                    running: false,
                };
                (next_tx - ent.kin.pos[0]).signum() * walk_px_s
            } else {
                dx.signum() * walk_px_s
            }
        }
    }
}

pub(super) fn ordered_monitors<'a, 'b>(
    monitors: &[&'a MonitorState],
    buffer: &'b mut [&'a MonitorState; 16],
) -> &'b [&'a MonitorState] {
    let count = monitors.len().min(buffer.len());
    let ordered = &mut buffer[..count];
    ordered.copy_from_slice(&monitors[..count]);
    ordered.sort_unstable_by_key(|m| (m.bounds.left, m.bounds.top, m.id.0));
    ordered
}

pub(crate) fn same_strip(
    ctx: &SystemTickCtx<'_>,
    left: &MonitorState,
    right: &MonitorState,
) -> bool {
    let mut buffer = [left; 16];
    let monitors = ordered_monitors(ctx.active_monitors, &mut buffer);
    let Some(index) = monitors.iter().position(|m| m.id == left.id) else {
        return false;
    };
    let (first, last) = contiguous_strip(monitors, index);
    monitors[first..=last].iter().any(|m| m.id == right.id)
}

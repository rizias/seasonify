use super::*;

pub(super) fn advance_hop(
    ent: &mut EntityInstance,
    intent: MotionIntent,
    span: (f32, f32),
    dt: f32,
    scale: f32,
    flight_sec: f32,
    rest: [f32; 2],
) {
    let LocomotionState::Hopping {
        phase_t,
        start,
        target,
        apex_px,
        ..
    } = ent.loco
    else {
        return;
    };
    let t = (phase_t + dt / flight_sec).min(1.0);
    let x = start[0] + (target[0] - start[0]) * t;
    let dx = x - ent.kin.pos[0];
    let next_x = match intent {
        MotionIntent::HoldInPlace => ent.kin.pos[0],
        MotionIntent::MoveToPoint {
            target,
            stop_dist_dip,
            ..
        } => {
            let step = ground_step(ent, target, stop_dist_dip * scale, span, dx.abs());
            ent.kin.pos[0] + step.clamp(dx.min(0.0), dx.max(0.0))
        }
        _ => x,
    };
    ent.kin.grounded = t >= 1.0;
    ent.kin.vel = if ent.kin.grounded {
        [0.0; 2]
    } else {
        [
            (next_x - ent.kin.pos[0]) / dt,
            4.0 * apex_px * (2.0 * t - 1.0) / flight_sec,
        ]
    };
    ent.kin.pos = [
        next_x,
        start[1] + (target[1] - start[1]) * t - 4.0 * apex_px * t * (1.0 - t),
    ];
    let next_t = if ent.kin.grounded {
        ent.rng.range_f32(rest[0], rest[1]) / ent.genome.tempo_mul.max(0.5)
    } else {
        t
    };
    ent.loco = LocomotionState::Hopping {
        airborne: !ent.kin.grounded,
        phase_t: next_t,
        start,
        target,
        apex_px,
    };
}

pub(super) fn launch_hop(
    ent: &mut EntityInstance,
    intent: MotionIntent,
    (left, right): (f32, f32),
    s: f32,
    hop_distance_dip: f32,
    hop_height_dip: f32,
    cross_monitors: bool,
) {
    let urgent = matches!(intent, MotionIntent::FleeFrom { .. });
    let dir = choose_hop_direction(
        ent,
        intent,
        (left + 28.0 * s, right - 28.0 * s),
        cross_monitors,
    );
    let jitter = ent.rng.range_f32(0.84, 1.16);
    let distance = hop_distance_dip.max(12.0)
        * ent.genome.tempo_mul
        * jitter
        * s
        * if urgent { 1.4 } else { 1.0 };
    let dest_x = if let MotionIntent::MoveToPoint {
        target,
        stop_dist_dip,
        ..
    } = intent
    {
        let dx = ground_step(ent, target, stop_dist_dip * s, (left, right), distance);
        if dx == 0.0 {
            ent.kin.vel = [0.0; 2];
            return;
        }
        ent.kin.pos[0] + dx
    } else {
        let lo = (left + 20.0 * s).min(right);
        (ent.kin.pos[0] + dir * distance).clamp(lo, (right - 20.0 * s).max(lo))
    };
    ent.loco = LocomotionState::Hopping {
        airborne: true,
        phase_t: 0.0,
        start: ent.kin.pos,
        target: [dest_x, ent.kin.pos[1]],
        apex_px: hop_height_dip.max(8.0) * s,
    };
    ent.kin.facing_right = dest_x >= ent.kin.pos[0];
    ent.kin.grounded = false;
}

fn choose_hop_direction(
    ent: &mut EntityInstance,
    intent: MotionIntent,
    (left, right): (f32, f32),
    cross_monitors: bool,
) -> f32 {
    let x = ent.kin.pos[0];
    let rightward = match intent {
        MotionIntent::MoveToPoint { target, .. } => target[0] >= x,
        MotionIntent::FleeFrom { threat_pos, .. } => x >= threat_pos[0],
        _ if x <= left => true,
        _ if x >= right => false,
        _ if !cross_monitors && ent.rng.chance(0.25) => !ent.kin.facing_right,
        _ => ent.kin.facing_right,
    };
    if rightward { 1.0 } else { -1.0 }
}

pub(super) fn step_crawler_locomotion(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    intent: MotionIntent,
    crawl_dip_s: f32,
) {
    let Some(mon_id) = arena.get(id).map(|e| e.monitor) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(mon_id) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let mw = mon.bounds.width().max(64) as f32;
    let dt = ctx.dt_sec;

    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    if let LocomotionState::Crawling {
        burrowed,
        emerge_frac,
        phase_t,
    } = &mut ent.loco
    {
        *phase_t = (*phase_t + dt * ent.genome.tempo_mul) % std::f32::consts::TAU;
        if *burrowed {
            ent.kin.vel = [0.0, 0.0];
            return;
        }
        if *emerge_frac < 1.0 && ent.brain.active.is_none() {
            *emerge_frac = (*emerge_frac + dt * 1.2).min(1.0);
        }
    }

    let spd = crawl_dip_s.max(0.0) * ent.genome.tempo_mul * s;
    let vx = match intent {
        MotionIntent::HoldInPlace => 0.0,
        MotionIntent::MoveToPoint {
            target,
            stop_dist_dip,
            ..
        } => {
            let span = surface_local_x_bounds(ctx, mon, &[], ent, false);
            ground_step(ent, target, stop_dist_dip * s, span, spd * dt) / dt
        }
        MotionIntent::FleeFrom { threat_pos, .. } => {
            (if ent.kin.pos[0] >= threat_pos[0] {
                1.0
            } else {
                -1.0
            }) * spd
                * 1.4
        }
        _ => (if ent.kin.facing_right { 1.0 } else { -1.0 }) * spd,
    };

    ent.kin.vel = [vx, 0.0];
    ent.kin.pos[0] += vx * dt;
    if vx.abs() > 0.2 {
        ent.kin.facing_right = vx >= 0.0;
    }
    if !entering_edge(ctx, mon, ent, 20.0 * s)
        && !matches!(
            intent,
            MotionIntent::MoveToPoint { .. } | MotionIntent::HoldInPlace
        )
    {
        clamp_or_wrap_within_bounds(ent, 0.0, mw, 20.0 * s, false);
    }
    sync_surface_anchor_x(ctx, mon, ent);
}

fn advance_perching_flight(ent: &mut EntityInstance, wind_px_s: f32, dt: f32) -> bool {
    let LocomotionState::PerchingFlight {
        mut t,
        duration_sec,
        p0,
        p1,
        p2,
        p3,
    } = ent.loco
    else {
        return false;
    };
    t += dt / duration_sec.max(0.15);
    if t >= 1.0 {
        ent.kin.pos = p3;
        ent.kin.vel = [0.0, 0.0];
        ent.loco = LocomotionState::Static;
        return true;
    }
    let prev = ent.kin.pos;
    let mut next = eval_cubic_bezier(p0, p1, p2, p3, t);
    next[0] += wind_px_s * dt * (1.0 - t);
    ent.kin.vel = [
        (next[0] - prev[0]) / dt.max(1e-3),
        (next[1] - prev[1]) / dt.max(1e-3),
    ];
    if ent.kin.vel[0].abs() > 1.0 {
        ent.kin.facing_right = ent.kin.vel[0] >= 0.0;
    }
    ent.kin.pos = next;
    ent.kin.grounded = false;
    ent.loco = LocomotionState::PerchingFlight {
        t,
        duration_sec,
        p0,
        p1,
        p2,
        p3,
    };
    true
}

fn apply_percher_intent(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ent: &mut EntityInstance,
    intent: MotionIntent,
    (hop_dip_s, flight_px_s, s): (f32, f32, f32),
) {
    match intent {
        MotionIntent::MoveToPoint {
            target,
            stop_dist_dip,
            ..
        } => {
            let dist = (target[0] - ent.kin.pos[0]).hypot(target[1] - ent.kin.pos[1]);
            if dist <= stop_dist_dip.max(4.0) * s {
                ent.kin.vel = [0.0, 0.0];
            } else if dist > 64.0 * s || (target[1] - ent.kin.pos[1]).abs() > 18.0 * s {
                launch_bezier_flight(ent, target, flight_px_s, s);
            } else {
                let dir = (target[0] - ent.kin.pos[0]).signum();
                let v = dir * hop_dip_s.max(24.0) * ent.genome.tempo_mul * s;
                ent.kin.vel = [v, 0.0];
                ent.kin.pos[0] += v * ctx.dt_sec;
                ent.kin.facing_right = dir >= 0.0;
                sync_surface_anchor_x(ctx, mon, ent);
            }
        }
        MotionIntent::FleeFrom { threat_pos, .. } => {
            let mw = mon.bounds.width().max(120) as f32;
            let dir = if ent.kin.pos[0] >= threat_pos[0] {
                1.0
            } else {
                -1.0
            };
            let dst = [
                (ent.kin.pos[0] + dir * 180.0 * s).clamp(24.0 * s, (mw - 24.0 * s).max(24.0 * s)),
                (ent.kin.pos[1] - 90.0 * s).max(24.0 * s),
            ];
            launch_bezier_flight(ent, dst, flight_px_s, s);
        }
        _ => {
            ent.kin.vel = [0.0, 0.0];
        }
    }
}

pub(super) fn step_percher_locomotion(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    intent: MotionIntent,
    (hop_dip_s, flight_dip_s, wind_factor): (f32, f32, f32),
) {
    let Some(ent) = arena.get_mut(id) else { return };
    let Some(mon) = ctx.find_monitor(ent.monitor) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let wind_px_s = ctx.climate.wind_vx_dip_s * wind_factor * s;
    let flight_px_s = flight_dip_s.max(60.0) * ent.genome.tempo_mul * s;
    if matches!(ent.loco, LocomotionState::FreeFlying { .. }) {
        ent.loco = LocomotionState::Static;
    }
    if advance_perching_flight(ent, wind_px_s, ctx.dt_sec) {
        return;
    }
    apply_percher_intent(ctx, mon, ent, intent, (hop_dip_s, flight_px_s, s));
}

fn launch_bezier_flight(ent: &mut EntityInstance, dst: [f32; 2], speed_px_s: f32, dpi_scale: f32) {
    let p0 = ent.kin.pos;
    let dist = (dst[0] - p0[0]).hypot(dst[1] - p0[1]).max(16.0);
    let dur = (dist / speed_px_s.max(40.0)).clamp(0.22, 3.0);
    let lift = (dist * 0.28).clamp(24.0 * dpi_scale, 110.0 * dpi_scale);
    let p1 = [p0[0] + (dst[0] - p0[0]) * 0.28, p0[1].min(dst[1]) - lift];
    let p2 = [
        p0[0] + (dst[0] - p0[0]) * 0.72,
        p0[1].min(dst[1]) - lift * 0.75,
    ];
    ent.anchor = Anchor::Free;
    ent.kin.grounded = false;
    ent.kin.facing_right = dst[0] >= p0[0];
    ent.loco = LocomotionState::PerchingFlight {
        t: 0.0,
        duration_sec: dur,
        p0,
        p1,
        p2,
        p3: dst,
    };
}

fn eval_cubic_bezier(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let w0 = u * u * u;
    let w1 = 3.0 * u * u * t;
    let w2 = 3.0 * u * t * t;
    let w3 = t * t * t;
    [
        w0 * p0[0] + w1 * p1[0] + w2 * p2[0] + w3 * p3[0],
        w0 * p0[1] + w1 * p1[1] + w2 * p2[1] + w3 * p3[1],
    ]
}

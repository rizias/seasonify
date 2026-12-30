use super::*;

pub(super) fn nearest_on_hovered_span(
    arena: &GenArena<EntityInstance>,
    ctx: &PerchContext<'_>,
    perches: &[PerchSpan],
) -> Option<usize> {
    let cursor = ctx.cursor?;
    let hovered = hovered_span(cursor, perches)?;
    let cx = cursor.pos.x as f32;
    arena
        .iter()
        .filter_map(|(_, ent)| {
            let LocomotionState::Perching(motion) = ent.loco else {
                return None;
            };
            Some((ent, motion))
        })
        .enumerate()
        .filter(|(_, (_, m))| m.delivery.is_none())
        .map(|(index, (ent, m))| {
            let pos = world_position(ctx, ent.monitor, ent.kin.pos);
            let landed_here = m.flight.is_none()
                && m.window_id == hovered.window_id
                && pos.x >= hovered.span_start - 12.0
                && pos.x <= hovered.span_end + 12.0;
            (index, !landed_here, (pos.x - cx).hypot(pos.y - hovered.y))
        })
        .min_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)))
        .map(|(index, _, _)| index)
}

pub(super) fn approach_hovered_span(
    actor: &mut MovingPercher,
    index: usize,
    state: &mut PerchStep<'_>,
) {
    if actor.locked_in_place || state.nearest_cursor != Some(index) || actor.delivery.is_some() {
        return;
    }
    let Some(c) = state.ctx.cursor else { return };
    let Some(span) = hovered_span(c, state.perches) else {
        return;
    };
    if window_motion_speed_dip_s(state.ctx, span.window_id).1 {
        return;
    }
    let target_x = clamp_in_perch(&span, c.pos.x as f32 - 36.0);
    if actor.window_id == span.window_id
        && actor
            .flight
            .is_none_or(|f| (f.target.x - target_x).abs() < 70.0)
    {
        return;
    }
    let target = WorldPointPx {
        x: target_x,
        y: span.y,
    };
    actor.flight = Some(match actor.flight {
        Some(_) => actor.retarget(target),
        None => actor.takeoff_arc(actor.world_pos, target, 70.0, 0.4),
    });
    actor.window_id = span.window_id;
    actor.offset_x = target_x - span.win_left;
    actor.state = PerchActivity::Flying;
}

pub(super) fn host_dpi_at_perch(monitors: &[&MonitorState], x: f32, y: f32) -> f32 {
    monitors
        .iter()
        .find(|m| {
            x >= m.bounds.left as f32
                && x < m.bounds.right as f32
                && y >= m.bounds.top as f32
                && y <= m.bounds.bottom as f32
        })
        .map_or(1.0, |m| (m.dpi.x as f32 / 96.0).clamp(0.5, 4.0))
}

pub(super) struct HopCadence {
    pub(super) tol: f32,
    pub(super) phase_rate: f32,
    pub(super) hop_speed: f32,
    pub(super) host_dpi: f32,
}

pub(super) fn advance_hop(
    actor: &mut MovingPercher,
    hop_state: PerchActivity,
    cadence: &HopCadence,
    host_perch: PerchSpan,
    curr_x: &mut f32,
    goal_x: f32,
    dt: f32,
) -> bool {
    let &HopCadence {
        tol,
        phase_rate,
        hop_speed,
        host_dpi,
    } = cadence;
    let delta = goal_x - *curr_x;
    if !actor.anim_phase.is_finite() {
        actor.anim_phase = 0.0;
    }
    if actor.ground_gait == PercherGroundGait::Walk {
        if delta.abs() <= tol {
            return false;
        }
        actor.facing_right = delta >= 0.0;
        if actor.state != hop_state {
            actor.anim_phase = 0.0;
            actor.state = hop_state;
        }
        let min_walk = 16.0 * host_dpi;
        let max_walk = 28.0 * host_dpi;
        let walk_speed = (hop_speed * 0.56).clamp(min_walk, max_walk);
        let step_px = (walk_speed * dt).min(delta.abs());
        *curr_x += delta.signum() * step_px;
        actor.offset_x = *curr_x - host_perch.win_left;
        let stride_px = (34.0 * host_dpi).max(16.0);
        actor.anim_phase += (step_px / stride_px) * std::f32::consts::TAU;
        return true;
    }
    let u_now = (actor.anim_phase.rem_euclid(std::f32::consts::TAU)) / std::f32::consts::TAU;
    let finishing_hop = actor.state == hop_state && (0.16..0.74).contains(&u_now);
    if delta.abs() <= tol && !finishing_hop {
        return false;
    }
    if delta.abs() > tol {
        actor.facing_right = delta >= 0.0;
    }
    if actor.state != hop_state {
        actor.anim_phase = 0.0;
        actor.state = hop_state;
    }
    actor.anim_phase += dt * phase_rate;
    let u = (actor.anim_phase.rem_euclid(std::f32::consts::TAU)) / std::f32::consts::TAU;
    if (0.16..=0.68).contains(&u) {
        let p = (u - 0.16) / 0.52;
        let impulse = (p * std::f32::consts::PI).sin();
        *curr_x += delta.signum() * (hop_speed * impulse * dt).min(delta.abs());
        actor.offset_x = *curr_x - host_perch.win_left;
    }
    true
}

pub(super) fn window_motion_speed_dip_s(
    ctx: &PerchContext<'_>,
    window_id: WindowInstanceId,
) -> (f32, bool, bool) {
    if window_id.token == 0 {
        return (0.0, false, false);
    }
    let Some(sample) = ctx.topology.window_motion(window_id) else {
        return (0.0, false, false);
    };
    let dpi = ctx
        .monitors
        .iter()
        .find(|m| {
            sample.rect.left < m.bounds.right
                && sample.rect.right > m.bounds.left
                && sample.rect.top < m.bounds.bottom
                && sample.rect.bottom > m.bounds.top
        })
        .map_or(1.0, |m| (m.dpi.x as f32 / 96.0).max(0.5));
    let speed = sample.vel_px_s[0].hypot(sample.vel_px_s[1]) / dpi;
    let moving = sample.dragged || sample.shaken || speed > 120.0;
    let disturbed = sample.shaken || sample.impulse_dip_s > 680.0 || speed > 520.0;
    (speed, moving, disturbed)
}

pub(super) fn pick_calm_perch(
    avoid: WindowInstanceId,
    index: usize,
    state: &PerchStep<'_>,
) -> Option<PerchSpan> {
    let mut calm_iter =
        state.perches.iter().copied().filter(|p| {
            p.window_id != avoid && !window_motion_speed_dip_s(state.ctx, p.window_id).1
        });
    let count = calm_iter.clone().count();
    if count > 0 {
        return calm_iter.nth(index % count);
    }
    state.perches.iter().copied().find(|p| p.window_id != avoid)
}

fn retarget_to_perch(
    actor: &mut MovingPercher,
    dest: PerchSpan,
    index: usize,
    state: &PerchStep<'_>,
) -> FlightArc {
    let spread = SPAWN_FRACS[index % SPAWN_FRACS.len()];
    let desired = dest.span_start + (dest.span_end - dest.span_start) * spread;
    let spaced_x = pick_spaced_perch_x(&dest, desired, index, state);
    let target = WorldPointPx {
        x: spaced_x,
        y: dest.y,
    };
    actor.window_id = dest.window_id;
    actor.offset_x = spaced_x - dest.win_left;
    actor.retarget(target)
}

pub(super) fn reconcile_flight_destination(
    actor: &mut MovingPercher,
    mut flight: FlightArc,
    index: usize,
    state: &mut PerchStep<'_>,
) -> FlightArc {
    let resolved_dest = resolve_perch_span(state.perches, actor.window_id, actor.offset_x);
    if let Some(dest) = resolved_dest {
        let (_, dest_moving, _) = window_motion_speed_dip_s(state.ctx, dest.window_id);
        if !dest_moving {
            let updated_x = clamp_in_perch(&dest, dest.win_left + actor.offset_x);
            let updated_target = WorldPointPx {
                x: updated_x,
                y: dest.y,
            };
            let target_shift =
                (updated_target.x - flight.target.x).hypot(updated_target.y - flight.target.y);
            if target_shift > 200.0 {
                actor.window_id = dest.window_id;
                actor.offset_x = updated_x - dest.win_left;
                flight = actor.retarget(updated_target);
            }
        }
    } else {
        actor.delivery = None;
        let fb_perch = pick_calm_perch(actor.window_id, index, state)
            .unwrap_or(state.perches[index % state.perches.len()]);
        flight = retarget_to_perch(actor, fb_perch, index, state);
    }
    flight
}

pub(super) fn find_calm_landing_at(
    target: WorldPointPx,
    state: &PerchStep<'_>,
) -> Option<PerchSpan> {
    state.perches.iter().copied().find(|p| {
        !window_motion_speed_dip_s(state.ctx, p.window_id).1
            && (p.y - target.y).abs() <= 14.0
            && target.x >= p.span_start - 12.0
            && target.x <= p.span_end + 12.0
    })
}

pub(super) fn launch_go_around(
    actor: &mut MovingPercher,
    index: usize,
    state: &PerchStep<'_>,
) -> FlightArc {
    actor.delivery = None;
    let calm_dest = pick_calm_perch(actor.window_id, index, state)
        .or_else(|| {
            state
                .perches
                .iter()
                .copied()
                .find(|p| !window_motion_speed_dip_s(state.ctx, p.window_id).1)
        })
        .unwrap_or(state.default_perch);
    let spread = SPAWN_FRACS[index % SPAWN_FRACS.len()];
    let desired = calm_dest.span_start + (calm_dest.span_end - calm_dest.span_start) * spread;
    let spaced_x = pick_spaced_perch_x(&calm_dest, desired, index, state);
    let target = WorldPointPx {
        x: spaced_x,
        y: calm_dest.y,
    };
    actor.window_id = calm_dest.window_id;
    actor.offset_x = spaced_x - calm_dest.win_left;
    let vx = if actor.velocity[0].abs() > 35.0 {
        actor.velocity[0]
    } else if actor.facing_right {
        actor.flight_speed * 0.75
    } else {
        -actor.flight_speed * 0.75
    };
    let swoop_vel = [vx, actor.velocity[1].min(-85.0)];
    FlightArc::retarget(actor.world_pos, swoop_vel, target, actor.flight_speed)
}

pub(super) fn clamp_to_desktop(
    monitors: &[&MonitorState],
    bez_pos: WorldPointPx,
    blizzard_wind_vx: f32,
    t: f32,
) -> WorldPointPx {
    let wind_push = if blizzard_wind_vx.abs() > 1.0 {
        blizzard_wind_vx * 0.28 * (t * std::f32::consts::PI).sin()
    } else {
        0.0
    };
    let raw_x = bez_pos.x + wind_push;
    let (desk_min_x, desk_max_x) = if monitors.is_empty() {
        (0.0, 1920.0)
    } else {
        (
            monitors
                .iter()
                .map(|m| m.bounds.left as f32)
                .fold(f32::INFINITY, f32::min),
            monitors
                .iter()
                .map(|m| m.bounds.right as f32)
                .fold(f32::NEG_INFINITY, f32::max),
        )
    };
    let x = raw_x.clamp(
        desk_min_x + 12.0,
        (desk_max_x - 12.0).max(desk_min_x + 12.0),
    );
    let host_mon_y = monitors
        .iter()
        .copied()
        .find(|m| x >= m.bounds.left as f32 && x <= m.bounds.right as f32)
        .or_else(|| monitors.first().copied());
    let y = if let Some(hm) = host_mon_y {
        let min_y = hm.bounds.top as f32 + 10.0;
        let max_y = (hm.bounds.bottom as f32 - 10.0).max(min_y);
        bez_pos.y.clamp(min_y, max_y)
    } else {
        bez_pos.y
    };
    WorldPointPx { x, y }
}

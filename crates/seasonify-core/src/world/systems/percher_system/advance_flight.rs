use super::*;

pub(super) fn advance_flight(
    actor: &mut MovingPercher,
    index: usize,
    idle_roll: f32,
    state: &mut PerchStep<'_>,
) -> bool {
    let Some(raw_flight) = actor.flight.take() else {
        return false;
    };
    let mut flight = reconcile_flight_destination(actor, raw_flight, index, state);
    let dt = state.ctx.dt;
    flight.progress += dt / flight.duration_sec.max(0.25);
    actor.state = PerchActivity::Flying;
    actor.advance_wingbeat_phase(flight.progress, flight.duration_sec, dt);

    if flight.progress >= 1.0 {
        let Some(landing_perch) = find_calm_landing_at(flight.target, state) else {
            actor.flight = Some(launch_go_around(actor, index, state));
            return true;
        };
        let landed_x = pick_spaced_perch_x(&landing_perch, flight.target.x, index, state);
        if flight.duration_sec > 0.35 && (landed_x - flight.target.x).abs() > 12.0 {
            if let Some(slot) = actor.delivery.take()
                && (landed_x - flight.target.x).abs() <= 64.0
            {
                state.delivered_slot = Some((slot.assembly, slot.slot));
            }
            let start = WorldPointPx {
                x: clamp_in_perch(&landing_perch, flight.target.x),
                y: landing_perch.y,
            };
            let target = WorldPointPx {
                x: landed_x,
                y: landing_perch.y,
            };
            let shift = (target.x - start.x).abs();
            actor.world_pos = start;
            actor.offset_x = landed_x - landing_perch.win_left;
            actor.flight =
                Some(actor.takeoff_arc(start, target, (shift * 0.28).clamp(16.0, 64.0), 0.28));
            return true;
        }
        actor.window_id = landing_perch.window_id;
        actor.offset_x = landed_x - landing_perch.win_left;
        actor.world_pos = WorldPointPx {
            x: landed_x,
            y: landing_perch.y,
        };
        if let Some(slot) = actor.delivery.take()
            && (landed_x - flight.target.x).abs() <= 48.0
        {
            state.delivered_slot = Some((slot.assembly, slot.slot));
        }
        actor.state = PerchActivity::Perched;
        actor.stroll_target_x = None;
        actor.idle_timer = idle_roll;
        actor.anim_phase = 0.0;
    } else {
        let t = flight.progress.clamp(0.0, 1.0);
        let (bez_pos, vx, vy) = flight.eval(t);
        let prev_x = actor.world_pos.x;
        let next_pos = clamp_to_desktop(
            state.ctx.monitors,
            bez_pos,
            state.ctx.blizzard_wind_vx * actor.wind_factor,
            t,
        );
        let actual_vx = (next_pos.x - prev_x) / dt.max(1e-3);
        actor.velocity = [vx, vy];
        if actual_vx.abs() > 4.0 {
            actor.facing_right = actual_vx >= 0.0;
        } else if vx.abs() > 4.0 {
            actor.facing_right = vx >= 0.0;
        }
        actor.world_pos = next_pos;
        actor.flight = Some(flight);
    }
    true
}

pub(super) fn follow_support(
    actor: &mut MovingPercher,
    index: usize,
    state: &mut PerchStep<'_>,
) -> Option<(PerchSpan, f32)> {
    let found = state
        .perches
        .iter()
        .find(|p| {
            p.window_id == actor.window_id
                && (p.win_left + actor.offset_x) >= p.span_start - 12.0
                && (p.win_left + actor.offset_x) <= p.span_end + 12.0
        })
        .or_else(|| {
            state
                .perches
                .iter()
                .find(|p| p.window_id == actor.window_id)
        })
        .copied();

    let host_perch = if let Some(p) = found {
        p
    } else {
        actor.delivery = None;
        let spread = SPAWN_FRACS[index % SPAWN_FRACS.len()];
        let fallback = state.perches[index % state.perches.len()];
        let desired_fx = fallback.span_start + (fallback.span_end - fallback.span_start) * spread;
        let fx = pick_spaced_perch_x(&fallback, desired_fx, index, state);

        let target = WorldPointPx {
            x: fx,
            y: fallback.y,
        };
        let dist = (target.x - actor.world_pos.x).hypot(target.y - actor.world_pos.y);
        if dist > 4.0 {
            actor.window_id = fallback.window_id;
            actor.offset_x = fx - fallback.win_left;
            actor.flight = Some(actor.takeoff_arc(
                actor.world_pos,
                target,
                (dist * 0.22).clamp(24.0, 130.0),
                0.4,
            ));
            actor.state = PerchActivity::Flying;
            return None;
        }
        actor.window_id = fallback.window_id;
        actor.offset_x = fx - fallback.win_left;
        fallback
    };

    let curr_x = clamp_in_perch(&host_perch, host_perch.win_left + actor.offset_x);
    actor.offset_x = curr_x - host_perch.win_left;

    if startle_from_disturbed_window(actor, host_perch, curr_x, index, state) {
        return None;
    }

    Some((host_perch, curr_x))
}

fn startle_from_disturbed_window(
    actor: &mut MovingPercher,
    host_perch: PerchSpan,
    curr_x: f32,
    index: usize,
    state: &mut PerchStep<'_>,
) -> bool {
    let (_, _, disturbed) = window_motion_speed_dip_s(state.ctx, host_perch.window_id);
    if !disturbed || actor.state == PerchActivity::Sleeping {
        return false;
    }
    actor.delivery = None;
    actor.stroll_target_x = None;
    let start = WorldPointPx {
        x: actor.world_pos.x,
        y: actor.world_pos.y,
    };
    let (dest_window, dest_offset, target, apex) =
        if let Some(calm) = pick_calm_perch(host_perch.window_id, index, state) {
            let spread = SPAWN_FRACS[index % SPAWN_FRACS.len()];
            let desired = calm.span_start + (calm.span_end - calm.span_start) * spread;
            let fx = pick_spaced_perch_x(&calm, desired, index, state);
            let target = WorldPointPx { x: fx, y: calm.y };
            let dist = (target.x - start.x).hypot(target.y - start.y);
            (
                calm.window_id,
                fx - calm.win_left,
                target,
                (dist * 0.22).clamp(36.0, 95.0),
            )
        } else {
            let dir = if index.is_multiple_of(2) { -1.0 } else { 1.0 };
            let desired = curr_x + dir * 110.0;
            let fx = pick_spaced_perch_x(&host_perch, desired, index, state);
            let target = WorldPointPx {
                x: fx,
                y: host_perch.y,
            };
            (host_perch.window_id, fx - host_perch.win_left, target, 72.0)
        };
    actor.window_id = dest_window;
    actor.offset_x = dest_offset;
    actor.flight = Some(actor.takeoff_arc(start, target, apex, 0.55));
    actor.state = PerchActivity::Flying;
    actor.anim_phase = 0.0;
    true
}

pub(super) fn try_evade_ground_hazard(
    actor: &mut MovingPercher,
    index: usize,
    host_perch: PerchSpan,
    curr_x: f32,
    stroll_roll: f32,
    hazard: Option<(WorldPointPx, f32)>,
    state: &mut PerchStep<'_>,
) -> bool {
    let Some((contact, pdpi)) = hazard else {
        return false;
    };
    let tb_y = contact.y;
    let blade_x = contact.x;
    let near_ground = (host_perch.y - tb_y).abs() <= 26.0 * pdpi;
    let truck_approaching = curr_x >= blade_x - 36.0 * pdpi && curr_x <= blade_x + 150.0 * pdpi;
    if !(near_ground && truck_approaching) {
        return false;
    }

    actor.delivery = None;
    let safe_win = state
        .perches
        .iter()
        .find(|p| (p.y - tb_y).abs() > 40.0 * pdpi);
    let (dest_win, dest_win_left, dest_x, dest_y) = if let Some(sw) = safe_win {
        let desired = sw.span_start + (sw.span_end - sw.span_start) * stroll_roll;
        let tx = pick_spaced_perch_x(sw, desired, index, state);
        (sw.window_id, sw.win_left, tx, sw.y)
    } else {
        let behind = blade_x - 175.0 * pdpi;
        let ahead = blade_x + 260.0 * pdpi;
        let desired = if behind >= host_perch.span_start + 24.0 * pdpi {
            behind
        } else {
            ahead
        };
        let tx = pick_spaced_perch_x(&host_perch, desired, index, state);
        (host_perch.window_id, host_perch.win_left, tx, host_perch.y)
    };

    let start = WorldPointPx {
        x: curr_x,
        y: host_perch.y,
    };
    let target = WorldPointPx {
        x: dest_x,
        y: dest_y,
    };
    let dist = (target.x - start.x).hypot(target.y - start.y);
    actor.window_id = dest_win;
    actor.offset_x = dest_x - dest_win_left;
    actor.flight = Some(actor.takeoff_arc(start, target, (dist * 0.22).clamp(36.0, 125.0), 0.55));
    actor.stroll_target_x = None;
    actor.state = PerchActivity::Flying;
    actor.anim_phase = 0.0;
    actor.world_pos = start;
    true
}

fn cursor_stand_x(
    actor: &MovingPercher,
    index: usize,
    host_perch: &PerchSpan,
    curr_x: f32,
    cx: f32,
    host_dpi: f32,
    state: &PerchStep<'_>,
) -> f32 {
    if actor.ground_gait == PercherGroundGait::Walk {
        let gap = 26.0 * host_dpi;
        return if curr_x <= cx { cx - gap } else { cx + gap };
    }
    let dist_x = (cx - curr_x).abs();
    if state.nearest_cursor == Some(index) {
        let reach = if actor.state == PerchActivity::Pecking {
            28.0 * host_dpi
        } else {
            22.0 * host_dpi
        };
        if dist_x <= reach {
            return curr_x;
        }
        let gap = 16.0 * host_dpi;
        return if curr_x <= cx { cx - gap } else { cx + gap };
    }
    if (26.0 * host_dpi..=54.0 * host_dpi).contains(&dist_x) {
        return curr_x;
    }
    let side = if curr_x <= cx {
        cx - 36.0 * host_dpi
    } else {
        cx + 36.0 * host_dpi
    };
    pick_spaced_perch_x(host_perch, side, index, state)
}

pub(super) fn follow_cursor(
    actor: &mut MovingPercher,
    index: usize,
    host_perch: PerchSpan,
    mut curr_x: f32,
    state: &mut PerchStep<'_>,
) -> bool {
    let Some(c) = state.ctx.cursor else {
        return false;
    };
    let cx = c.pos.x as f32;
    let cy = c.pos.y as f32;
    let host_dpi = host_dpi_at_perch(state.ctx.monitors, curr_x, host_perch.y);
    let is_walker = actor.ground_gait == PercherGroundGait::Walk;
    let above_reach = if is_walker { 68.0 * host_dpi } else { 28.0 };
    let on_top_bar = cx >= host_perch.span_start
        && cx <= host_perch.span_end
        && cy >= host_perch.y - above_reach
        && cy <= host_perch.y + 28.0;
    let approaches = state.nearest_cursor == Some(index)
        || (state.needed_delivery.is_none() && (cx - curr_x).abs() < 120.0 * host_dpi);
    if !(on_top_bar && approaches) {
        return false;
    }

    if actor.delivery.take().is_some() {
        state.assigned_delivery = false;
    }
    actor.stroll_target_x = None;
    let desired_c = cursor_stand_x(actor, index, &host_perch, curr_x, cx, host_dpi, state);
    let target_x = clamp_in_perch(&host_perch, desired_c);
    let dt = state.ctx.dt;
    let approach_rate = if is_walker {
        1.15
    } else {
        (1.0 + (cx - curr_x).abs() / (300.0 * host_dpi)).min(2.5)
    };
    let hopping = advance_hop(
        actor,
        PerchActivity::HoppingToCursor,
        &HopCadence {
            tol: 4.0 * host_dpi,
            phase_rate: 20.0,
            hop_speed: actor.hop_speed * 1.2 * host_dpi * approach_rate,
            host_dpi,
        },
        host_perch,
        &mut curr_x,
        target_x,
        dt,
    );
    if !hopping {
        let look_dx = cx - curr_x;
        if look_dx.abs() > 2.0 {
            actor.facing_right = look_dx >= 0.0;
        }
        if actor.state != PerchActivity::Pecking {
            actor.anim_phase = 0.0;
        }
        actor.state = PerchActivity::Pecking;
        let interact_rate = if is_walker { 2.6 } else { 7.8 };
        actor.anim_phase += dt * interact_rate;
    }

    actor.world_pos = WorldPointPx {
        x: curr_x,
        y: host_perch.y,
    };
    true
}

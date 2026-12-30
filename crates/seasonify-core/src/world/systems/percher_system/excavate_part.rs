use super::*;

fn record_dig_puff(
    actor: &MovingPercher,
    host_perch: PerchSpan,
    dig_pos: WorldPointPx,
    state: &mut PerchStep<'_>,
) {
    let dig_mon_id = state
        .ctx
        .monitors
        .iter()
        .find(|m| {
            dig_pos.x >= m.bounds.left as f32
                && dig_pos.x < m.bounds.right as f32
                && dig_pos.y >= m.bounds.top as f32
                && dig_pos.y <= m.bounds.bottom as f32 + 16.0
        })
        .map_or(state.ctx.monitors[0].id, |m| m.id);
    state.dig_puff = Some((
        dig_mon_id,
        host_perch.window_id,
        dig_pos,
        if actor.facing_right { 1.0 } else { -1.0 },
    ));
}

fn finish_excavation(
    actor: &mut MovingPercher,
    dig_pos: WorldPointPx,
    job: Delivery,
    state: &PerchStep<'_>,
) {
    actor.delivery = None;
    if let Some(DeliveryRequest {
        host: cur_asm,
        window: sm_win,
        pos: WorldPointPx { x: sm_x, y: sm_y },
        slot: cur_slot,
        ..
    }) = state.needed_delivery
        && cur_asm == job.assembly
        && cur_slot == job.slot
        && let Some(dest) = state
            .ctx
            .windows
            .iter()
            .find(|w| w.id == sm_win)
            .and_then(|w| {
                resolve_perch_span(
                    state.perches,
                    sm_win,
                    sm_x - w.geometry.visible_frame.left as f32,
                )
            })
    {
        let side_off = 14.0;
        let dest_x = clamp_in_perch(&dest, sm_x + side_off);
        let target = WorldPointPx { x: dest_x, y: sm_y };
        let dist = (target.x - dig_pos.x).hypot(target.y - dig_pos.y);
        actor.delivery = Some(Delivery {
            dig_sec: 0.0,
            ..job
        });
        actor.window_id = sm_win;
        actor.offset_x = dest_x - dest.win_left;
        actor.flight =
            Some(actor.takeoff_arc(dig_pos, target, (dist * 0.25).clamp(48.0, 140.0), 0.55));
        actor.state = PerchActivity::Flying;
    } else {
        actor.state = PerchActivity::Perched;
    }
    actor.anim_phase = 0.0;
}

pub(super) fn excavate_part(
    actor: &mut MovingPercher,
    host_perch: PerchSpan,
    curr_x: f32,
    state: &mut PerchStep<'_>,
) -> bool {
    let Some(mut job) = actor.delivery.filter(|job| job.dig_sec > 0.0) else {
        return false;
    };
    let dt = state.ctx.dt;
    job.dig_sec -= dt;
    actor.state = PerchActivity::Digging;
    let prev_strike = actor.anim_phase.sin().abs();
    actor.anim_phase += dt * 15.0;
    let curr_strike = actor.anim_phase.sin().abs();
    actor.stroll_target_x = None;
    let dig_pos = WorldPointPx {
        x: curr_x,
        y: host_perch.y,
    };
    if prev_strike < 0.85 && curr_strike >= 0.85 {
        record_dig_puff(actor, host_perch, dig_pos, state);
    }
    if job.dig_sec <= 0.0 {
        finish_excavation(actor, dig_pos, job, state);
    } else {
        actor.delivery = Some(job);
    }
    actor.world_pos = dig_pos;
    true
}

pub(super) fn start_excavation(
    actor: &mut MovingPercher,
    host_perch: PerchSpan,
    curr_x: f32,
    state: &mut PerchStep<'_>,
) -> bool {
    if actor.can_deliver
        && !state.assigned_delivery
        && let Some(DeliveryRequest {
            host: asm_id,
            window: sm_win,
            slot,
            blueprint,
            ..
        }) = state.needed_delivery
        && state.perches.iter().any(|p| p.window_id == sm_win)
    {
        state.assigned_delivery = true;
        actor.delivery = Some(Delivery {
            assembly: asm_id,
            blueprint,
            slot,
            dig_sec: 0.85,
        });
        actor.stroll_target_x = None;
        actor.state = PerchActivity::Digging;
        actor.anim_phase = 0.0;

        actor.world_pos = WorldPointPx {
            x: curr_x,
            y: host_perch.y,
        };
        return true;
    }
    false
}

pub(super) fn follow_foreground(
    actor: &mut MovingPercher,
    index: usize,
    host_perch: PerchSpan,
    curr_x: f32,
    stroll_roll: f32,
    pending_fg_target: &mut Option<WindowInstanceId>,
    state: &mut PerchStep<'_>,
) -> bool {
    if index != 0 {
        return false;
    }
    let Some(fg_id) = *pending_fg_target else {
        return false;
    };
    if fg_id == host_perch.window_id {
        *pending_fg_target = None;
        return false;
    }
    let Some(dest) = state.perches.iter().find(|p| p.window_id == fg_id) else {
        return false;
    };
    if window_motion_speed_dip_s(state.ctx, dest.window_id).1 {
        return false;
    }
    *pending_fg_target = None;
    let dest_span_w = dest.span_end - dest.span_start;
    let dest_x = pick_spaced_perch_x(
        dest,
        dest.span_start + dest_span_w * stroll_roll,
        index,
        state,
    );

    let target = WorldPointPx {
        x: dest_x,
        y: dest.y,
    };
    let start = WorldPointPx {
        x: curr_x,
        y: host_perch.y,
    };
    let dist = (target.x - start.x).hypot(target.y - start.y);
    if dist <= 4.0 {
        return false;
    }
    actor.window_id = dest.window_id;
    actor.offset_x = dest_x - dest.win_left;
    actor.flight = Some(actor.takeoff_arc(start, target, (dist * 0.24).clamp(24.0, 145.0), 0.45));
    actor.stroll_target_x = None;
    actor.state = PerchActivity::Flying;
    actor.anim_phase = 0.0;
    actor.world_pos = start;
    true
}

pub(super) fn maintain_spacing(
    actor: &mut MovingPercher,
    index: usize,
    host_perch: PerchSpan,
    curr_x: f32,
    state: &PerchStep<'_>,
) {
    let span_w_curr = host_perch.span_end - host_perch.span_start;
    if actor.stroll_target_x.is_some() || span_w_curr <= 85.0 {
        return;
    }
    let neighbors = state.landed_neighbors(host_perch.window_id, index).count() + 1;
    let avg_slot = (span_w_curr - 36.0).max(8.0) / neighbors as f32;
    if avg_slot < 14.0 {
        return;
    }
    let eff_gap = 28.0_f32.min(avg_slot * 0.78).max(10.0);
    let crowded = state
        .landed_neighbors(host_perch.window_id, index)
        .any(|(i, sx)| i < index && (sx - curr_x).abs() < eff_gap);
    if crowded {
        let spaced_x = pick_spaced_perch_x(&host_perch, curr_x + 48.0, index, state);
        if (spaced_x - curr_x).abs() > 8.0 {
            actor.stroll_target_x = Some(spaced_x - host_perch.win_left);
            actor.anim_phase = 0.0;
        }
    }
}

fn start_idle_wander(
    actor: &mut MovingPercher,
    index: usize,
    host_perch: PerchSpan,
    curr_x: f32,
    roll: MovementRoll,
    state: &PerchStep<'_>,
) {
    let (start_flight_roll, stroll_roll, _, target_perch_idx_roll) = roll;
    if start_flight_roll >= 0.68 || (state.perches.len() <= 1 && state.flight_inbound(host_perch)) {
        let desired = curr_x + (stroll_roll * 2.0 - 1.0) * 78.0;
        let goal_x = pick_spaced_perch_x(&host_perch, desired, index, state);
        actor.stroll_target_x = Some(goal_x - host_perch.win_left);
        actor.anim_phase = 0.0;
        return;
    }
    let mut other_perches = state
        .perches
        .iter()
        .copied()
        .filter(|p| p.window_id != host_perch.window_id);
    let other_count = other_perches.clone().count();
    let dest = if other_count > 0 {
        other_perches
            .nth(target_perch_idx_roll % other_count)
            .unwrap_or(host_perch)
    } else {
        state.perches[target_perch_idx_roll % state.perches.len()]
    };
    let dest_span_w = dest.span_end - dest.span_start;
    let dest_x = pick_spaced_perch_x(
        &dest,
        dest.span_start + dest_span_w * stroll_roll,
        index,
        state,
    );
    let target = WorldPointPx {
        x: dest_x,
        y: dest.y,
    };
    let start = WorldPointPx {
        x: curr_x,
        y: host_perch.y,
    };
    let dist = (target.x - start.x).hypot(target.y - start.y);
    let same_window = dest.window_id == host_perch.window_id;
    let min_flight_dist = if same_window { 140.0 } else { 60.0 };
    if dist > min_flight_dist {
        actor.window_id = dest.window_id;
        actor.offset_x = dest_x - dest.win_left;
        actor.flight =
            Some(actor.takeoff_arc(start, target, (dist * 0.28).clamp(42.0, 145.0), 0.55));
        actor.state = PerchActivity::Flying;
        actor.anim_phase = 0.0;
        return;
    }
    if same_window && dist > 18.0 {
        let hop_goal = clamp_in_perch(&host_perch, curr_x + (dest_x - curr_x).clamp(-80.0, 80.0));
        actor.stroll_target_x = Some(hop_goal - host_perch.win_left);
        actor.anim_phase = 0.0;
        return;
    }
    actor.idle_timer = 1.6;
}

pub(super) fn wander(
    actor: &mut MovingPercher,
    index: usize,
    host_perch: PerchSpan,
    mut curr_x: f32,
    roll: MovementRoll,
    state: &mut PerchStep<'_>,
) {
    let dt = state.ctx.dt;
    if let Some(goal_off) = actor.stroll_target_x {
        let host_dpi = host_dpi_at_perch(state.ctx.monitors, curr_x, host_perch.y);
        let clamped_goal_x = clamp_in_perch(&host_perch, host_perch.win_left + goal_off);
        let hopping = advance_hop(
            actor,
            PerchActivity::Walking,
            &HopCadence {
                tol: 3.0 * host_dpi,
                phase_rate: 18.0,
                hop_speed: actor.hop_speed * host_dpi,
                host_dpi,
            },
            host_perch,
            &mut curr_x,
            clamped_goal_x,
            dt,
        );
        if !hopping {
            actor.stroll_target_x = None;
            actor.state = PerchActivity::Perched;
            actor.idle_timer = roll.2;
            actor.anim_phase = 0.0;
        }
    } else {
        actor.state = PerchActivity::Perched;
        actor.anim_phase += dt * 2.2;
        actor.idle_timer -= dt;
        if actor.idle_timer <= 0.0 {
            start_idle_wander(actor, index, host_perch, curr_x, roll, state);
        }
    }
    actor.world_pos = WorldPointPx {
        x: curr_x,
        y: host_perch.y,
    };
}

use super::*;

pub(crate) fn patrol_bounds(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ent: &EntityInstance,
    waypoints: &PatrolWaypoints,
) -> (f32, f32) {
    let spec = ctx.registry.compiled_by_id(ent.def).map(|d| &d.locomotion);
    let crosses = spec.is_some_and(super::super::spawn_system::locomotion_crosses_monitors)
        && !matches!(ent.anchor, Anchor::Surface { surface, .. } if surface.window().is_some());
    let mut buffer = [mon; 16];
    let ordered = if crosses {
        ordered_monitors(ctx.active_monitors, &mut buffer)
    } else {
        &[]
    };
    let (mut lo, mut hi) = surface_local_x_bounds(ctx, mon, ordered, ent, crosses);
    let width = mon.bounds.width().max(1) as f32;
    if !crosses {
        lo = lo.clamp(0.0, width);
        hi = hi.clamp(lo, width);
    }
    if let PatrolWaypoints::Band {
        min_fraction,
        max_fraction,
    } = *waypoints
    {
        let (origin, span) = if crosses { (lo, hi - lo) } else { (0.0, width) };
        let edge = hi.next_down().max(lo);
        return (
            (origin + span * min_fraction).clamp(lo, edge),
            (origin + span * max_fraction).clamp(lo, edge),
        );
    }
    let margin = match spec {
        Some(LocomotionSpec::Walker { .. }) if crosses => 8.0,
        Some(LocomotionSpec::Wheeled { .. }) => 16.0 * monitor_dpi_scale(mon),
        Some(LocomotionSpec::Percher { .. } | LocomotionSpec::FreeFlyer { .. }) => {
            12.0 * monitor_dpi_scale(mon)
        }
        _ => 20.0 * monitor_dpi_scale(mon),
    };
    let inset = margin.min((hi - lo) * 0.5);
    (lo + inset, hi - inset)
}

pub(super) fn surface_local_x_bounds(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ordered_mons: &[&MonitorState],
    ent: &EntityInstance,
    cross_monitors: bool,
) -> (f32, f32) {
    if let Anchor::Surface {
        surface: SurfaceRef::WindowTop(wid) | SurfaceRef::WindowBottom(wid),
        ..
    } = ent.anchor
        && let Some(w) = ctx.windows.iter().find(|w| w.id == wid)
    {
        let r = w.geometry.visible_frame;
        return (
            (r.left - mon.bounds.left) as f32,
            (r.right - mon.bounds.left) as f32,
        );
    }
    if cross_monitors && let Some(cur_idx) = ordered_mons.iter().position(|m| m.id == mon.id) {
        let (first, last) = contiguous_strip(ordered_mons, cur_idx);
        return (
            ordered_mons[first].bounds.left as f32 - mon.bounds.left as f32,
            ordered_mons[last].bounds.right as f32 - mon.bounds.left as f32,
        );
    }
    (0.0, mon.bounds.width().max(32) as f32)
}

pub(super) fn contiguous_strip(ordered_mons: &[&MonitorState], start_idx: usize) -> (usize, usize) {
    let mut left_idx = start_idx;
    while left_idx > 0 && monitors_are_adjacent(ordered_mons[left_idx - 1], ordered_mons[left_idx])
    {
        left_idx -= 1;
    }
    let mut right_idx = start_idx;
    while right_idx + 1 < ordered_mons.len()
        && monitors_are_adjacent(ordered_mons[right_idx], ordered_mons[right_idx + 1])
    {
        right_idx += 1;
    }
    (left_idx, right_idx)
}

pub(crate) fn share_ground_seam(a: &MonitorState, b: &MonitorState) -> bool {
    monitors_are_adjacent(a, b) || monitors_are_adjacent(b, a)
}

pub(super) fn monitors_are_adjacent(left_mon: &MonitorState, right_mon: &MonitorState) -> bool {
    (right_mon.bounds.left - left_mon.bounds.right).abs() <= 4
        && (monitor_ground_screen_y(right_mon) - monitor_ground_screen_y(left_mon)).abs() <= 16
}

pub(super) fn entering_edge(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ent: &EntityInstance,
    inset: f32,
) -> bool {
    let x = ent.kin.pos[0];
    let heading_in = if ent.kin.facing_right {
        x < inset
    } else {
        x > mon.bounds.width() as f32 - inset
    };
    heading_in
        && ctx.registry.entity_by_id(ent.def).is_some_and(|def| {
            matches!(
                super::super::spawn_system::effective_enter_transition(def, ctx.ambient_cadence),
                SpawnTransition::OffscreenEdge
            )
        })
}

pub(super) fn clamp_or_wrap_within_bounds(
    ent: &mut EntityInstance,
    min_x: f32,
    max_x: f32,
    margin: f32,
    allow_seam_crossing: bool,
) {
    let lo = if allow_seam_crossing {
        min_x + 8.0
    } else {
        (min_x + margin).min(max_x)
    };
    let hi = if allow_seam_crossing {
        (max_x - 8.0).max(lo)
    } else {
        (max_x - margin).max(lo)
    };
    if ent.kin.pos[0] < lo {
        ent.kin.pos[0] = lo;
        ent.kin.facing_right = true;
    } else if ent.kin.pos[0] > hi {
        ent.kin.pos[0] = hi;
        ent.kin.facing_right = false;
    }
}

pub(super) fn sync_surface_anchor_x(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    ent: &mut EntityInstance,
) {
    let Anchor::Surface {
        surface,
        ref mut offset_x,
    } = ent.anchor
    else {
        return;
    };
    match surface {
        SurfaceRef::WindowTop(wid) | SurfaceRef::WindowBottom(wid) => {
            if let Some(w) = ctx.windows.iter().find(|w| w.id == wid) {
                let win_left_local = (w.geometry.visible_frame.left - mon.bounds.left) as f32;
                *offset_x = ent.kin.pos[0] - win_left_local;
            }
        }
        SurfaceRef::TaskbarTop(_) | SurfaceRef::ScreenBottom(_) | SurfaceRef::ScreenTop(_) => {
            *offset_x = ent.kin.pos[0];
        }
    }
}

pub(super) fn try_transfer_across_monitor_seam(
    ordered_mons: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
) {
    let Some((cur_mon_id, local_x, anchor, loco)) = arena
        .get(id)
        .map(|e| (e.monitor, e.kin.pos[0], e.anchor, e.loco))
    else {
        return;
    };
    let Some(cur_idx) = ordered_mons.iter().position(|m| m.id == cur_mon_id) else {
        return;
    };
    let cur_mon = ordered_mons[cur_idx];
    let cur_w = cur_mon.bounds.width().max(1) as f32;
    let world_x = cur_mon.bounds.left as f32 + local_x;

    let dst_mon = if local_x >= cur_w
        && cur_idx + 1 < ordered_mons.len()
        && monitors_are_adjacent(cur_mon, ordered_mons[cur_idx + 1])
    {
        Some(ordered_mons[cur_idx + 1])
    } else if local_x < 0.0
        && cur_idx > 0
        && monitors_are_adjacent(ordered_mons[cur_idx - 1], cur_mon)
    {
        Some(ordered_mons[cur_idx - 1])
    } else {
        None
    };

    let Some(next_mon) = dst_mon else {
        return;
    };
    let new_local_x = world_x - next_mon.bounds.left as f32;
    let shift_x = (cur_mon.bounds.left - next_mon.bounds.left) as f32;

    if let Some(ent) = arena.get_mut(id) {
        ent.monitor = next_mon.id;
        ent.kin.pos[0] = new_local_x;
        let next_y = remap_surface_y(next_mon, anchor);
        if let LocomotionState::Hopping { start, target, .. } = &mut ent.loco {
            let shift_y = next_y - remap_surface_y(cur_mon, anchor);
            for point in [start, target] {
                point[0] += shift_x;
                point[1] += shift_y;
            }
            ent.kin.pos[1] += shift_y;
        } else {
            ent.kin.pos[1] = next_y;
        }
        ent.anchor = remap_anchor_monitor(anchor, next_mon.id, new_local_x);
        if let LocomotionState::Walking { target_x, running } = loco {
            ent.loco = LocomotionState::Walking {
                target_x: target_x + shift_x,
                running,
            };
        }
    }
}

pub(super) fn remap_anchor_monitor(
    anchor: Anchor,
    next_mon: MonitorInstanceId,
    new_offset_x: f32,
) -> Anchor {
    match anchor {
        Anchor::Surface { surface, .. } => {
            let next_surf = match surface {
                SurfaceRef::TaskbarTop(_) => SurfaceRef::TaskbarTop(next_mon),
                SurfaceRef::ScreenBottom(_) => SurfaceRef::ScreenBottom(next_mon),
                SurfaceRef::ScreenTop(_) => SurfaceRef::ScreenTop(next_mon),
                other => other,
            };
            Anchor::Surface {
                surface: next_surf,
                offset_x: new_offset_x,
            }
        }
        other => other,
    }
}

pub(super) fn remap_surface_y(mon: &MonitorState, anchor: Anchor) -> f32 {
    match anchor {
        Anchor::Surface {
            surface: SurfaceRef::ScreenTop(_),
            ..
        } => 0.0,
        _ => monitor_ground_local_y(mon),
    }
}

pub(super) fn hop_duration(height: f32, gravity: f32) -> f32 {
    (2.0 * (2.0 * height.max(8.0) / gravity.max(120.0)).sqrt()).clamp(0.18, 1.5)
}

pub(super) fn step_hopper_locomotion(
    ctx: &SystemTickCtx<'_>,
    monitors: &[&MonitorState],
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    intent: MotionIntent,
    spec: &LocomotionSpec,
) {
    let LocomotionSpec::Hopper {
        hop_distance_dip,
        hop_height_dip,
        rest_interval_sec,
        gravity_dip_s2,
        cross_monitors,
        ..
    } = *spec
    else {
        return;
    };
    let Some(mon) = arena.get(id).and_then(|e| ctx.find_monitor(e.monitor)) else {
        return;
    };
    let Some(ent) = arena.get_mut(id) else { return };
    let (left, right) = surface_local_x_bounds(ctx, mon, monitors, ent, cross_monitors);
    let LocomotionState::Hopping {
        airborne, phase_t, ..
    } = ent.loco
    else {
        ent.loco = LocomotionState::Hopping {
            airborne: false,
            phase_t: 0.25,
            start: ent.kin.pos,
            target: ent.kin.pos,
            apex_px: 0.0,
        };
        return;
    };
    let s = monitor_dpi_scale(mon);
    if airborne {
        advance_hop(
            ent,
            intent,
            (left, right),
            ctx.dt_sec,
            s,
            hop_duration(hop_height_dip, gravity_dip_s2),
            rest_interval_sec,
        );
        sync_surface_anchor_x(ctx, mon, ent);
        if cross_monitors {
            try_transfer_across_monitor_seam(monitors, arena, id);
        }
        return;
    }
    let remaining = match intent {
        MotionIntent::FleeFrom { .. } => 0.0,
        MotionIntent::MoveToPoint { .. } => phase_t - 4.0 * ctx.dt_sec,
        _ => phase_t - ctx.dt_sec,
    };
    if remaining > 0.0 || matches!(intent, MotionIntent::HoldInPlace) {
        if let LocomotionState::Hopping { phase_t, .. } = &mut ent.loco {
            *phase_t = remaining.max(0.0);
        }
        return;
    }
    launch_hop(
        ent,
        intent,
        (left, right),
        s,
        hop_distance_dip,
        hop_height_dip,
        cross_monitors,
    );
}

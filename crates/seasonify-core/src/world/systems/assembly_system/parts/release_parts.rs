use super::*;

pub(crate) fn release_parts(
    arena: &mut Arena,
    bp: &BlueprintDef,
    host: Id,
    window: Option<&WindowMotionSample>,
    mon: &MonitorState,
) {
    let Some(h) = arena.get(host) else { return };
    let (pos, filled) = (h.kin.pos, h.assembly.filled);
    let impulse = window.map_or(f32::INFINITY, |w| w.impulse_dip_s);
    let loses_support = window
        .zip(bp.max_drag_speed_dip_s)
        .is_some_and(|(w, limit)| {
            w.vel_px_s[0].hypot(w.vel_px_s[1]) > limit * monitor_dpi_scale(mon)
        });
    if window.is_some() && !loses_support && !bp.parts.iter().any(|p| impulse > p.strength) {
        return;
    }
    let mut drops = [window.is_none(); 256];
    for (i, p) in bp.parts.iter().enumerate() {
        let breaks = if loses_support {
            p.parent.is_none() && filled.contains(i)
        } else {
            breaks_at(bp, filled, i, impulse)
        };
        if !breaks {
            continue;
        }
        let cascade = p.cascade.unwrap_or(bp.cascade);
        if !cascade {
            retain_descendants(arena, bp, host, i);
        }
        let subtree = subtree_mask(bp, Some(i as u8), cascade);
        for (f, child) in drops.iter_mut().zip(subtree) {
            *f |= child;
        }
    }
    if !drops.contains(&true) {
        return;
    }
    let loses_base = bp
        .parts
        .iter()
        .enumerate()
        .any(|(i, p)| p.parent.is_none() && drops[i] && filled.contains(i));
    let mut removed = crate::world::PartMask::EMPTY;
    for (_, e) in arena
        .iter_mut()
        .filter(|(_, e)| e.assembly.parent == Some(host))
    {
        let i = usize::from(e.assembly.parent_part);
        let Some(p) = bp.parts.get(i) else { continue };
        if !drops[i] {
            continue;
        }
        release_part(e, p, pos, window, mon);
        removed.insert(i);
    }
    if let Some(h) = arena.get_mut(host) {
        for i in 0..bp.parts.len() {
            if removed.contains(i) {
                h.assembly.filled.remove(i);
            }
        }
        if !removed.is_empty() {
            set_cooldown(h, 2.4);
        }
        if loses_base {
            h.loco =
                LocomotionState::Building(crate::world::entity::components::ConstructionClock {
                    settle: 2.8,
                    cooldown: 3.0,
                    wave: 0.0,
                });
            h.kin.rotation_rad = 0.0;
        }
    }
}

fn scatter_slide_vx(slot: u8, velocity_x: f32, limit: f32, s: f32) -> f32 {
    let push_dir = if velocity_x.abs() > 1.0 {
        -velocity_x.signum()
    } else if slot.is_multiple_of(2) {
        1.0
    } else {
        -1.0
    };
    let speed = match slot {
        0 => push_dir * 42.0,
        1 => push_dir * 66.0,
        2 => -push_dir * 38.0,
        n if n.is_multiple_of(2) => push_dir * 52.0,
        _ => -push_dir * 48.0,
    };
    (speed * s).clamp(-limit * s, limit * s)
}

fn is_hard_yank(window: Option<&WindowMotionSample>, s: f32) -> bool {
    window.is_some_and(|w| w.shaken || w.vel_px_s[1].abs() > 380.0 * s)
}

fn release_loose_vel(
    slot: u8,
    p: &BlueprintPartDef,
    window: Option<&WindowMotionSample>,
    s: f32,
) -> [f32; 2] {
    let velocity = window.map_or([0.0; 2], |w| w.vel_px_s);
    if p.velocity_inheritance > 0.0 {
        if is_hard_yank(window, s) && p.slide_speed_limit_dip_s.is_some() {
            let spread_x = match slot {
                0 => -95.0,
                1 => 35.0,
                2 => 115.0,
                _ => 0.0,
            } * s;
            let pop_y = match slot {
                0 => -85.0,
                1 => -135.0,
                2 => -180.0,
                _ => -95.0,
            } * s;
            return [
                (-velocity[0] * 0.07 + spread_x).clamp(-260.0 * s, 260.0 * s),
                pop_y.min(-velocity[1] * 0.14),
            ];
        }
        return velocity.map(|v| v * p.velocity_inheritance);
    }
    let base_drift = (-velocity[0] * 0.025).clamp(-36.0 * s, 36.0 * s);
    let (vx, pop_y) = if p.socket.offset_dip[0] < -1.0 {
        (base_drift - 82.0 * s, -48.0)
    } else if p.socket.offset_dip[0] > 1.0 {
        (base_drift + 86.0 * s, -54.0)
    } else if slot == 5 {
        (base_drift + 16.0 * s, -22.0)
    } else if slot == 6 {
        (base_drift * 0.35, -62.0)
    } else if slot.is_multiple_of(2) {
        (base_drift - 52.0 * s, -44.0)
    } else {
        (base_drift + 52.0 * s, -58.0)
    };
    let pop_vy = (pop_y * s).min(-velocity[1] * 0.12);
    [vx, pop_vy]
}

fn release_part(
    e: &mut EntityInstance,
    p: &BlueprintPartDef,
    pos: [f32; 2],
    window: Option<&WindowMotionSample>,
    mon: &MonitorState,
) {
    let s = monitor_dpi_scale(mon);
    let fragile = p.fragile;
    let slot = e.assembly.parent_part;
    if matches!(e.assembly.motion, Motion::Attached) {
        e.kin.pos = [
            pos[0] + p.socket.offset_dip[0] * s,
            pos[1] + p.socket.offset_dip[1] * s,
        ];
    }
    let velocity = window.map_or([0.0; 2], |w| w.vel_px_s);
    let hard_yank = is_hard_yank(window, s);
    let slide_on_edge = window.is_some()
        && p.slide_speed_limit_dip_s.is_some()
        && !hard_yank
        && e.assembly.filled.is_empty();
    e.loco = LocomotionState::FALLING;
    e.kin.grounded = false;
    e.anchor = Anchor::Free;
    if let (Some(window), Some(limit), true) = (window, p.slide_speed_limit_dip_s, slide_on_edge) {
        let slide_vx = scatter_slide_vx(slot, velocity[0], limit, s);
        let nudge = match slot {
            0 => -5.0 * s,
            1 => 2.0 * s,
            2 => 7.0 * s,
            _ => 0.0,
        };
        let win_w = window.rect.width() as f32;
        let x = (e.kin.pos[0] + nudge - (window.rect.left - mon.bounds.left) as f32)
            .clamp(4.0 * s, (win_w - 4.0 * s).max(4.0 * s));
        e.kin.pos[0] = (window.rect.left - mon.bounds.left) as f32 + x;
        e.kin.vel = [slide_vx, 0.0];
        e.anchor = Anchor::Surface {
            surface: SurfaceRef::WindowTop(window.id),
            offset_x: x,
        };
        e.life.stage_t = 0.0;
        e.assembly.motion = Motion::Sliding;
    } else {
        e.kin.vel = release_loose_vel(slot, p, window, s);
        e.assembly.parent = None;
        e.assembly.motion = Motion::Loose { fragile };
    }
}

pub(crate) fn advance_part(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    id: Id,
    commands: &mut WorldCommandBuffer,
    topology: &TopologyState,
) {
    let Some(e) = arena.get(id) else { return };
    match e.assembly.motion {
        Motion::Attached => advance_attached(ctx, arena, id, topology, commands),
        Motion::Rolling | Motion::Climbing | Motion::Sliding => {
            advance_rolling(ctx, arena, id, commands, topology);
        }
        Motion::Descending => advance_drop(ctx, arena, id, commands),
        Motion::Loose { fragile } => advance_loose(ctx, arena, id, fragile, commands),
        Motion::Swept => advance_swept(ctx, arena, id),
        _ => {}
    }
}

fn advance_attached(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    id: Id,
    topology: &TopologyState,
    commands: &mut WorldCommandBuffer,
) {
    let Some(e) = arena.get(id) else { return };
    let Some(host) = e.assembly.parent else {
        return;
    };
    let Some(h) = arena.get(host) else { return };
    let Some(bp) = blueprint(ctx.registry, h).and_then(|b| ctx.registry.blueprint(b)) else {
        return;
    };
    let slot = e.assembly.parent_part;
    let Some(p) = bp.parts.get(usize::from(slot)) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(h.monitor) else {
        return;
    };
    let s = monitor_dpi_scale(mon);
    let pos = [
        h.kin.pos[0] + p.socket.offset_dip[0] * s,
        h.kin.pos[1] + p.socket.offset_dip[1] * s,
    ];
    if let Some(e) = arena.get_mut(id) {
        e.kin.pos = pos;
    }
    if topology.cursor_speed_dip_s > p.strength && swipe_touches(topology, mon, pos, s, ctx.dt_sec)
    {
        commands.push_for(
            mon.id,
            WorldCommand::DetachPart {
                source: Some(host),
                host,
                part_index: Some(slot),
                impulse: topology.cursor_vel_px_s,
                cascade: p.cascade.unwrap_or(bp.cascade),
            },
        );
    }
}

fn swipe_touches(topo: &TopologyState, mon: &MonitorState, pos: [f32; 2], s: f32, dt: f32) -> bool {
    let Some(end) = topo.cursor_pos else {
        return false;
    };
    let delta = [topo.cursor_vel_px_s[0] * dt, topo.cursor_vel_px_s[1] * dt];
    let rel = [
        (end.x - mon.bounds.left) as f32 - pos[0],
        (end.y - mon.bounds.top) as f32 - pos[1],
    ];
    let len = delta[0] * delta[0] + delta[1] * delta[1];
    let t = ((rel[0] * delta[0] + rel[1] * delta[1]) / len.max(f32::EPSILON)).clamp(0.0, 1.0);
    (rel[0] - t * delta[0]).hypot(rel[1] - t * delta[1]) < 10.0 * s
}

pub(super) struct RollTarget {
    pub(super) host: Id,
    pub(super) slot: u8,
    pub(super) left: f32,
    pub(super) width: f32,
    pub(super) base: [f32; 2],
    pub(super) offset: f32,
    pub(super) socket_y: f32,
    pub(super) ready: bool,
    pub(super) settled: bool,
    pub(super) fragile: bool,
}

pub(super) fn roll_target(
    ctx: &SystemTickCtx<'_>,
    arena: &Arena,
    e: &EntityInstance,
) -> Option<RollTarget> {
    let host = e.assembly.parent?;
    let h = arena.get(host)?;
    let (w, offset) = window_of(h)?;
    let rect = ctx
        .windows
        .iter()
        .find(|win| win.id == w)?
        .geometry
        .visible_frame;
    let mon = ctx.find_monitor(h.monitor)?;
    let bp = ctx.registry.blueprint(blueprint(ctx.registry, h)?)?;
    let slot = e.assembly.parent_part;
    let p = bp.parts.get(usize::from(slot))?;
    let ready = bp
        .parts
        .iter()
        .enumerate()
        .take(usize::from(slot))
        .filter(|(_, p)| p.acquire == Some(Acquire::Roll))
        .all(|(i, _)| h.assembly.filled.contains(i));
    Some(RollTarget {
        host,
        slot,
        left: (rect.left - mon.bounds.left) as f32,
        width: rect.width() as f32,
        base: h.kin.pos,
        offset,
        socket_y: p.socket.offset_dip[1] * monitor_dpi_scale(mon),
        ready,
        settled: h.assembly_settle() <= 0.0,
        fragile: p.fragile,
    })
}

pub(super) fn maybe_eject_sliding(
    e: &mut EntityInstance,
    surface: SurfaceRef,
    t: &RollTarget,
    topology: &TopologyState,
    s: f32,
) -> bool {
    if e.life.stage_t <= 0.02 {
        return false;
    }
    let Some(win) = surface
        .window()
        .and_then(|wid| topology.window_motion(wid))
        .filter(|w| w.shaken || w.vel_px_s[1].abs() > 280.0 * s)
    else {
        return false;
    };
    let spread = match t.slot {
        0 => -85.0,
        1 => 30.0,
        _ => 105.0,
    } * s;
    let pop = match t.slot {
        0 => -75.0,
        1 => -125.0,
        _ => -165.0,
    } * s;
    e.kin.vel = [
        (e.kin.vel[0] - win.vel_px_s[0] * 0.08 + spread).clamp(-260.0 * s, 260.0 * s),
        pop.min(-win.vel_px_s[1] * 0.14),
    ];
    e.assembly.motion = Motion::Loose { fragile: t.fragile };
    e.assembly.parent = None;
    e.anchor = Anchor::Free;
    true
}

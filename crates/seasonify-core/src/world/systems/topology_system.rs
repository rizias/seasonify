use crate::geometry::{MonitorInstanceId, MonitorState, WindowSurface};
use crate::world::behavior::HostWindowEventFlags;
use crate::world::entity::{Anchor, EntityInstance, LocomotionState};
use crate::world::gen_arena::GenArena;

use super::system_ctx::{
    PrevWindowTrack, SystemSideEffects, SystemTickCtx, TopologyState, WindowMotionSample,
    monitor_dpi_scale, remove_entity_cleanly,
};

pub fn reconcile_topology(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    topology: &mut TopologyState,
    effects: &mut SystemSideEffects,
) {
    topology.sync_toggle_gates(ctx.registry, ctx.scene);
    purge_disconnected_monitor_entities(ctx, arena, effects);
    update_cursor_kinematics(ctx, topology);
    update_window_kinematics(ctx.windows, ctx.active_monitors, ctx.dt_sec, topology);
    effects.id_scratch.extend(arena.iter().map(|(id, _)| id));
    for id in effects.id_scratch.drain(..) {
        let events = host_events(arena, topology, id);
        if let Some(ent) = arena.get_mut(id) {
            ent.brain.host_events = events;
        }
    }
}

fn host_events(
    arena: &GenArena<EntityInstance>,
    topology: &TopologyState,
    mut id: crate::world::EntityInstanceId,
) -> HostWindowEventFlags {
    for _ in 0..arena.len() {
        let Some(ent) = arena.get(id) else { break };
        match ent.anchor {
            Anchor::Surface { surface, .. } => {
                return surface
                    .window()
                    .map_or_else(Default::default, |win| topology.window_events(win));
            }
            Anchor::Socket { host, .. } => id = host,
            Anchor::Free => {
                if let LocomotionState::Perching(motion) = &ent.loco
                    && motion.flight.is_none()
                {
                    return topology.window_events(motion.window_id);
                }
                break;
            }
        }
    }
    HostWindowEventFlags::default()
}

fn purge_disconnected_monitor_entities(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        let still_connected = if ctx.connected_monitors.is_empty() {
            ctx.active_monitors.iter().any(|m| m.id == ent.monitor)
        } else {
            ctx.connected_monitors.contains(&ent.monitor)
        };
        if !still_connected {
            effects.id_scratch.push(id);
        }
    }
    for &victim_id in &effects.id_scratch {
        let _ = remove_entity_cleanly(arena, victim_id);
    }
    effects.id_scratch.clear();
}

pub fn purge_monitors_not_in(
    arena: &mut GenArena<EntityInstance>,
    valid_monitors: &[MonitorInstanceId],
) {
    let doomed: Vec<_> = arena
        .iter()
        .filter_map(|(id, ent)| (!valid_monitors.contains(&ent.monitor)).then_some(id))
        .collect();
    for victim_id in doomed {
        let _ = remove_entity_cleanly(arena, victim_id);
    }
}

fn update_cursor_kinematics(ctx: &SystemTickCtx<'_>, topology: &mut TopologyState) {
    topology.prev_cursor = topology.cursor_pos;
    topology.cursor_changed = ctx.cursor.map(|c| c.pos) != topology.prev_cursor;
    let Some(cur) = ctx.cursor else {
        topology.prev_cursor = None;
        topology.cursor_pos = None;
        topology.cursor_vel_px_s = [0.0, 0.0];
        topology.cursor_speed_dip_s = 0.0;
        return;
    };
    let dt = ctx.dt_sec.max(1e-3);
    let vel = match topology.prev_cursor {
        Some(prev) => [
            (i64::from(cur.pos.x) - i64::from(prev.x)) as f32 / dt,
            (i64::from(cur.pos.y) - i64::from(prev.y)) as f32 / dt,
        ],
        None => [0.0, 0.0],
    };
    topology.cursor_pos = Some(cur.pos);
    topology.cursor_vel_px_s = vel;
    let dpi_scale = ctx
        .active_monitors
        .iter()
        .copied()
        .find(|m| {
            cur.pos.x >= m.bounds.left
                && cur.pos.x < m.bounds.right
                && cur.pos.y >= m.bounds.top
                && cur.pos.y < m.bounds.bottom
        })
        .or_else(|| ctx.active_monitors.first().copied())
        .map_or(1.0, monitor_dpi_scale);
    topology.cursor_speed_dip_s = vel[0].hypot(vel[1]) / dpi_scale;
}

fn update_window_kinematics(
    windows: &[WindowSurface],
    active_monitors: &[&MonitorState],
    dt_sec: f32,
    topology: &mut TopologyState,
) {
    let dt = dt_sec.max(1e-3);
    topology.next_windows.clear();
    topology.window_motions.clear();
    topology.closed_windows.clear();

    for w in windows {
        let frame = w.geometry.visible_frame;
        let x = frame.left.midpoint(frame.right);
        let scale = active_monitors
            .iter()
            .copied()
            .find(|m| {
                (m.bounds.left..m.bounds.right).contains(&x)
                    && (m.bounds.top..m.bounds.bottom).contains(&frame.top)
            })
            .or_else(|| active_monitors.first().copied())
            .map_or(1.0, monitor_dpi_scale);
        let sample = compute_window_sample(w, dt, scale, &topology.prev_windows);
        let dx = topology
            .prev_windows
            .get(&w.id)
            .map_or(0, |p| w.geometry.visible_frame.left - p.rect.left);
        topology.next_windows.insert(
            w.id,
            PrevWindowTrack {
                rect: w.geometry.visible_frame,
                minimized: w.is_minimized,
                prev_vel_px_s: sample.vel_px_s,
                prev_dx: dx,
            },
        );
        topology.window_motions.push(sample);
    }

    for &id in topology.prev_windows.keys() {
        if !topology.next_windows.contains_key(&id) {
            topology.closed_windows.push(id);
        }
    }
    std::mem::swap(&mut topology.prev_windows, &mut topology.next_windows);
}

fn compute_window_sample(
    w: &WindowSurface,
    dt: f32,
    dpi_scale: f32,
    prev_map: &std::collections::HashMap<crate::geometry::WindowInstanceId, PrevWindowTrack>,
) -> WindowMotionSample {
    let r = w.geometry.visible_frame;
    let Some(prev) = prev_map.get(&w.id) else {
        return WindowMotionSample {
            id: w.id,
            rect: r,
            vel_px_s: [0.0, 0.0],
            impulse_dip_s: 0.0,
            minimized: w.is_minimized,
            dragged: false,
            shaken: false,
            events: HostWindowEventFlags::default(),
            participating: w.is_participating(),
        };
    };
    let dx = r.left - prev.rect.left;
    let dy = r.top - prev.rect.top;
    let vel = [dx as f32 / dt, dy as f32 / dt];
    let dvx = (vel[0] - prev.prev_vel_px_s[0]).abs();
    let dvy = (vel[1] - prev.prev_vel_px_s[1]).abs();
    let impulse_dip_s = dvx.hypot(dvy) / dpi_scale.max(0.5);

    let minimized_now = w.is_minimized && !prev.minimized;
    let dragged = dx.abs() + dy.abs() >= 4;
    let shaken = dx.abs() >= 10 && prev.prev_dx.abs() >= 10 && (dx > 0) != (prev.prev_dx > 0);
    WindowMotionSample {
        id: w.id,
        rect: r,
        vel_px_s: vel,
        impulse_dip_s,
        minimized: w.is_minimized,
        dragged,
        shaken,
        events: HostWindowEventFlags {
            minimized: minimized_now,
            dragged,
            shaken,
            closed: false,
        },
        participating: w.is_participating(),
    }
}

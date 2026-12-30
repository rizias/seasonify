use super::super::gravity;
use super::*;

pub(super) fn advance_rolling(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    id: Id,
    commands: &mut WorldCommandBuffer,
    topology: &TopologyState,
) {
    let Some(ent) = arena.get(id) else { return };
    let Some(target) = roll_target(ctx, arena, ent) else {
        return;
    };
    let Some(ent) = arena.get_mut(id) else { return };
    let scale = ctx.dpi_scale_for(ent.monitor);
    let radius = ctx
        .registry
        .entity_by_id(ent.def)
        .map_or(3.0, |def| def.size_dip[0] * 0.5)
        .max(1.0);
    let Anchor::Surface { surface, offset_x } = ent.anchor else {
        return;
    };
    if ent.assembly.motion == Motion::Sliding {
        advance_sliding(
            ent,
            surface,
            offset_x,
            &target,
            topology,
            (ctx.dt_sec, scale, radius),
        );
        return;
    }
    let (next_offset, reached) =
        advance_roll_or_climb(ent, offset_x, &target, ctx.dt_sec, scale, radius);
    ent.anchor = Anchor::Surface {
        surface,
        offset_x: next_offset,
    };
    if reached {
        queue_delivery(
            commands,
            arena,
            target.host,
            id,
            target.slot,
            target.fragile,
        );
    }
}

fn advance_sliding(
    ent: &mut EntityInstance,
    surface: SurfaceRef,
    offset: f32,
    target: &RollTarget,
    topology: &TopologyState,
    (dt, scale, radius): (f32, f32, f32),
) {
    if maybe_eject_sliding(ent, surface, target, topology, scale) {
        return;
    }
    let next_x = offset + ent.kin.vel[0] * dt;
    ent.kin.pos = [target.left + next_x, target.base[1] - radius * scale * 0.85];
    ent.kin.rotation_rad += ent.kin.vel[0] * dt / (radius * scale);
    ent.kin.vel[0] *= (-3.2 * dt).exp();
    if next_x < 3.0 * scale || next_x > target.width - 3.0 * scale {
        ent.assembly.motion = Motion::Loose {
            fragile: target.fragile,
        };
        ent.assembly.parent = None;
        ent.anchor = Anchor::Free;
    } else {
        ent.anchor = Anchor::Surface {
            surface,
            offset_x: next_x,
        };
        if target.settled {
            ent.assembly.motion = Motion::Rolling;
        }
    }
}

fn advance_roll_or_climb(
    ent: &mut EntityInstance,
    mut offset: f32,
    target: &RollTarget,
    dt: f32,
    scale: f32,
    radius: f32,
) -> (f32, bool) {
    let wait = if target.slot == 0 {
        0.0
    } else if target.slot.is_multiple_of(2) {
        -20.0 * scale
    } else {
        20.0 * scale
    };
    let goal = (target.offset + wait).clamp(
        10.0 * scale,
        (target.width - 10.0 * scale).max(10.0 * scale),
    );
    ent.genome.size_mul = (ent.genome.size_mul + 4.8 * dt / radius).min(1.0);
    let scaled_r = ent.genome.size_mul * radius * scale;
    let mut reached = false;
    if ent.assembly.motion == Motion::Rolling {
        let dx = goal - offset;
        let step = dx.clamp(-30.0 * scale * dt, 30.0 * scale * dt);
        offset += step;
        ent.kin.rotation_rad += step / scaled_r.max(1.0);
        ent.kin.pos = [target.left + offset, target.base[1] - 0.85 * scaled_r];
        if dx.abs() < 3.0 * scale && ent.genome.size_mul >= 0.98 && target.ready {
            ent.life.stage_t = 0.0;
            ent.assembly.motion = Motion::Climbing;
            reached = target.slot == 0;
        }
    } else {
        let climb = (ent.life.stage_t / 0.85).min(1.0);
        reached = climb >= 1.0;
        let ease = climb * climb * (3.0 - 2.0 * climb);
        let lift = 72.0 * scale * climb * (1.0 - climb);
        ent.kin.pos = [
            target.left + offset + (target.offset - offset) * ease,
            target.base[1] - 0.85 * scaled_r + (target.socket_y + 0.85 * scaled_r) * ease - lift,
        ];
        ent.kin.rotation_rad += 4.5 * dt;
    }
    (offset, reached)
}

pub(super) fn advance_drop(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    id: Id,
    commands: &mut WorldCommandBuffer,
) {
    let Some(e) = arena.get(id) else { return };
    let target = e.assembly.parent.and_then(|host| {
        let h = arena.get(host)?;
        let slot = e.assembly.parent_part;
        let part = ctx
            .registry
            .blueprint(blueprint(ctx.registry, h)?)?
            .parts
            .get(usize::from(slot))?;
        let s = ctx.dpi_scale_for(h.monitor);
        Some((
            host,
            slot,
            part.fragile,
            [
                h.kin.pos[0] + part.socket.offset_dip[0] * s,
                h.kin.pos[1] + part.socket.offset_dip[1] * s,
            ],
        ))
    });
    let Some(e) = arena.get_mut(id) else { return };
    let Some(mon) = ctx.find_monitor(e.monitor) else {
        return;
    };
    let dt = ctx.dt_sec;
    let s = monitor_dpi_scale(mon);
    let start = e.kin.pos;
    e.kin.pos[0] += e.kin.vel[0] * dt;
    let g = gravity(ctx.registry, e) * s;
    e.kin.pos[1] += (e.kin.vel[1] + 0.5 * g * dt) * dt;
    e.kin.vel[1] += g * dt;
    e.kin.rotation_rad = (e.life.age_sec as f32 * 2.7).sin() * 0.16;
    if let Some((host, slot, fragile, goal)) = target
        && start[1] <= goal[1]
        && e.kin.pos[1] >= goal[1]
        && (start[0]
            + (e.kin.pos[0] - start[0]) * (goal[1] - start[1])
                / (e.kin.pos[1] - start[1]).max(f32::EPSILON)
            - goal[0])
            .abs()
            <= 16.0 * s
    {
        queue_delivery(commands, arena, host, id, slot, fragile);
    } else if e.kin.pos[1] >= monitor_ground_local_y(mon) - 2.5 * s {
        let fragile = target.is_some_and(|(_, _, fragile, _)| fragile);
        e.assembly.motion = Motion::Loose { fragile };
        e.loco = LocomotionState::RESTING;
        e.kin.grounded = true;
        e.kin.vel = [0.0; 2];
        e.kin.pos[1] = monitor_ground_local_y(mon) - 2.5 * s;
        e.kin.rotation_rad = 0.0;
        e.life.stage_t = 0.0;
        let owner = e.assembly.parent.take();
        if let Some(h) = owner.and_then(|id| arena.get_mut(id)) {
            set_cooldown(h, 2.4);
        }
        if fragile {
            remove_entity_cleanly(arena, id);
        }
    }
}

fn ground_hazard(
    ctx: &SystemTickCtx<'_>,
    arena: &Arena,
    mid: MonitorInstanceId,
    pos: [f32; 2],
) -> bool {
    let Some(tag) = ctx.registry.tags().lookup("hazard:ground") else {
        return false;
    };
    let s = ctx.dpi_scale_for(mid);
    arena
        .iter()
        .filter(|(_, e)| e.monitor == mid && !e.is_respawning() && e.tags.contains_tag(tag))
        .any(|(_, e)| {
            let Some(def) = ctx.registry.entity_by_id(e.def) else {
                return false;
            };
            let blade = def.behaviors.iter().find_map(|r| match &r.action {
                crate::world::BehaviorAction::TraverseAndClearMedium {
                    blade_offset_dip, ..
                } => Some(*blade_offset_dip),
                _ => None,
            });
            let Some(blade) = blade else { return false };
            let dir = if e.kin.facing_right { 1.0 } else { -1.0 };
            (e.kin.pos[0] + dir * blade * s - pos[0]).abs() < 26.0 * s
                && (e.kin.pos[1] - pos[1]).abs() < 48.0 * s
        })
}

pub(super) fn advance_loose(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    id: Id,
    fragile: bool,
    commands: &mut WorldCommandBuffer,
) {
    let Some(e) = arena.get(id) else { return };
    if matches!(e.anchor, Anchor::Socket { .. }) {
        return;
    }
    let Some(mon) = ctx.find_monitor(e.monitor) else {
        return;
    };
    let resting = matches!(e.loco, LocomotionState::Ballistic { resting: true, .. });
    let swept = resting && ground_hazard(ctx, arena, e.monitor, e.kin.pos);
    let Some(e) = arena.get_mut(id) else { return };
    let s = monitor_dpi_scale(mon);
    if resting {
        if swept {
            e.anchor = Anchor::Free;
            e.loco = LocomotionState::FALLING;
            e.kin.grounded = false;
            e.kin.vel = [230.0 * s, -130.0 * s];
            e.assembly.motion = Motion::Swept;
        }
        return;
    }
    let dt = ctx.dt_sec;
    let raw_gravity = gravity(ctx.registry, e);
    let light_top = !fragile && e.assembly.parent_part == 6;
    let gravity = if raw_gravity <= 0.0 {
        0.0
    } else if light_top {
        raw_gravity
    } else {
        raw_gravity.max(380.0)
    };
    let old = e.kin.pos;
    if light_top {
        e.kin.vel[0] *= (-1.4 * dt).exp();
    }
    e.kin.vel[1] += gravity * s * dt;
    e.kin.pos[0] += e.kin.vel[0] * dt;
    e.kin.pos[1] += e.kin.vel[1] * dt;
    if light_top {
        e.kin.rotation_rad = (e.life.age_sec as f32 * 3.2).sin() * 0.24;
    } else {
        let spin = (e.kin.vel[0] * 0.045 / s.max(0.5)).clamp(-5.0, 5.0);
        e.kin.rotation_rad += dt * if spin.abs() > 0.4 { spin } else { 1.4 };
    }
    let floor = monitor_ground_local_y(mon) - 2.5 * s;
    let impacts = fragile
        && ctx.visible_ledges.iter().any(|l| {
            let y = (l.baseline_y - mon.bounds.top) as f32;
            let x = e.kin.pos[0] + mon.bounds.left as f32;
            l.monitor == e.monitor
                && old[1] < y
                && e.kin.pos[1] >= y
                && x >= l.x_start as f32
                && x < l.x_end as f32
        });
    if e.kin.pos[1] >= floor || impacts {
        resolve_loose_landing(ctx, arena, commands, id, floor, fragile);
    }
}

fn resolve_loose_landing(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    commands: &mut WorldCommandBuffer,
    id: Id,
    floor: f32,
    fragile: bool,
) {
    let Some(ent) = arena.get_mut(id) else { return };
    if fragile {
        let impact_pos = [ent.kin.pos[0], ent.kin.pos[1].min(floor)];
        let mon_id = ent.monitor;
        if let Some(pid) = shatter_particle_id(ctx.registry) {
            commands.push_for(
                mon_id,
                WorldCommand::EmitParticles {
                    source: Some(id),
                    monitor: mon_id,
                    particle_id: pid.0,
                    pos: impact_pos,
                    speed_dip_s: 95.0,
                    count: 10,
                    color_rgba: None,
                },
            );
        }
        remove_entity_cleanly(arena, id);
    } else {
        ent.kin.pos[1] = floor;
        ent.kin.vel = [0.0; 2];
        ent.kin.grounded = true;
        ent.kin.rotation_rad = 0.0;
        ent.loco = LocomotionState::RESTING;
        ent.life.stage_t = 0.0;
    }
}

fn shatter_particle_id(reg: &ContentRegistry) -> Option<crate::world::ParticleId> {
    reg.surface_media().find_map(|(_, m)| {
        m.on_cursor_brush
            .as_ref()?
            .emit_particle
            .as_deref()
            .and_then(|p| reg.particle_id_for(p))
    })
}

pub(super) fn advance_swept(ctx: &SystemTickCtx<'_>, arena: &mut Arena, id: Id) {
    let Some(e) = arena.get_mut(id) else { return };
    if matches!(e.anchor, Anchor::Socket { .. }) {
        return;
    }
    let Some(mon) = ctx.find_monitor(e.monitor) else {
        return;
    };
    let dt = ctx.dt_sec;
    e.kin.vel[1] += 460.0 * monitor_dpi_scale(mon) * dt;
    e.kin.pos[0] += e.kin.vel[0] * dt;
    e.kin.pos[1] += e.kin.vel[1] * dt;
    e.kin.rotation_rad += 9.0 * dt;
    if e.kin.pos[1] > mon.bounds.height() as f32 + 28.0 {
        remove_entity_cleanly(arena, id);
    }
}

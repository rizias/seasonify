use super::*;

pub(super) fn acquire_next(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    topo: &TopologyState,
    host: Id,
    bp: &BlueprintDef,
    commands: &mut WorldCommandBuffer,
) {
    let Some(h) = arena.get(host) else { return };
    if h.construction_clock().cooldown > 0.0 {
        return;
    }
    let Some(bid) = blueprint(ctx.registry, h) else {
        return;
    };
    let filled = h.assembly.filled;
    for (i, p) in bp.parts.iter().enumerate() {
        let slot = i as u8;
        if filled.contains(i) {
            continue;
        }
        let can_acquire = p.acquire == Some(Acquire::Roll)
            || bp.parts.iter().enumerate().take(i).all(|(idx, prev)| {
                filled.contains(idx)
                    || (p.acquire == Some(Acquire::Deliver)
                        && prev.acquire == Some(Acquire::SkyDrop))
            });
        if !can_acquire {
            return;
        }
        if pending(arena, host, slot).is_some() {
            continue;
        }
        if p.acquire == Some(Acquire::Deliver)
            && has_carriers(arena, ctx.registry, h.tags, bid, slot)
        {
            return;
        }
        let Some(def) = part_def(ctx.registry, topo, p) else {
            return;
        };
        if arena.is_full() {
            return;
        }
        if p.acquire == Some(Acquire::Roll) && !scoop(ctx, host, h, commands) {
            return;
        }
        commands.push_for(
            h.monitor,
            WorldCommand::SpawnChild {
                source: Some(host),
                blueprint_slot: Some(slot),
                def: def.def_id,
                monitor: h.monitor,
                pos: h.kin.pos,
                vel: [0.0; 2],
            },
        );
        return;
    }
}

pub(super) fn source_medium(
    reg: &ContentRegistry,
    id: crate::world::EntityDefId,
) -> Option<(crate::world::MediumId, f32)> {
    let crate::world::SpawnTransition::FromCover {
        medium,
        min_depth_dip,
    } = &reg.entity_by_id(id)?.spawn.enter
    else {
        return None;
    };
    Some((reg.medium_id_for(medium)?, *min_depth_dip))
}

fn scoop(
    ctx: &SystemTickCtx<'_>,
    host: Id,
    h: &EntityInstance,
    commands: &mut WorldCommandBuffer,
) -> bool {
    let Some((medium_id, _)) = source_medium(ctx.registry, h.def) else {
        return false;
    };
    let Some((win, center_x)) = window_of(h) else {
        return false;
    };
    let Some(mon) = ctx.find_monitor(h.monitor) else {
        return false;
    };
    let surface = SurfaceRef::WindowTop(win);
    let scale = monitor_dpi_scale(mon);
    let radius = 60.0 * scale;
    let heights = ctx.cover.heights(
        mon,
        surface,
        medium_id,
        [center_x - radius, center_x + radius],
    );
    if heights.iter().sum::<f32>() < 8.0 {
        return false;
    }
    commands.push_for(
        h.monitor,
        WorldCommand::ModifyCover {
            source: Some(host),
            surface,
            medium_id,
            center_x,
            radius_dip: 60.0,
            change: crate::world::entity::CoverChange::Add(-1.6),
        },
    )
}

pub(crate) fn spawn_assembly_child(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    topology: &TopologyState,
    host: Id,
    slot: u8,
) {
    let Some(h) = arena.get(host) else { return };
    let Some(bp) = blueprint(ctx.registry, h).and_then(|b| ctx.registry.blueprint(b)) else {
        return;
    };
    let Some(part) = bp.parts.get(usize::from(slot)) else {
        return;
    };
    if h.is_respawning()
        || h.assembly.filled.contains(usize::from(slot))
        || pending(arena, host, slot).is_some()
    {
        return;
    }
    let Some((win, offset)) = window_of(h) else {
        return;
    };
    let Some(id) = add_part(arena, ctx.registry, topology, ctx.world_seed, host, slot) else {
        return;
    };
    let Some(e) = arena.get_mut(id) else { return };
    let s = ctx.dpi_scale_for(e.monitor);
    let cooldown = match part.acquire {
        Some(Acquire::Roll) => {
            let side = if slot.is_multiple_of(2) { -1.0 } else { 1.0 };
            let dx = side * 56.0 * s;
            e.assembly.motion = Motion::Rolling;
            e.anchor = Anchor::Surface {
                surface: SurfaceRef::WindowTop(win),
                offset_x: offset + dx,
            };
            let r = ctx
                .registry
                .entity_by_id(e.def)
                .map_or(3.0, |d| d.size_dip[0] * 0.5)
                .max(1.0);
            e.genome.size_mul = (3.0 / r).min(1.0);
            e.kin.pos[0] += dx;
            e.kin.pos[1] -= r * e.genome.size_mul * s * 0.85;
            1.1
        }
        Some(Acquire::SkyDrop) => {
            begin_drop(ctx, e, part);
            return;
        }
        Some(Acquire::Deliver) => {
            e.assembly.parent = None;
            super::super::command_system::apply_attach(ctx, arena, Some(host), host, id, slot);
            1.8
        }
        None => {
            remove_entity_cleanly(arena, id);
            return;
        }
    };
    if let Some(h) = arena.get_mut(host) {
        set_cooldown(h, cooldown);
    }
}

pub(crate) fn set_cooldown(h: &mut EntityInstance, sec: f32) {
    let mut clock = h.construction_clock();
    clock.cooldown = sec;
    h.loco = LocomotionState::Building(clock);
}

pub(super) fn gravity(reg: &ContentRegistry, e: &EntityInstance) -> f32 {
    reg.compiled_by_id(e.def)
        .and_then(|d| match d.locomotion {
            LocomotionSpec::Ballistic { gravity_dip_s2, .. } => Some(gravity_dip_s2),
            _ => None,
        })
        .unwrap_or(520.0)
}

fn begin_drop(ctx: &SystemTickCtx<'_>, e: &mut EntityInstance, part: &BlueprintPartDef) {
    let s = ctx.dpi_scale_for(e.monitor);
    let wind = ctx.climate.wind_vx_dip_s * 0.25 * s;
    let target = e.kin.pos[1] + part.socket.offset_dip[1] * s;
    let y = -16.0 * s;
    let speed = 80.0 * s;
    let distance = (target - y).max(0.0);
    let g = gravity(ctx.registry, e) * s;
    let time = 2.0 * distance / (speed + (speed * speed + 2.0 * g * distance).sqrt());
    e.kin.pos = [
        e.kin.pos[0] + part.socket.offset_dip[0] * s - wind * time,
        y,
    ];
    e.kin.vel = [wind, speed];
    e.assembly.motion = Motion::Descending;
}

pub(crate) fn accepts_delivery(
    reg: &ContentRegistry,
    action: &crate::world::BehaviorAction,
    host_tags: crate::world::TagMask,
    blueprint: crate::world::BlueprintId,
    slot: u8,
) -> bool {
    let crate::world::BehaviorAction::DeliverPart {
        part_tags,
        to_blueprint_tag,
        ..
    } = action
    else {
        return false;
    };
    reg.tags()
        .lookup(to_blueprint_tag)
        .is_some_and(|t| host_tags.contains_tag(t))
        && reg
            .blueprint(blueprint)
            .and_then(|b| b.parts.get(usize::from(slot)))
            .is_some_and(|p| p.accepts_tags.iter().any(|tag| part_tags.contains(tag)))
}

fn has_carriers(
    arena: &Arena,
    reg: &ContentRegistry,
    tags: crate::world::TagMask,
    bid: crate::world::BlueprintId,
    slot: u8,
) -> bool {
    arena
        .iter()
        .filter(|(_, e)| matches!(e.loco, LocomotionState::Perching(_)))
        .any(|(_, e)| {
            reg.entity_by_id(e.def).is_some_and(|d| {
                d.behaviors
                    .iter()
                    .any(|r| accepts_delivery(reg, &r.action, tags, bid, slot))
            })
        })
}

pub(super) fn queue_delivery(
    commands: &mut WorldCommandBuffer,
    arena: &mut Arena,
    host: Id,
    part: Id,
    slot: u8,
    fragile: bool,
) {
    let monitor = arena.get(host).map(|h| h.monitor);
    let Some(e) = arena.get_mut(part) else { return };
    e.assembly.parent = None;
    e.assembly.motion = Motion::Loose { fragile };
    e.anchor = Anchor::Free;
    e.kin.grounded = false;
    let Some(monitor) = monitor else { return };
    commands.push_for(
        monitor,
        WorldCommand::DeliverPart {
            source: Some(host),
            host,
            part_entity: part,
            part_index: slot,
        },
    );
}

pub(crate) fn delivery_request(arena: &Arena, ctx: &PerchContext<'_>) -> Option<DeliveryRequest> {
    arena.iter().find_map(|(id, h)| {
        if h.is_respawning() || h.assembly.motion != Motion::Building || h.assembly_settle() > 0.0 {
            return None;
        }
        let mon = ctx.monitors.iter().find(|m| m.id == h.monitor)?;
        let bid = blueprint(ctx.registry, h)?;
        let bp = ctx.registry.blueprint(bid)?;
        if bp
            .parts
            .iter()
            .enumerate()
            .any(|(i, p)| p.acquire == Some(Acquire::Roll) && !h.assembly.filled.contains(i))
        {
            return None;
        }
        let (slot, _) = bp.parts.iter().enumerate().find(|(i, p)| {
            p.acquire == Some(Acquire::Deliver) && !h.assembly.filled.contains(*i)
        })?;
        Some(DeliveryRequest {
            host: id,
            window: window_of(h)?.0,
            pos: crate::geometry::WorldPointPx {
                x: mon.bounds.left as f32 + h.kin.pos[0],
                y: mon.bounds.top as f32 + h.kin.pos[1],
            },
            slot: slot as u8,
            blueprint: bid,
            host_tags: h.tags,
        })
    })
}

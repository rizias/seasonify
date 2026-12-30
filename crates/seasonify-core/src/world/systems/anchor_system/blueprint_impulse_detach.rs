use super::*;

pub(super) fn check_blueprint_impulse_detach(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    impulse_dip_s: f32,
    vel_px_s: [f32; 2],
) {
    let Some((host_def, filled)) = arena.get(host_id).map(|h| (h.def, h.assembly.filled)) else {
        return;
    };
    let Some(bp) = lookup_entity_blueprint(ctx, host_def) else {
        return;
    };
    for (idx, part) in bp.parts.iter().enumerate() {
        let Ok(pidx) = u8::try_from(idx) else {
            continue;
        };
        if breaks_at(bp, filled, idx, impulse_dip_s) {
            let cascade = part.cascade.unwrap_or(bp.cascade);
            detach_blueprint_subtree(arena, bp, host_id, Some(pidx), vel_px_s, cascade);
        }
    }
}

pub(crate) fn breaks_at(
    bp: &BlueprintDef,
    filled: crate::world::PartMask,
    index: usize,
    speed: f32,
) -> bool {
    let part = &bp.parts[index];
    if !filled.contains(index) || speed <= part.strength {
        return false;
    }
    let mut parent = part.parent.as_deref();
    for _ in 0..crate::world::MAX_BLUEPRINT_DEPTH {
        let Some(name) = parent else { break };
        let Some((idx, joint)) = bp.parts.iter().enumerate().find(|(_, p)| p.id == name) else {
            break;
        };
        if filled.contains(idx) && speed > joint.strength {
            return false;
        }
        parent = joint.parent.as_deref();
    }
    true
}

pub(super) fn lookup_entity_blueprint<'a>(
    ctx: &SystemTickCtx<'a>,
    def_id: EntityDefId,
) -> Option<&'a BlueprintDef> {
    let bid = ctx.registry.compiled_by_id(def_id)?.blueprint_id?;
    ctx.registry.blueprint(bid)
}

pub fn detach_blueprint_subtree(
    arena: &mut GenArena<EntityInstance>,
    bp: &BlueprintDef,
    host_id: EntityInstanceId,
    root_part: Option<u8>,
    impulse_vel: [f32; 2],
    cascade: bool,
) {
    if !cascade {
        if let Some(root) = root_part {
            retain_descendants(arena, bp, host_id, usize::from(root));
        } else if let Some(filled) = arena.get(host_id).map(|h| h.assembly.filled) {
            for idx in 0..bp.parts.len() {
                if breaks_at(bp, filled, idx, f32::INFINITY) {
                    retain_descendants(arena, bp, host_id, idx);
                }
            }
        }
    }
    let detach_mask = subtree_mask(bp, root_part, cascade);
    if let Some(host) = arena.get_mut(host_id) {
        for (idx, &drop_it) in detach_mask.iter().enumerate().take(bp.parts.len().min(256)) {
            if drop_it {
                host.assembly.filled.remove(idx);
            }
        }
    }

    for (_, ent) in arena.iter_mut() {
        let idx = usize::from(ent.assembly.parent_part);
        if ent.assembly.parent == Some(host_id) && idx < 256 && detach_mask[idx] {
            let Some(part) = bp.parts.get(idx) else {
                continue;
            };
            let fragile = part.fragile;
            ent.assembly.motion = ConstructionMotion::Loose { fragile };
            ent.assembly.parent = None;
            ent.anchor = Anchor::Free;
            ent.kin.grounded = false;
            ent.kin.vel = impulse_vel.map(|v| v * part.velocity_inheritance);
            ent.loco = LocomotionState::FALLING;
        }
    }
}

pub(crate) fn retain_descendants(
    arena: &mut GenArena<EntityInstance>,
    bp: &BlueprintDef,
    host: EntityInstanceId,
    root: usize,
) {
    let Some(part) = bp.parts.get(root) else {
        return;
    };
    let Some(owner) = arena.iter().find_map(|(id, e)| {
        (e.assembly.parent == Some(host) && usize::from(e.assembly.parent_part) == root)
            .then_some(id)
    }) else {
        return;
    };
    let Some(filled) = arena.get(host).map(|h| h.assembly.filled) else {
        return;
    };
    let subtree = subtree_mask(bp, Some(root as u8), true);
    let mut transferred = crate::world::PartMask::EMPTY;
    let mut remaining = filled;
    for (_, e) in arena
        .iter_mut()
        .filter(|(_, e)| e.assembly.parent == Some(host))
    {
        let socket = e.assembly.parent_part;
        let idx = usize::from(socket);
        if idx == root || !subtree[idx] || !filled.contains(idx) {
            continue;
        }
        let child = &bp.parts[idx];
        let [x, y] = child.socket.offset_dip;
        e.assembly.parent = Some(owner);
        e.anchor = Anchor::Socket {
            host: owner,
            socket,
        };
        e.loco = LocomotionState::Retained {
            offset_dip: [x - part.socket.offset_dip[0], y - part.socket.offset_dip[1]],
            resting: false,
        };
        e.assembly.motion = ConstructionMotion::Retained {
            fragile: child.fragile,
        };
        transferred.insert(idx);
        remaining.remove(idx);
    }
    if let Some(h) = arena.get_mut(host) {
        h.assembly.filled = remaining;
    }
    if let Some(p) = arena.get_mut(owner) {
        p.assembly.filled = transferred;
    }
}

pub(crate) fn sync_retained(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    scratch: &mut Vec<EntityInstanceId>,
) {
    scratch.clear();
    scratch.extend(arena.iter().filter_map(|(id, e)| {
        matches!(e.assembly.motion, ConstructionMotion::Retained { .. }).then_some(id)
    }));
    for &id in scratch.iter() {
        let Some(child) = arena.get(id) else { continue };
        let LocomotionState::Retained {
            offset_dip: [x, y], ..
        } = child.loco
        else {
            continue;
        };
        let Some(parent) = child.assembly.parent.and_then(|id| arena.get(id)) else {
            continue;
        };
        let Some(mon) = ctx.find_monitor(parent.monitor) else {
            continue;
        };
        let scale = monitor_dpi_scale(mon);
        let mut kin = parent.kin;
        let (sin, cos) = kin.rotation_rad.sin_cos();
        kin.pos[0] += (x * cos - y * sin) * scale;
        kin.pos[1] += (x * sin + y * cos) * scale;
        if let Some(child) = arena.get_mut(id) {
            child.monitor = mon.id;
            child.kin = kin;
            child.loco = LocomotionState::Retained {
                offset_dip: [x, y],
                resting: kin.grounded,
            };
        }
    }
}

pub(crate) fn subtree_mask(bp: &BlueprintDef, root_part: Option<u8>, cascade: bool) -> [bool; 256] {
    let mut detach_mask = [false; 256];
    match root_part {
        Some(p) => {
            detach_mask[usize::from(p)] = true;
            if cascade {
                mark_descendant_parts(bp, &mut detach_mask);
            }
        }
        None => {
            for flag in detach_mask.iter_mut().take(bp.parts.len().min(256)) {
                *flag = true;
            }
        }
    }

    detach_mask
}

fn mark_descendant_parts(bp: &BlueprintDef, mask: &mut [bool; 256]) {
    let count = bp.parts.len().min(256);
    for _pass in 0..crate::world::MAX_BLUEPRINT_DEPTH {
        let mut changed = false;
        for idx in 0..count {
            if mask[idx] {
                continue;
            }
            if let Some(pname) = bp.parts[idx].parent.as_deref()
                && let Some(pidx) = bp.parts.iter().position(|p| p.id == pname)
                && pidx < 256
                && mask[pidx]
            {
                mask[idx] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

pub fn resolve_socket_position(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    socket_idx: u8,
) -> Option<(MonitorInstanceId, [f32; 2])> {
    read_host_socket_world(ctx, arena, host_id, socket_idx, false)
}

pub(crate) fn socket_is_exposed(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    index: u8,
) -> bool {
    let Some(host) = arena.get(host_id) else {
        return false;
    };
    let Anchor::Surface { surface, .. } = host.anchor else {
        return true;
    };
    let Some((monitor, [x, y])) = resolve_socket_position(ctx, arena, host_id, index) else {
        return false;
    };
    let Some(mon) = ctx.find_monitor(monitor) else {
        return false;
    };
    let pos = crate::geometry::WorldPointPx {
        x: mon.bounds.left as f32 + x,
        y: mon.bounds.top as f32 + y,
    };
    let front = ctx
        .windows
        .iter()
        .take_while(|w| Some(w.id) != surface.window())
        .filter(|w| w.is_participating())
        .map(|w| w.geometry.visible_frame);
    !crate::world::socket::occluded_by_rects(pos, front)
}

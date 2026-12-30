use super::*;

pub(super) type Arena = GenArena<EntityInstance>;

pub(super) fn blueprint(
    reg: &ContentRegistry,
    ent: &EntityInstance,
) -> Option<crate::world::BlueprintId> {
    reg.compiled_by_id(ent.def)?.blueprint_id
}

pub(super) fn new_entity(
    arena: &mut Arena,
    def: &CompiledEntityDef,
    mon: MonitorInstanceId,
    seed: u64,
) -> Option<Id> {
    if arena.is_full() && def.flags.contains(EntityFlags::EVICTABLE) {
        return None;
    }
    let (_, victim) = arena.insertion_slot(EntityInstance::eviction_score)?;
    if let Some(victim) = victim {
        remove_entity_cleanly(arena, victim);
    }
    let mut ent = arena.spawn_instance(def, mon, seed, EntityFlags::FROM_PARENT);
    ent.kin.facing_right = true;
    arena.insert_entity(ent)
}

fn available_site(
    ctx: &SystemTickCtx<'_>,
    medium: crate::world::MediumId,
    min_depth: f32,
) -> Option<(MonitorInstanceId, WindowInstanceId, f32)> {
    for window in ctx.windows.iter().filter(|w| w.is_participating()) {
        for ledge in ctx
            .visible_ledges
            .iter()
            .filter(|l| l.surface == SurfaceKey::Window { id: window.id })
        {
            let Some(mon) = ctx.find_monitor(ledge.monitor) else {
                continue;
            };
            let width = (ledge.x_end - ledge.x_start) as f32;
            let s = monitor_dpi_scale(mon);
            if width < 160.0 * s || ledge.baseline_y <= mon.bounds.top + (58.0 * s) as i32 {
                continue;
            }
            let frame = window.geometry.visible_frame;
            let surface = SurfaceRef::WindowTop(window.id);
            let start = (ledge.x_start - frame.left) as f32;
            let preferred = start + 0.64 * width;
            let depth = ctx.cover.depth_dip(mon, surface, medium, [preferred; 2]);
            if depth > 0.0 && depth >= min_depth {
                return Some((mon.id, window.id, preferred));
            }
            if let Some(offset) = ctx
                .cover
                .covered_offsets(mon, surface, medium, min_depth)
                .filter(|&x| {
                    (start..start + width).contains(&x)
                        && (24.0 * s..=frame.width() as f32 - 24.0 * s).contains(&x)
                })
                .min_by(|a, b| (a - preferred).abs().total_cmp(&(b - preferred).abs()))
            {
                return Some((mon.id, window.id, offset));
            }
        }
    }
    None
}

fn spawn_hosts(ctx: &SystemTickCtx<'_>, arena: &mut Arena, topo: &TopologyState) {
    for def in ctx
        .registry
        .compiled()
        .iter()
        .filter(|c| c.blueprint_id.is_some())
    {
        let Some(bp) = def.blueprint_id.and_then(|id| ctx.registry.blueprint(id)) else {
            continue;
        };
        if !bp.parts.iter().any(|p| p.acquire.is_some())
            || ctx
                .registry
                .entity_by_id(def.def_id)
                .is_some_and(|e| e.spawn.rare.is_some())
            || !topo.entity_enabled(ctx.registry, def)
            || arena.iter().any(|(_, e)| e.def == def.def_id)
        {
            continue;
        }
        let Some((medium, min_depth)) = source_medium(ctx.registry, def.def_id) else {
            continue;
        };
        let Some((mid, win, offset_x)) = available_site(ctx, medium, min_depth) else {
            continue;
        };
        let Some(id) = new_entity(arena, def, mid, ctx.world_seed) else {
            continue;
        };
        if let Some(e) = arena.get_mut(id) {
            e.assembly.motion = Motion::Building;
            e.anchor = Anchor::Surface {
                surface: SurfaceRef::WindowTop(win),
                offset_x,
            };
        }
    }
}

pub(crate) fn step(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    topo: &TopologyState,
    commands: &mut WorldCommandBuffer,
    effects: &mut SystemSideEffects,
) {
    spawn_hosts(ctx, arena, topo);
    effects.id_scratch.clear();
    effects
        .id_scratch
        .extend(arena.iter().filter_map(|(id, e)| {
            (e.assembly.motion == Motion::Building
                && e.carried_by.is_none()
                && !e.is_respawning()
                && ctx.find_monitor(e.monitor).is_some())
            .then_some(id)
        }));
    for &id in &effects.id_scratch {
        advance_host(ctx, arena, topo, id, commands);
    }
    effects.id_scratch.clear();
    effects
        .id_scratch
        .extend(arena.iter().filter_map(|(id, e)| {
            (!matches!(e.assembly.motion, Motion::None | Motion::Building)
                && e.carried_by.is_none()
                && ctx.find_monitor(e.monitor).is_some())
            .then_some(id)
        }));
    for &id in &effects.id_scratch {
        advance_part(ctx, arena, id, commands, topo);
    }
    effects.id_scratch.clear();
}

pub(super) fn window_of(host: &EntityInstance) -> Option<(WindowInstanceId, f32)> {
    match host.anchor {
        Anchor::Surface {
            surface: SurfaceRef::WindowTop(w),
            offset_x,
        } => Some((w, offset_x)),
        _ => None,
    }
}

pub(super) fn advance_host(
    ctx: &SystemTickCtx<'_>,
    arena: &mut Arena,
    topo: &TopologyState,
    id: Id,
    commands: &mut WorldCommandBuffer,
) {
    let Some(host) = arena.get(id) else { return };
    let Some(bp) = blueprint(ctx.registry, host).and_then(|b| ctx.registry.blueprint(b)) else {
        return;
    };
    let Some((win, off)) = window_of(host) else {
        return;
    };
    let Some(mon) = ctx.find_monitor(host.monitor) else {
        return;
    };
    let Some(sample) = topo.window_motion(win).filter(|s| {
        s.participating
            && ctx
                .visible_ledges
                .iter()
                .any(|l| l.monitor == mon.id && l.surface == SurfaceKey::Window { id: win })
    }) else {
        release_parts(arena, bp, id, None, mon);
        if let Some(h) = arena.get_mut(id) {
            h.flags.insert(EntityFlags::RESPAWNING);
            h.life.ttl = ctx
                .registry
                .entity_by_id(h.def)
                .map(|d| d.spawn.respawn_delay_sec);
            h.anchor = Anchor::Free;
        }
        return;
    };
    let s = monitor_dpi_scale(mon);
    let offset = if host.assembly.filled.count() as usize == bp.parts.len() {
        off
    } else {
        off.clamp(
            24.0 * s,
            (sample.rect.width() as f32 - 24.0 * s).max(24.0 * s),
        )
    };
    if let Some(h) = arena.get_mut(id) {
        h.anchor = Anchor::Surface {
            surface: SurfaceRef::WindowTop(win),
            offset_x: offset,
        };
        h.kin.pos = [
            (sample.rect.left - mon.bounds.left) as f32 + offset,
            (sample.rect.top - mon.bounds.top) as f32,
        ];
        let mut clock = h.construction_clock();
        clock.cooldown -= ctx.dt_sec;
        clock.settle = (clock.settle - ctx.dt_sec).max(0.0);
        clock.wave = 0.0;
        h.loco = LocomotionState::Building(clock);
    }
    release_parts(arena, bp, id, Some(sample), mon);
    let Some(h) = arena.get_mut(id) else { return };
    if h.assembly_settle() > 0.0 {
        return;
    }
    if h.assembly.filled.count() as usize == bp.parts.len() {
        animate_completed(h, ctx, sample, bp);
    } else {
        acquire_next(ctx, arena, topo, id, bp, commands);
    }
}

fn interaction_time(h: &EntityInstance, reg: &ContentRegistry) -> Option<f32> {
    let active = h.brain.active?;
    let rule = reg
        .entity_by_id(h.def)?
        .behaviors
        .get(usize::from(active.rule))?;
    let clip = *reg
        .compiled_by_id(h.def)?
        .anim_slots
        .get(&crate::world::AnimSlot::Interact)?;
    if h.anim.clip != clip
        || !matches!(
            rule.action,
            crate::world::BehaviorAction::PlayClipInPlace { .. }
        )
    {
        return None;
    }
    let duration = reg.clip(clip)?.duration_sec;
    Some(active.elapsed * duration / duration.min(rule.max_duration_sec.max(0.01)))
}

fn animate_completed(
    h: &mut EntityInstance,
    ctx: &SystemTickCtx<'_>,
    window: &WindowMotionSample,
    bp: &BlueprintDef,
) {
    let mut clock = h.construction_clock();
    clock.wave = interaction_time(h, ctx.registry).unwrap_or_default();
    h.loco = LocomotionState::Building(clock);
    let Some(roam) = &bp.roam else { return };
    let Some((win, offset)) = window_of(h) else {
        return;
    };
    let t = h.life.stage_t;
    let phase = t.rem_euclid(roam.interval_sec);
    if phase >= roam.duration_sec {
        return;
    }
    let dir = if (t / roam.interval_sec).floor() as i32 % 2 == 0 {
        1.0
    } else {
        -1.0
    };
    let scale = ctx.dpi_scale_for(h.monitor);
    let radius = roam.radius_dip * scale;
    let dx = dir * roam.speed_dip_s * scale * ctx.dt_sec.min(roam.duration_sec - phase);
    let next = (offset + dx).clamp(radius, (window.rect.width() as f32 - radius).max(radius));
    h.kin.rotation_rad += (next - offset) / radius;
    h.kin.pos[0] += next - offset;
    h.anchor = Anchor::Surface {
        surface: SurfaceRef::WindowTop(win),
        offset_x: next,
    };
}

pub(super) fn part_def<'a>(
    reg: &'a ContentRegistry,
    topology: &TopologyState,
    part: &BlueprintPartDef,
) -> Option<&'a CompiledEntityDef> {
    reg.compiled().iter().find(|c| {
        matches!(c.locomotion, LocomotionSpec::Ballistic { .. })
            && topology.entity_enabled(reg, c)
            && part.accepts_tags.iter().any(|name| {
                reg.tags()
                    .lookup(name)
                    .is_some_and(|t| c.tag_mask.contains_tag(t))
            })
    })
}

pub(super) fn add_part(
    arena: &mut Arena,
    reg: &ContentRegistry,
    topology: &TopologyState,
    seed: u64,
    host: Id,
    slot: u8,
) -> Option<Id> {
    if arena.is_full() {
        return None;
    }
    let h = arena.get(host)?;
    let bp = reg.blueprint(blueprint(reg, h)?)?;
    let def = part_def(reg, topology, bp.parts.get(usize::from(slot))?)?;
    let (mon, pos) = (h.monitor, h.kin.pos);
    let id = new_entity(arena, def, mon, seed)?;
    let child = arena.get_mut(id)?;
    child.spawn_parent = Some(host);
    child.assembly.parent = Some(host);
    child.assembly.parent_part = slot;
    child.kin.pos = pos;
    child.flags.insert(EntityFlags::EVICTABLE);
    child.loco = LocomotionState::FALLING;
    Some(id)
}

pub(super) fn pending(arena: &Arena, host: Id, slot: u8) -> Option<Id> {
    arena.iter().find_map(|(id, e)| {
        (e.assembly.parent == Some(host) && e.assembly.parent_part == slot).then_some(id)
    })
}

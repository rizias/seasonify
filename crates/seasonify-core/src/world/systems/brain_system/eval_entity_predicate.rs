use super::*;

pub fn eval_entity_predicate(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    id: EntityInstanceId,
    pred: &TriggerPredicate,
) -> bool {
    match pred {
        TriggerPredicate::Always => true,
        TriggerPredicate::IdleFor { min_sec } => {
            arena.get(id).is_some_and(|e| e.brain.idle_sec >= *min_sec)
        }
        TriggerPredicate::CursorWithin {
            radius_dip,
            max_cursor_speed_dip_s,
        } => check_cursor_within(
            ctx,
            arena,
            topology,
            id,
            *radius_dip,
            *max_cursor_speed_dip_s,
        ),
        TriggerPredicate::WeatherMatches { styles, seasons } => {
            (styles.is_empty()
                || styles.iter().any(|w| {
                    w.matches_runtime(ctx.scene.weather_style, ctx.climate.effective_season)
                }))
                && (seasons.is_empty() || seasons.contains(&ctx.climate.effective_season))
        }
        TriggerPredicate::NearEntityWithTag {
            tag,
            radius_dip,
            requires_free_socket,
        } => check_near_entity_with_tag(
            ctx,
            arena,
            grid,
            id,
            tag,
            *radius_dip,
            *requires_free_socket,
        ),
        TriggerPredicate::EntityWithTagApproaching { tag, radius_dip } => {
            check_entity_approaching(ctx, arena, grid, id, tag, *radius_dip)
        }
        TriggerPredicate::SurfaceMediumAbove {
            medium,
            min_depth_dip,
        } => check_medium_above(ctx, arena, id, medium, *min_depth_dip),
        TriggerPredicate::HostWindowEvent { event } => arena
            .get(id)
            .is_some_and(|ent| ent.brain.host_events.matches(*event)),
        TriggerPredicate::TimeOfDay { phase } => match phase {
            DayNightPhase::Day => !ctx.climate.solar_is_night,
            DayNightPhase::Night => ctx.climate.solar_is_night,
        },
        TriggerPredicate::All { items } => items
            .iter()
            .all(|p| eval_entity_predicate(ctx, arena, grid, topology, id, p)),
        TriggerPredicate::Any { items } => items
            .iter()
            .any(|p| eval_entity_predicate(ctx, arena, grid, topology, id, p)),
        TriggerPredicate::Not { inner } => {
            !eval_entity_predicate(ctx, arena, grid, topology, id, inner)
        }
        other => eval_entity_state_predicate(ctx, arena, grid, id, other),
    }
}

fn eval_entity_state_predicate(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    id: EntityInstanceId,
    pred: &TriggerPredicate,
) -> bool {
    match pred {
        TriggerPredicate::StageIs { stage } => {
            let Some((def_id, st_idx)) = arena.get(id).map(|e| (e.def, e.life.stage)) else {
                return false;
            };
            ctx.registry
                .entity_by_id(def_id)
                .and_then(|d| d.lifecycle.as_ref())
                .and_then(|lc| lc.stages.get(usize::from(st_idx)))
                .is_some_and(|st| st.id == *stage)
        }
        TriggerPredicate::HasCharge { min } => {
            arena.get(id).is_some_and(|e| e.life.charges >= *min)
        }
        TriggerPredicate::HpBelow { fraction } => arena
            .get(id)
            .and_then(|ent| ctx.health_fraction(ent))
            .is_some_and(|hp| hp < *fraction),
        TriggerPredicate::HpAbove { fraction } => arena
            .get(id)
            .and_then(|ent| ctx.health_fraction(ent))
            .is_some_and(|hp| hp > *fraction),
        TriggerPredicate::Health {
            min_fraction,
            max_fraction,
        } => arena
            .get(id)
            .and_then(|ent| ctx.health_fraction(ent))
            .is_some_and(|hp| (*min_fraction..=*max_fraction).contains(&hp)),
        TriggerPredicate::Carrying { tag } => {
            let Some(carried_id) = arena.get(id).and_then(|e| e.carry) else {
                return false;
            };
            let Some(carried) = arena.get(carried_id) else {
                return false;
            };
            match tag {
                None => true,
                Some(t) => ctx
                    .registry
                    .tags()
                    .lookup(t)
                    .is_some_and(|tid| carried.tags.contains_tag(tid)),
            }
        }
        TriggerPredicate::AssemblyMissing { blueprint_tag } => {
            check_assembly_missing(ctx, arena, grid, id, blueprint_tag.as_deref())
        }
        TriggerPredicate::Chance { per_sec } => {
            let think_dt = ctx.dt_sec * (THINK_INTERVAL_TICKS as f32) * activity_rate(ctx.scene);
            arena
                .get_mut(id)
                .is_some_and(|e| e.rng.chance(*per_sec * think_dt))
        }
        _ => false,
    }
}

fn check_cursor_within(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    topology: &TopologyState,
    id: EntityInstanceId,
    radius_dip: f32,
    max_speed: Option<f32>,
) -> bool {
    if let Some(limit) = max_speed
        && topology.cursor_speed_dip_s > limit
    {
        return false;
    }
    let Some(ent) = arena.get(id) else {
        return false;
    };
    let Some(mon) = ctx.find_monitor(ent.monitor) else {
        return false;
    };
    let Some(cur) = topology.cursor_in_monitor(mon) else {
        return false;
    };
    let s = monitor_dpi_scale(mon);
    (cur.x - ent.kin.pos[0]).hypot(cur.y - ent.kin.pos[1]) <= radius_dip * s
}

fn check_near_entity_with_tag(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    id: EntityInstanceId,
    tag: &str,
    radius_dip: f32,
    req_socket: Option<SocketKind>,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    let Some(tid) = ctx.registry.tags().lookup(tag) else {
        return false;
    };
    let q = SpatialQuery {
        monitor: ent.monitor,
        origin_px: LocalPointPx {
            x: ent.kin.pos[0],
            y: ent.kin.pos[1],
        },
        radius_dip,
        tag_mask_or_id: u32::from(tid.0),
        dpi_scale: ctx.dpi_scale_for(ent.monitor),
        exclude: Some(id),
    };
    let Some(sock_kind) = req_socket else {
        return grid.query_any(q);
    };
    grid.query_any_where(q, |host| {
        find_free_socket_on_host(ctx, arena, host, sock_kind, ent.tags).is_some()
    })
}

pub(crate) fn find_free_socket_on_host(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    kind: SocketKind,
    guest_tags: TagMask,
) -> Option<u8> {
    let host = arena.get(host_id)?;
    let compiled = ctx.registry.compiled_by_id(host.def)?;
    (0..compiled.sockets.len())
        .filter_map(|idx| u8::try_from(idx).ok())
        .find(|&idx| socket_available(ctx, arena, host_id, idx, kind, guest_tags))
}

pub(crate) fn socket_available(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    host_id: EntityInstanceId,
    socket: u8,
    kind: SocketKind,
    guest_tags: TagMask,
) -> bool {
    let Some(host) = arena.get(host_id) else {
        return false;
    };
    let idx = usize::from(socket);
    let Some(sock) = ctx
        .registry
        .compiled_by_id(host.def)
        .and_then(|def| def.sockets.get(idx))
    else {
        return false;
    };
    sock.kind == kind
        && host.assembly.socket_occupancy[idx] < sock.capacity
        && (sock.accepts_mask.is_empty() || guest_tags.intersects(&sock.accepts_mask))
        && (kind != SocketKind::Cling || socket_is_exposed(ctx, arena, host_id, socket))
}

fn check_entity_approaching(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    id: EntityInstanceId,
    tag: &str,
    radius_dip: f32,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    let Some(tid) = ctx.registry.tags().lookup(tag) else {
        return false;
    };
    grid.query_approaching(SpatialQuery {
        monitor: ent.monitor,
        origin_px: LocalPointPx {
            x: ent.kin.pos[0],
            y: ent.kin.pos[1],
        },
        radius_dip,
        tag_mask_or_id: u32::from(tid.0),
        dpi_scale: ctx.dpi_scale_for(ent.monitor),
        exclude: Some(id),
    })
}

fn check_medium_above(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    medium: &str,
    min_depth_dip: f32,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    let span = if matches!(ent.loco, LocomotionState::Wheeled { .. }) {
        [
            0.0,
            ctx.find_monitor(ent.monitor)
                .map_or(0.0, |m| m.bounds.width() as f32),
        ]
    } else {
        [ent.kin.pos[0]; 2]
    };
    ctx.cover_depth_dip(ent.monitor, medium, span) >= min_depth_dip
}

fn check_assembly_missing(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    id: EntityInstanceId,
    blueprint_tag: Option<&str>,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    if blueprint_tag.is_none() && entity_has_missing_part(ctx, ent) {
        return true;
    }
    let Some(tag) = blueprint_tag else {
        return false;
    };
    let Some(tid) = ctx.registry.tags().lookup(tag) else {
        return false;
    };
    grid.query_any_where(
        SpatialQuery {
            monitor: ent.monitor,
            origin_px: LocalPointPx {
                x: ent.kin.pos[0],
                y: ent.kin.pos[1],
            },
            radius_dip: 1600.0,
            tag_mask_or_id: u32::from(tid.0),
            dpi_scale: ctx.dpi_scale_for(ent.monitor),
            exclude: Some(id),
        },
        |host| {
            arena
                .get(host)
                .is_some_and(|cand| entity_has_missing_part(ctx, cand))
        },
    )
}

fn entity_has_missing_part(ctx: &SystemTickCtx<'_>, ent: &EntityInstance) -> bool {
    let Some(bid) = ctx
        .registry
        .compiled_by_id(ent.def)
        .and_then(|c| c.blueprint_id)
    else {
        return false;
    };
    let Some(bp) = ctx.registry.blueprint(bid) else {
        return false;
    };
    (0..bp.parts.len()).any(|idx| !ent.assembly.filled.contains(idx))
}

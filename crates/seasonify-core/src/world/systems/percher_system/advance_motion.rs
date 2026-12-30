use super::*;

fn advance_motion(
    actor: &mut MovingPercher,
    index: usize,
    roll: MovementRoll,
    hazard: Option<(WorldPointPx, f32)>,
    pending_fg_target: &mut Option<WindowInstanceId>,
    state: &mut PerchStep<'_>,
) {
    let (_, stroll_roll, idle_roll, _) = roll;
    approach_hovered_span(actor, index, state);
    if advance_flight(actor, index, idle_roll, state) {
        return;
    }
    let Some((host_perch, curr_x)) = follow_support(actor, index, state) else {
        return;
    };
    if actor.locked_in_place {
        actor.stroll_target_x = None;
        actor.state = PerchActivity::Perched;
        actor.velocity = [0.0, 0.0];
        actor.idle_timer = actor.idle_timer.min(0.65);
        actor.world_pos = WorldPointPx {
            x: curr_x,
            y: host_perch.y,
        };
        return;
    }
    if try_evade_ground_hazard(actor, index, host_perch, curr_x, stroll_roll, hazard, state) {
        return;
    }
    if follow_cursor(actor, index, host_perch, curr_x, state) {
        return;
    }
    if excavate_part(actor, host_perch, curr_x, state) {
        return;
    }
    if start_excavation(actor, host_perch, curr_x, state) {
        return;
    }
    if follow_foreground(
        actor,
        index,
        host_perch,
        curr_x,
        stroll_roll,
        pending_fg_target,
        state,
    ) {
        return;
    }
    maintain_spacing(actor, index, host_perch, curr_x, state);
    if actor.sleep_at_night && state.ctx.night {
        actor.state = PerchActivity::Sleeping;
        actor.world_pos = WorldPointPx {
            x: curr_x,
            y: host_perch.y,
        };
        return;
    }
    wander(actor, index, host_perch, curr_x, roll, state);
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DeliveryEffects {
    pub(crate) delivered: Option<(crate::world::EntityInstanceId, u8)>,
    pub(crate) excavation: Option<(MonitorInstanceId, WindowInstanceId, WorldPointPx, f32)>,
}

fn active_delivery_matches(
    registry: &ContentRegistry,
    definition: &crate::world::EntityDef,
    carrier: &EntityInstance,
    needed: Option<DeliveryRequest>,
) -> bool {
    let Some(request) = needed else { return false };
    carrier
        .brain
        .active
        .and_then(|event| definition.behaviors.get(usize::from(event.rule)))
        .is_some_and(|rule| {
            super::super::assembly_system::accepts_delivery(
                registry,
                &rule.action,
                request.host_tags,
                request.blueprint,
                request.slot,
            )
        })
}

fn moving_percher(
    ent: &EntityInstance,
    ctx: &PerchContext<'_>,
    needed: Option<DeliveryRequest>,
) -> Option<MovingPercher> {
    let LocomotionState::Perching(motion) = ent.loco else {
        return None;
    };
    let def = ctx.registry.entity_by_id(ent.def)?;
    let LocomotionSpec::Percher {
        hop_speed_dip_s,
        flight_speed_dip_s,
        affected_by_wind,
        ground_gait,
        flight_style,
        ..
    } = def.locomotion
    else {
        return None;
    };
    let locked_in_place = ent.brain.active.is_some_and(|act| {
        matches!(act.phase, EventPhase::Perform | EventPhase::Transferring)
            && matches!(act.intent, MotionIntent::HoldInPlace)
    });
    Some(MovingPercher {
        motion,
        world_pos: world_position(ctx, ent.monitor, ent.kin.pos),
        velocity: ent.kin.vel,
        facing_right: ent.kin.facing_right,
        hop_speed: hop_speed_dip_s,
        flight_speed: flight_speed_dip_s,
        ground_gait,
        flight_style,
        locked_in_place,
        can_deliver: active_delivery_matches(ctx.registry, def, ent, needed),
        sleep_at_night: !def.tags.iter().any(|t| t == "nocturnal"),
        wind_factor: affected_by_wind,
    })
}

pub(crate) fn step_perchers(
    arena: &mut GenArena<EntityInstance>,
    scratch: &mut PerchScratch,
    ctx: &PerchContext<'_>,
    seed: u64,
    pending_fg: &mut Option<WindowInstanceId>,
    needed: Option<DeliveryRequest>,
    hazard: Option<(WorldPointPx, f32)>,
) -> DeliveryEffects {
    catch_falling_wearables(arena, ctx);
    collect_visible_perches(ctx, &mut scratch.spans);
    reconcile_population(arena, ctx, scratch, seed);
    let spans = &scratch.spans;
    let Some(&first) = spans.first() else {
        return DeliveryEffects::default();
    };
    let cursor = nearest_on_hovered_span(arena, ctx, spans);
    let ids = &mut scratch.ids;
    ids.clear();
    let mut delivering = false;
    let flock = arena
        .iter_mut()
        .filter(|(_, ent)| matches!(ent.loco, LocomotionState::Perching(_)));
    for (id, ent) in flock {
        let LocomotionState::Perching(motion) = &mut ent.loco else {
            continue;
        };
        if motion
            .delivery
            .is_some_and(|job| needed.is_none_or(|r| r.host != job.assembly || r.slot != job.slot))
        {
            motion.delivery = None;
        }
        delivering |= motion.delivery.is_some();
        ids.push(id);
    }
    let mut effects = DeliveryEffects::default();
    for (index, &id) in ids.iter().enumerate() {
        let Some(ent) = arena.get(id) else { continue };
        if ent.carried_by.is_some()
            || super::super::locomotion_system::has_directed_action(ctx.registry, ent)
        {
            continue;
        }
        let mut step = PerchStep {
            ctx,
            perches: spans,
            default_perch: first,
            nearest_cursor: cursor,
            needed_delivery: needed,
            assigned_delivery: delivering,
            arena,
            flock: ids,
            delivered_slot: None,
            dig_puff: None,
        };
        let Some(mut actor) = moving_percher(ent, ctx, needed) else {
            continue;
        };
        let mut rng = ent.rng;
        let roll = (
            rng.next_f32(),
            rng.range_f32(0.15, 0.85),
            rng.range_f32(1.6, 3.4),
            rng.next_u64() as usize % spans.len(),
        );
        if !actor.can_deliver {
            actor.delivery = None;
        }
        let was_delivering = actor.delivery;
        let docked = matches!(ent.anchor, crate::world::Anchor::Socket { .. });
        if (!docked && pending_fg.is_some()) || !follow_socket_intent(ent, &mut actor, ctx, &step) {
            advance_motion(&mut actor, index, roll, hazard, pending_fg, &mut step);
        }
        delivering = step.assigned_delivery;
        effects.delivered = step.delivered_slot.or(effects.delivered);
        effects.excavation = step.dig_puff.or(effects.excavation);
        let Some(ent) = arena.get_mut(id) else {
            continue;
        };
        ent.rng = rng;
        if was_delivering.is_some_and(|j| effects.delivered == Some((j.assembly, j.slot)))
            && let Some(act) = &mut ent.brain.active
        {
            act.phase = crate::world::EventPhase::Exit;
        }
        store_motion(ent, &actor, ctx);
    }
    effects
}

fn resolve_entity_head_world_pos(
    ent: &EntityInstance,
    ctx: &PerchContext<'_>,
) -> Option<(WorldPointPx, f32)> {
    let def = ctx.registry.entity_by_id(ent.def)?;
    let compiled = ctx.registry.compiled_by_id(ent.def)?;
    let VisualAssetRef::SpriteSheet {
        frame_w_px,
        frame_h_px,
        head_anchors: Some(anchors),
        ..
    } = &def.visual
    else {
        return None;
    };
    let pose = ent.anim.sample.evaluate(ctx.registry, compiled);
    let anchor = anchors.resolve(pose.sprite_row, pose.sprite_col)?;
    let mon = ctx.monitors.iter().find(|m| m.id == ent.monitor)?;
    let dpi = (mon.dpi.x as f32 / 96.0).clamp(0.5, 4.0);
    let base_scale = 0.5 * (def.scale_range[0] + def.scale_range[1]);
    let eff_scale = (base_scale * ent.genome.size_mul).clamp(0.2, 4.0) * dpi;
    let dw = f32::from(*frame_w_px) * eff_scale;
    let dh = f32::from(*frame_h_px) * eff_scale;
    let eff_u = if ent.kin.facing_right {
        anchor.u
    } else {
        1.0 - anchor.u
    };
    let fly_drop = if matches!(
        ent.loco,
        LocomotionState::Perching(m)
            if matches!(m.state, PerchActivity::Flying | PerchActivity::ToSocket)
    ) {
        0.24 * dh
    } else {
        0.0
    };
    let base = world_position(ctx, ent.monitor, ent.kin.pos);
    Some((
        WorldPointPx {
            x: base.x + (eff_u - 0.5) * dw,
            y: base.y + fly_drop + (anchor.v - 1.0) * dh,
        },
        dpi,
    ))
}

fn find_wearable_recipient(
    arena: &GenArena<EntityInstance>,
    ctx: &PerchContext<'_>,
    prop_id: crate::world::EntityInstanceId,
    prop_pos: WorldPointPx,
) -> Option<crate::world::EntityInstanceId> {
    for (ent_id, ent) in arena.iter() {
        if ent_id == prop_id || ent.worn_def.is_some() || ent.flags.contains(EntityFlags::EXITING) {
            continue;
        }
        let Some((head_pos, dpi)) = resolve_entity_head_world_pos(ent, ctx) else {
            continue;
        };
        if (prop_pos.x - head_pos.x).hypot(prop_pos.y - head_pos.y) <= 28.0 * dpi {
            return Some(ent_id);
        }
    }
    None
}

fn catch_falling_wearables(arena: &mut GenArena<EntityInstance>, ctx: &PerchContext<'_>) {
    let caught = arena.iter().find_map(|(prop_id, prop)| {
        let ballistic = !prop.flags.contains(EntityFlags::EXITING)
            && matches!(prop.loco, LocomotionState::Ballistic { .. });
        let wearable = ballistic
            && ctx
                .registry
                .compiled_by_id(prop.def)
                .is_some_and(|c| c.equip_label.is_some());
        if !wearable {
            return None;
        }
        let prop_pos = world_position(ctx, prop.monitor, prop.kin.pos);
        let recipient_id = find_wearable_recipient(arena, ctx, prop_id, prop_pos)?;
        Some((prop_id, recipient_id, prop.def))
    });
    if let Some((prop_id, recipient_id, prop_def)) = caught {
        if let Some(recipient) = arena.get_mut(recipient_id) {
            recipient.worn_def = Some(prop_def);
        }
        remove_entity_cleanly(arena, prop_id);
    }
}

fn follow_socket_intent(
    ent: &EntityInstance,
    actor: &mut MovingPercher,
    ctx: &PerchContext<'_>,
    step: &PerchStep<'_>,
) -> bool {
    if matches!(ent.anchor, crate::world::Anchor::Socket { .. }) {
        actor.flight = None;
        actor.state = if ctx.night && actor.sleep_at_night {
            PerchActivity::Sleeping
        } else {
            actor.anim_phase += ctx.dt * 2.2;
            PerchActivity::OnSocket
        };
        return true;
    }
    let link = ent
        .brain
        .active
        .filter(|act| act.socket.is_some() && act.phase == crate::world::EventPhase::Approach);
    let roaming = actor.state == PerchActivity::ToSocket
        || (actor.state == PerchActivity::Perched
            && actor.idle_timer < 0.7
            && actor.flight.is_none()
            && actor.stroll_target_x.is_none());
    if roaming
        && actor.delivery.is_none()
        && (step.needed_delivery.is_none() || step.assigned_delivery)
        && ctx.cursor.is_none()
        && let Some(crate::world::MotionIntent::MoveToPoint { target, .. }) =
            link.map(|act| act.intent)
    {
        let target = world_position(ctx, ent.monitor, target);
        let mut fl = match actor.flight {
            Some(fl) if (fl.target.x - target.x).hypot(fl.target.y - target.y) < 1.0 => fl,
            Some(_) => actor.retarget(target),
            None => actor.takeoff_arc(actor.world_pos, target, 42.0, 0.3),
        };
        fl.progress = (fl.progress + ctx.dt / fl.duration_sec).min(1.0);
        let (p, vx, vy) = fl.eval(fl.progress);
        actor.velocity = [vx, vy];
        actor.world_pos = clamp_to_desktop(
            ctx.monitors,
            p,
            ctx.blizzard_wind_vx * actor.wind_factor,
            fl.progress,
        );
        actor.facing_right = vx >= 0.0;
        actor.state = PerchActivity::ToSocket;
        actor.advance_wingbeat_phase(fl.progress, fl.duration_sec, ctx.dt);
        actor.flight = Some(fl);
        return true;
    }
    if matches!(
        actor.state,
        PerchActivity::ToSocket | PerchActivity::OnSocket
    ) {
        let dest = resolve_perch_span(step.perches, actor.window_id, actor.offset_x)
            .unwrap_or(step.default_perch);
        let x = clamp_in_perch(&dest, dest.win_left + actor.offset_x);
        let target = WorldPointPx { x, y: dest.y };
        actor.flight = Some(actor.retarget(target));
        actor.window_id = dest.window_id;
        actor.offset_x = x - dest.win_left;
        actor.state = PerchActivity::Flying;
    }
    false
}

use super::*;

pub(super) fn advance_active_behavior(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    def: &EntityDef,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let Some((mut act, def_id)) = arena.get(id).and_then(|e| Some((e.brain.active?, e.def))) else {
        return;
    };
    let Some(rule) = def.behaviors.get(usize::from(act.rule)) else {
        if let Some(e) = arena.get_mut(id) {
            e.brain.active = None;
        }
        return;
    };
    if env
        .ctx
        .registry
        .compiled_by_id(def_id)
        .and_then(|compiled| compiled.behaviors.get(usize::from(act.rule)))
        .and_then(|summary| summary.gate)
        .is_some_and(|gate| !env.topology.is_toggle_enabled(gate))
    {
        if let Some(ent) = arena.get_mut(id) {
            queue_socket_release(queues.commands, id, ent.monitor, ent.anchor, rule);
            ent.brain.active = None;
        }
        return;
    }
    let dt = env.ctx.dt_sec.clamp(0.0, 0.1);
    let prev_elapsed = act.elapsed;
    act.elapsed += dt;
    act.intent = MotionIntent::None;

    queues.commands.emitting_rule = Some(act.rule);
    let res = execute_behavior_step(env, arena, queues.commands, id, rule, &mut act);

    queues.commands.emitting_rule = None;
    let Some(origin) = arena
        .get(id)
        .map(|ent| EffectEmitOrigin::new(id, ent, act.target))
    else {
        return;
    };

    match res {
        ActionStepResult::Running => {
            let emits_tick = !matches!(rule.action, BehaviorAction::UseSocket { .. })
                || act.phase == EventPhase::Perform;
            if emits_tick
                && !rule.on_tick.is_empty()
                && ((prev_elapsed * 4.0).floor() as u32) < ((act.elapsed * 4.0).floor() as u32)
            {
                queues.commands.emitting_rule = Some(act.rule);
                finish_rule_effects(env, arena, id, &origin, &rule.on_tick, queues);
                queues.commands.emitting_rule = None;
            }
            if let Some(ent) = arena.get_mut(id) {
                ent.brain.active = Some(act);
            }
        }
        ActionStepResult::Succeeded => {
            if let Some(ent) = arena.get_mut(id) {
                ent.brain.cooldowns[usize::from(act.rule)] = rule.cooldown_sec.max(0.1);
                ent.brain.active = None;
            }
            queues.commands.emitting_rule = Some(act.rule);
            finish_rule_effects(env, arena, id, &origin, &rule.on_complete, queues);
            queues.commands.emitting_rule = None;
        }
        ActionStepResult::Failed => {
            if let Some(ent) = arena.get_mut(id) {
                ent.brain.cooldowns[usize::from(act.rule)] = rule.cooldown_sec.max(0.1);
                ent.brain.active = None;
            }
            finish_rule_effects(env, arena, id, &origin, &rule.on_fail, queues);
        }
    }
}

pub(super) fn finish_rule_effects(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    origin: &EffectEmitOrigin,
    effects_list: &[crate::world::types::BehaviorEffect],
    queues: &mut EffectQueues<'_>,
) {
    if effects_list.is_empty() {
        return;
    }
    let mut tag_delta = (TagMask::EMPTY, TagMask::EMPTY);
    queue_behavior_effects(
        env.ctx,
        origin,
        effects_list,
        env.grid,
        queues,
        &mut tag_delta,
    );
    if (!tag_delta.0.is_empty() || !tag_delta.1.is_empty())
        && let Some(ent) = arena.get_mut(id)
    {
        apply_local_self_deltas(ent, tag_delta);
    }
}

fn execute_behavior_step(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    rule: &BehaviorRuleDef,
    act: &mut ActiveEvent,
) -> ActionStepResult {
    let max_dur = rule.max_duration_sec.clamp(0.01, 600.0);
    match &rule.action {
        BehaviorAction::RoamSurface => {
            if act.elapsed >= max_dur.min(0.6) {
                ActionStepResult::Succeeded
            } else {
                ActionStepResult::Running
            }
        }
        BehaviorAction::ApproachAndInteract { .. } => {
            step_approach_interact(env, arena, id, act, rule)
        }
        BehaviorAction::ApproachCursorAndReact {
            clip,
            react_within_dip,
        } => step_approach_cursor(env, arena, id, act, clip, *react_within_dip, max_dur),
        BehaviorAction::EvadeCursor { exit_radius_dip } => {
            step_evade_cursor(env, arena, id, act, *exit_radius_dip, max_dur)
        }
        BehaviorAction::EvadeTags {
            threat_tags,
            exit_radius_dip,
            flee_mode,
            ..
        } => step_evade_tags(
            env,
            arena,
            id,
            act,
            (threat_tags, *exit_radius_dip, *flee_mode, max_dur),
        ),
        BehaviorAction::UseSocket {
            target_tag,
            socket_kind,
            max_travel_sec,
            dwell_sec,
            perform_clip,
            undock_mode,
        } => step_use_socket(
            env,
            arena,
            commands,
            id,
            act,
            (
                target_tag,
                *socket_kind,
                *max_travel_sec,
                *dwell_sec,
                perform_clip,
                *undock_mode,
            ),
        ),
        action @ BehaviorAction::TraverseAndClearMedium { .. } => {
            step_traverse_clear(env, arena, commands, id, action, act.elapsed, max_dur)
        }
        other => step_secondary_action(env, arena, commands, id, act, other, max_dur),
    }
}

fn step_approach_interact(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    rule: &BehaviorRuleDef,
) -> ActionStepResult {
    let BehaviorAction::ApproachAndInteract {
        target_tag,
        stop_dist_dip,
        clip,
        approach_clip,
        run,
        grounded_target,
        ..
    } = &rule.action
    else {
        return ActionStepResult::Failed;
    };
    let Some((mon_id, pos)) = arena.get(id).map(|e| (e.monitor, e.kin.pos)) else {
        return ActionStepResult::Failed;
    };
    if arena.get(id).is_some_and(|e| {
        matches!(&e.loco, LocomotionState::Perching(m)
        if m.flight.is_some() || m.delivery.is_some())
    }) {
        return ActionStepResult::Failed;
    }
    let s = env.ctx.dpi_scale_for(mon_id);

    let resolved = resolve_tracked_or_nearest_target(
        env,
        arena,
        id,
        act.target,
        target_tag,
        grounded_target.then_some(stop_dist_dip.max(4.0) * s),
    );
    let Some((target_id, target_pos)) = resolved else {
        return ActionStepResult::Failed;
    };
    act.target = Some(target_id);

    let dx = target_pos[0] - pos[0];
    let dy = target_pos[1] - pos[1];
    let dist = dx.hypot(dy);
    let reach = stop_dist_dip.max(4.0) * s;
    if *grounded_target
        && dx.abs() <= reach
        && arena.get(target_id).is_some_and(|t| !t.kin.grounded)
    {
        return ActionStepResult::Failed;
    }
    if dist <= reach {
        set_entity_clip_by_name(env.ctx, arena, id, clip);
        if let Some(ent) = arena.get_mut(id) {
            ent.kin.facing_right = dx >= 0.0;
            if let LocomotionState::Perching(m) = &mut ent.loco {
                m.state = crate::world::entity::perch::PerchActivity::Pecking;
                m.anim_phase = 0.0;
                m.idle_timer = 0.32;
            }
        }
        return ActionStepResult::Succeeded;
    }
    if act.elapsed >= rule.max_duration_sec {
        return ActionStepResult::Failed;
    }
    if let Some(name) = approach_clip {
        set_entity_clip_by_name(env.ctx, arena, id, name);
    }
    act.intent = MotionIntent::MoveToPoint {
        target: target_pos,
        run: *run,
        stop_dist_dip: 0.0,
    };
    ActionStepResult::Running
}

fn resolve_tracked_or_nearest_target(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    self_id: EntityInstanceId,
    tracked: Option<EntityInstanceId>,
    tag: &str,
    ground_reach: Option<f32>,
) -> Option<(EntityInstanceId, [f32; 2])> {
    let source = arena.get(self_id)?;
    let mon_id = source.monitor;
    let origin_pos = source.kin.pos;
    if let Some(tid) = tracked {
        if let Some(t) = arena.get(tid)
            && t.monitor == mon_id
            && t.is_targetable()
        {
            return Some((tid, t.kin.pos));
        }
        return None;
    }
    let tag_id = env.ctx.registry.tags().lookup(tag)?;
    let hit = env.grid.query_nearest_where(
        SpatialQuery {
            monitor: mon_id,
            origin_px: LocalPointPx {
                x: origin_pos[0],
                y: origin_pos[1],
            },
            radius_dip: 2400.0,
            tag_mask_or_id: u32::from(tag_id.0),
            dpi_scale: env.ctx.dpi_scale_for(mon_id),
            exclude: Some(self_id),
        },
        |hit| {
            arena.get(hit.id).is_some_and(|target| {
                target.is_targetable()
                    && ground_reach.is_none_or(|reach| {
                        target.kin.grounded && (origin_pos[1] - target.kin.pos[1]).abs() <= reach
                    })
            })
        },
    )?;
    Some((hit.id, [hit.pos_px.x, hit.pos_px.y]))
}

fn step_approach_cursor(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    clip: &str,
    react_within_dip: Option<f32>,
    max_dur: f32,
) -> ActionStepResult {
    let Some((mon_id, pos)) = arena.get(id).map(|e| (e.monitor, e.kin.pos)) else {
        return ActionStepResult::Failed;
    };
    let Some(mon) = env.ctx.find_monitor(mon_id) else {
        return ActionStepResult::Failed;
    };
    let Some(cpos) = env.topology.cursor_in_monitor(mon) else {
        return ActionStepResult::Failed;
    };
    let s = monitor_dpi_scale(mon);
    if (cpos.x - pos[0]).hypot(cpos.y - pos[1]) <= react_within_dip.unwrap_or(28.0) * s {
        set_entity_clip_by_name(env.ctx, arena, id, clip);
        if react_within_dip.is_some() && act.elapsed < max_dur {
            act.phase = EventPhase::Perform;
            act.intent = MotionIntent::WalkForward;
            return ActionStepResult::Running;
        }
        return ActionStepResult::Succeeded;
    }
    if act.phase == EventPhase::Perform {
        return ActionStepResult::Succeeded;
    }
    if act.elapsed >= max_dur {
        return ActionStepResult::Failed;
    }
    act.intent = MotionIntent::MoveToPoint {
        target: [cpos.x, cpos.y],
        run: true,
        stop_dist_dip: 24.0,
    };
    ActionStepResult::Running
}

fn step_evade_cursor(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    exit_radius_dip: f32,
    max_dur: f32,
) -> ActionStepResult {
    let Some(ent) = arena.get(id) else {
        return ActionStepResult::Failed;
    };
    let Some(mon) = env.ctx.find_monitor(ent.monitor) else {
        return ActionStepResult::Failed;
    };
    let Some(cursor) = env.topology.cursor_in_monitor(mon) else {
        return ActionStepResult::Succeeded;
    };
    let distance = (ent.kin.pos[0] - cursor.x).hypot(ent.kin.pos[1] - cursor.y);
    if distance >= exit_radius_dip * monitor_dpi_scale(mon) || act.elapsed >= max_dur {
        return ActionStepResult::Succeeded;
    }
    act.intent = MotionIntent::FleeFrom {
        threat_pos: [cursor.x, cursor.y],
        run: true,
    };
    ActionStepResult::Running
}

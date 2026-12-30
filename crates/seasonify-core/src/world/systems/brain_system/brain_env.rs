use super::*;

pub(super) const THINK_INTERVAL_TICKS: u64 = 6;

#[derive(Clone, Copy)]
pub(super) struct BrainEnv<'a> {
    pub(super) ctx: &'a SystemTickCtx<'a>,
    pub(super) grid: &'a FlatSpatialGrid,
    pub(super) topology: &'a TopologyState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionStepResult {
    Running,
    Succeeded,
    Failed,
}

pub fn brain_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    commands: &mut WorldCommandBuffer,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        if ent.has_brain()
            && ent.carried_by.is_none()
            && ent.life.hp > 0.0
            && !ent.flags.contains(EntityFlags::EXITING)
            && ctx.find_monitor(ent.monitor).is_some()
        {
            effects.id_scratch.push(id);
        }
    }

    let env = BrainEnv {
        ctx,
        grid,
        topology,
    };
    let mut queues = EffectQueues {
        commands,
        topology,
        particles: &mut effects.particles,
    };
    for idx in 0..effects.id_scratch.len() {
        let id = effects.id_scratch[idx];
        step_entity_brain(env, arena, &mut queues, id);
    }
    effects.id_scratch.clear();
}

fn step_entity_brain(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let Some(ent) = arena.get(id) else {
        return;
    };
    if (matches!(ent.anchor, Anchor::Socket { .. }) || ent.carry.is_some())
        && !queues.commands.can_queue_cleanup(ent.monitor)
    {
        return;
    }
    let Some(def) = env.ctx.registry.entity_by_id(ent.def) else {
        return;
    };
    if def.behaviors.is_empty() {
        return;
    }

    tick_entity_cooldowns_and_check_cmd_failure(env, arena, def, queues, id);

    let awaiting_transfer = arena
        .get(id)
        .and_then(|e| e.brain.active)
        .is_some_and(|act| act.phase == EventPhase::Transferring);
    if !awaiting_transfer && should_evaluate_triggers(env, arena, id) {
        try_select_or_preempt_rule(env, arena, def, queues, id);
    }

    advance_active_behavior(env, arena, def, queues, id);
}

fn tick_entity_cooldowns_and_check_cmd_failure(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    def: &EntityDef,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let Some(ent) = arena.get_mut(id) else { return };
    let dt = env.ctx.dt_sec.clamp(0.0, 0.1) * activity_rate(env.ctx.scene);
    for cd in ent.brain.cooldowns.iter_mut().take(def.behaviors.len()) {
        if *cd > 0.0 {
            *cd = (*cd - dt).max(0.0);
        }
    }
    if !std::mem::take(&mut ent.brain.last_command_failed) {
        return;
    }
    let Some(rule_id) = ent
        .brain
        .failed_rule
        .take()
        .or_else(|| ent.brain.active.map(|a| a.rule))
    else {
        return;
    };
    let Some(rule) = def.behaviors.get(usize::from(rule_id)) else {
        return;
    };
    let target = if ent.brain.active.is_some_and(|a| a.rule == rule_id) {
        queue_socket_release(queues.commands, id, ent.monitor, ent.anchor, rule);
        ent.brain.active.take().and_then(|a| a.target)
    } else {
        None
    };
    ent.brain.cooldowns[usize::from(rule_id)] = rule.cooldown_sec.max(0.1);
    let origin = EffectEmitOrigin::new(id, ent, target);
    finish_rule_effects(env, arena, id, &origin, &rule.on_fail, queues);
}

pub(super) fn activity_rate(scene: &crate::config::EditablePreset) -> f32 {
    (35.0 + f32::from(scene.creature_liveliness_pct)) / 100.0
}

fn should_evaluate_triggers(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    let hev = ent.brain.host_events;
    let reactive_window_event = hev.minimized || hev.shaken || hev.dragged || hev.closed;
    if ent.life.age_sec <= f64::from(env.ctx.dt_sec) + 1e-4
        || reactive_window_event
        || env.topology.cursor_changed
    {
        return true;
    }
    let phase = u64::from(ent.brain.think_phase) % THINK_INTERVAL_TICKS;
    (env.ctx.tick_index % THINK_INTERVAL_TICKS) == phase
}

fn try_select_or_preempt_rule(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    def: &EntityDef,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let Some(compiled) = arena
        .get(id)
        .and_then(|e| env.ctx.registry.compiled_by_id(e.def))
    else {
        return;
    };
    let stage_mask = arena
        .get(id)
        .and_then(|e| compiled.stages.get(usize::from(e.life.stage)))
        .map_or(u64::MAX, |st| st.behaviors_mask);

    let (active_ctx, has_active) = build_active_eval_ctx(arena, def, id);
    let reactive_only = has_reactive_only_gate(env, arena, id);

    let mut best: Option<(u8, u8)> = None;
    for r_idx in 0..def.behaviors.len() {
        if (stage_mask & (1u64 << r_idx)) == 0
            || compiled.behaviors[r_idx]
                .gate
                .is_some_and(|gate| !env.topology.is_toggle_enabled(gate))
        {
            continue;
        }
        let rule = &def.behaviors[r_idx];
        if reactive_only && PriorityBand::from_priority(rule.priority) == PriorityBand::Goal {
            continue;
        }
        let cd = arena.get(id).map_or(1.0, |e| e.brain.cooldowns[r_idx]);
        if cd > 0.0
            || (has_active && !BehaviorEvaluator::can_preempt(active_ctx, rule.priority))
            || arena
                .get(id)
                .is_some_and(|ent| surface_action_at_goal(ent, &rule.action))
        {
            continue;
        }
        if eval_entity_predicate(env.ctx, arena, env.grid, env.topology, id, &rule.when)
            && best.is_none_or(|(_, best_p)| rule.priority > best_p)
            && let Ok(r_u8) = u8::try_from(r_idx)
        {
            best = Some((r_u8, rule.priority));
        }
    }

    if let Some((win_rule, _)) = best {
        activate_winning_rule(env, arena, def, queues, id, win_rule);
    }
}

fn build_active_eval_ctx(
    arena: &GenArena<EntityInstance>,
    def: &EntityDef,
    id: EntityInstanceId,
) -> (RuleEvalContext, bool) {
    let Some(act) = arena.get(id).and_then(|e| e.brain.active) else {
        return (
            RuleEvalContext {
                active_priority: 0,
                active_interruptible: true,
                is_evading: false,
            },
            false,
        );
    };
    let Some(rule) = def.behaviors.get(usize::from(act.rule)) else {
        return (
            RuleEvalContext {
                active_priority: 0,
                active_interruptible: true,
                is_evading: false,
            },
            false,
        );
    };
    (
        RuleEvalContext {
            active_priority: rule.priority,
            active_interruptible: rule.interruptible,
            is_evading: matches!(
                rule.action,
                BehaviorAction::EvadeTags { .. } | BehaviorAction::EvadeCursor { .. }
            ),
        },
        true,
    )
}

fn has_reactive_only_gate(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    if ent.life.age_sec <= 1e-6 {
        return false;
    }
    let phase = u64::from(ent.brain.think_phase) % THINK_INTERVAL_TICKS;
    (env.ctx.tick_index % THINK_INTERVAL_TICKS) != phase
}

fn activate_winning_rule(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    def: &EntityDef,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    win_rule: u8,
) {
    let mut aborted: Option<(ActiveEvent, EffectEmitOrigin)> = None;
    if let Some(ent) = arena.get_mut(id) {
        if let Some(prev) = ent.brain.active.take() {
            if let Some(prule) = def.behaviors.get(usize::from(prev.rule)) {
                ent.brain.cooldowns[usize::from(prev.rule)] = prule.cooldown_sec.max(0.1);
            }
            let origin = EffectEmitOrigin::new(id, ent, prev.target);
            aborted = Some((prev, origin));
        }
        ent.brain.active = Some(ActiveEvent {
            rule: win_rule,
            phase: EventPhase::Approach,
            elapsed: 0.0,
            target: None,
            socket: None,
            intent: MotionIntent::None,
        });
    }

    if let Some((prev, origin)) = aborted
        && let Some(prule) = def.behaviors.get(usize::from(prev.rule))
    {
        queue_socket_release(queues.commands, id, origin.monitor, origin.anchor, prule);
        finish_rule_effects(env, arena, id, &origin, &prule.on_fail, queues);
    }
}

pub(super) fn queue_socket_release(
    commands: &mut WorldCommandBuffer,
    guest: EntityInstanceId,
    monitor: MonitorInstanceId,
    anchor: Anchor,
    rule: &BehaviorRuleDef,
) {
    if matches!(rule.action, BehaviorAction::UseSocket { .. })
        && let Anchor::Socket { host, socket } = anchor
    {
        commands.push_for(
            monitor,
            WorldCommand::ReleaseSocket {
                guest,
                host,
                socket,
            },
        );
    }
}

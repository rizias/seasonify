use crate::world::entity::{EntityInstance, TagMask, WorldCommandBuffer};
use crate::world::gen_arena::{FlatSpatialGrid, GenArena};
use crate::world::types::{BehaviorEffect, EntityInstanceId, StageCondition};

use super::brain_system::eval_entity_predicate;
use super::command_system::{
    EffectEmitOrigin, EffectQueues, apply_detach, apply_local_self_deltas, queue_behavior_effects,
    visit_detach_parts,
};
use super::system_ctx::{
    SystemSideEffects, SystemTickCtx, TopologyState, apply_stage_tag_delta, monitor_dpi_scale,
    remove_entity_cleanly,
};

pub fn lifecycle_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    commands: &mut WorldCommandBuffer,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        if ctx.find_monitor(ent.monitor).is_some() {
            effects.id_scratch.push(id);
        }
    }

    let mut queues = EffectQueues {
        commands,
        topology,
        particles: &mut effects.particles,
    };
    for idx in 0..effects.id_scratch.len() {
        let id = effects.id_scratch[idx];
        step_entity_lifecycle(ctx, arena, grid, &mut queues, id);
    }
    effects.id_scratch.clear();
}

fn step_entity_lifecycle(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let dt = ctx.dt_sec.clamp(0.0, 0.1);
    let Some(def_id) = arena.get(id).map(|e| e.def) else {
        return;
    };
    let Some(compiled) = ctx.registry.compiled_by_id(def_id) else {
        return;
    };

    if let Some(ent) = arena.get_mut(id).filter(|e| e.is_respawning()) {
        if let Some(timer) = &mut ent.life.ttl {
            *timer -= dt;
            if *timer <= 0.0 {
                let _ = remove_entity_cleanly(arena, id);
            }
        }
        return;
    }
    let mut ttl_expired = false;
    let mut died_by_hp = false;
    if let Some(ent) = arena.get_mut(id) {
        ent.life.age_sec += f64::from(dt);
        ent.life.stage_t += dt * stage_clock_rate(ctx, ent);

        if compiled.max_charges > 0
            && ent.life.charges < compiled.max_charges
            && compiled.charge_regrow_sec > 0.0
        {
            ent.life.charge_t += dt;
            if ent.life.charge_t >= compiled.charge_regrow_sec {
                ent.life.charge_t -= compiled.charge_regrow_sec;
                ent.life.charges = ent.life.charges.saturating_add(1);
            }
        }

        if let Some(ttl) = &mut ent.life.ttl {
            *ttl -= dt;
            if *ttl <= 0.0 {
                ttl_expired = true;
            }
        }

        if let Some(max_hp) = compiled.max_hp {
            if ent.life.hp <= 0.0 {
                died_by_hp = true;
            } else if compiled.hp_regen_per_sec > 0.0 {
                ent.life.hp = (ent.life.hp + compiled.hp_regen_per_sec * dt).min(max_hp);
            }
        }
    }

    if died_by_hp {
        handle_entity_death(ctx, arena, grid, queues, id, def_id);
        return;
    }
    if ttl_expired {
        super::spawn_system::finish_removal(ctx, arena, id);
        return;
    }

    evaluate_stage_transition(ctx, arena, grid, queues, id, def_id);
}

fn stage_clock_rate(ctx: &SystemTickCtx<'_>, ent: &EntityInstance) -> f32 {
    let Some(boost) = ctx
        .registry
        .entity_by_id(ent.def)
        .and_then(|d| d.lifecycle.as_ref()?.stage_rate_in_medium.as_ref())
    else {
        return 1.0;
    };
    let depth = match &boost.medium {
        crate::world::StageRateInput::Climate(crate::world::ClimateMetric::Moisture) => {
            ctx.cover.moisture_dip(ent.monitor)
        }
        crate::world::StageRateInput::Cover(name) => {
            ctx.cover_depth_dip(ent.monitor, name, [ent.kin.pos[0]; 2])
        }
    };
    if depth >= boost.min_depth_dip {
        boost.rate
    } else {
        1.0
    }
}

fn handle_entity_death(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    def_id: crate::world::types::EntityDefId,
) {
    if let Some(def) = ctx.registry.entity_by_id(def_id)
        && let Some(health) = &def.health
        && !health.on_death.is_empty()
        && let Some(ent) = arena.get(id)
    {
        let origin = EffectEmitOrigin::new(id, ent, None);
        let mut tag_delta = (TagMask::EMPTY, TagMask::EMPTY);
        for effect in &health.on_death {
            if let BehaviorEffect::DetachParts {
                part_ids,
                all,
                impulse_dip_s,
            } = effect
            {
                visit_detach_parts(
                    ctx,
                    &origin,
                    part_ids,
                    *all,
                    *impulse_dip_s,
                    |part, impulse| {
                        apply_detach(ctx, arena, None, id, part, impulse, true);
                    },
                );
            } else {
                queue_behavior_effects(
                    ctx,
                    &origin,
                    std::slice::from_ref(effect),
                    grid,
                    queues,
                    &mut tag_delta,
                );
            }
        }
    }
    let _ = remove_entity_cleanly(arena, id);
}

fn evaluate_stage_transition(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    def_id: crate::world::types::EntityDefId,
) {
    let Some(def) = ctx.registry.entity_by_id(def_id) else {
        return;
    };
    let Some(lc) = &def.lifecycle else {
        return;
    };
    let Some((cur_idx, stage_t)) = arena
        .get(id)
        .map(|e| (usize::from(e.life.stage), e.life.stage_t))
    else {
        return;
    };
    let Some(cur_stage) = lc.stages.get(cur_idx) else {
        return;
    };
    if stage_t < cur_stage.min_sec {
        return;
    }

    for tr in &cur_stage.next {
        if eval_stage_condition(
            ctx,
            arena,
            grid,
            queues.topology,
            id,
            cur_stage.min_sec,
            &tr.when,
        ) && let Some(dst_idx) = lc.stages.iter().position(|s| s.id == tr.to)
        {
            apply_stage_transition(ctx, arena, grid, queues, id, def_id, (dst_idx, &tr.effects));
            break;
        }
    }
}

fn eval_stage_condition(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    id: EntityInstanceId,
    stage_min_sec: f32,
    cond: &StageCondition,
) -> bool {
    match cond {
        StageCondition::Timer { sec } => {
            let threshold = sec.unwrap_or(stage_min_sec).max(0.0);
            arena.get(id).is_some_and(|e| e.life.stage_t >= threshold)
        }
        StageCondition::Night => ctx.climate.solar_is_night,
        StageCondition::Day => !ctx.climate.solar_is_night,
        StageCondition::Sandbox => ctx.climate.is_sandbox,
        StageCondition::Season { seasons, season } => {
            let cur = ctx.climate.effective_season;
            season.is_some_and(|s| s == cur) || (!seasons.is_empty() && seasons.contains(&cur))
        }
        StageCondition::Weather { styles } => {
            styles.is_empty()
                || styles.iter().any(|w| {
                    w.matches_runtime(ctx.scene.weather_style, ctx.climate.effective_season)
                })
        }
        StageCondition::WindAbove { dip_s } => ctx.climate.wind_vx_dip_s.abs() >= *dip_s,
        StageCondition::CursorPuff => check_cursor_puff(ctx, arena, topology, id),
        StageCondition::ToggleEnabled { toggle } => ctx
            .registry
            .toggle_id_for(toggle)
            .is_some_and(|gate| topology.is_toggle_enabled(gate)),
        StageCondition::AssemblyComplete => check_assembly_complete(ctx, arena, id),
        StageCondition::AssemblyBelow { count } => arena
            .get(id)
            .is_some_and(|e| e.assembly.filled.count() < u32::from(*count)),
        StageCondition::HpBelow { fraction } => arena
            .get(id)
            .and_then(|ent| ctx.health_fraction(ent))
            .is_some_and(|hp| hp < *fraction),
        StageCondition::Predicate { predicate } => {
            eval_entity_predicate(ctx, arena, grid, topology, id, predicate)
        }
        StageCondition::Any { items } => items
            .iter()
            .any(|c| eval_stage_condition(ctx, arena, grid, topology, id, stage_min_sec, c)),
        StageCondition::All { items } => items
            .iter()
            .all(|c| eval_stage_condition(ctx, arena, grid, topology, id, stage_min_sec, c)),
        StageCondition::Not { inner } => {
            !eval_stage_condition(ctx, arena, grid, topology, id, stage_min_sec, inner)
        }
    }
}

fn check_cursor_puff(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    topology: &TopologyState,
    id: EntityInstanceId,
) -> bool {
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
    (cur.x - ent.kin.pos[0]).hypot(cur.y - ent.kin.pos[1]) <= 36.0 * s
}

fn check_assembly_complete(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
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
    bp.parts
        .iter()
        .enumerate()
        .all(|(idx, p)| !p.required || ent.assembly.filled.contains(idx))
}

pub(super) fn apply_stage_transition(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    def_id: crate::world::types::EntityDefId,
    (next_idx, transition_effects): (usize, &[crate::world::BehaviorEffect]),
) {
    let Ok(next_u8) = u8::try_from(next_idx) else {
        return;
    };
    let Some(compiled) = ctx.registry.compiled_by_id(def_id) else {
        return;
    };
    let Some(st_summary) = compiled.stages.get(next_idx) else {
        return;
    };

    let origin = arena.get_mut(id).map(|ent| {
        ent.life.stage = next_u8;
        ent.life.stage_t = 0.0;
        ent.tags = apply_stage_tag_delta(ent.tags, st_summary.tags_add, st_summary.tags_remove);
        if let Some(cid) = st_summary.clip {
            ent.anim.clip = cid;
            ent.anim.t = 0.0;
        }
        EffectEmitOrigin::new(id, ent, None)
    });

    if let Some(orig) = origin
        && let Some(def) = ctx.registry.entity_by_id(def_id)
        && let Some(lc) = &def.lifecycle
        && let Some(st_def) = lc.stages.get(next_idx)
    {
        let mut tag_delta = (TagMask::EMPTY, TagMask::EMPTY);
        for effects in [transition_effects, &st_def.on_enter] {
            queue_behavior_effects(ctx, &orig, effects, grid, queues, &mut tag_delta);
        }
        if let Some(ent) = arena.get_mut(id) {
            apply_local_self_deltas(ent, tag_delta);
        }
    }

    if st_summary.despawn {
        let _ = remove_entity_cleanly(arena, id);
    }
}

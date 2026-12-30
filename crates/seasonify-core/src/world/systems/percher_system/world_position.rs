use super::*;

pub(super) fn world_position(
    ctx: &PerchContext<'_>,
    monitor: MonitorInstanceId,
    pos: [f32; 2],
) -> WorldPointPx {
    let owner = ctx
        .monitors
        .iter()
        .find(|m| m.id == monitor)
        .copied()
        .unwrap_or(ctx.monitors[0]);
    WorldPointPx {
        x: pos[0] + owner.bounds.left as f32,
        y: pos[1] + owner.bounds.top as f32,
    }
}

pub(super) fn store_motion(
    ent: &mut EntityInstance,
    actor: &MovingPercher,
    ctx: &PerchContext<'_>,
) {
    let pos = actor.world_pos;
    let owner = ctx
        .monitors
        .iter()
        .find(|m| {
            pos.x >= m.bounds.left as f32
                && pos.x < m.bounds.right as f32
                && pos.y >= m.bounds.top as f32
                && pos.y <= m.bounds.bottom as f32
        })
        .or_else(|| ctx.monitors.iter().find(|m| m.id == ent.monitor))
        .copied()
        .unwrap_or(ctx.monitors[0]);
    ent.monitor = owner.id;
    ent.kin.pos = [
        pos.x - owner.bounds.left as f32,
        pos.y - owner.bounds.top as f32,
    ];
    ent.kin.facing_right = actor.facing_right;
    ent.kin.grounded = actor.flight.is_none();
    ent.kin.vel = if ent.kin.grounded {
        [0.0; 2]
    } else {
        actor.velocity
    };
    if actor.state == PerchActivity::Perched && ent.brain.active.is_none() {
        ent.brain.idle_sec += ctx.dt;
    } else if actor.state != PerchActivity::Perched {
        ent.brain.idle_sec = 0.0;
    }
    ent.loco = LocomotionState::Perching(actor.motion);
}

fn plan_population(ctx: &PerchContext<'_>, scratch: &mut PerchScratch, capacity: usize) {
    let spans = &scratch.spans;
    let vacancies = &mut scratch.vacancies;
    vacancies.clear();
    vacancies.reserve(capacity);
    if spans.is_empty() {
        return;
    }
    if ctx.scene.composition.is_some() {
        plan_composed_population(ctx, scratch, capacity);
        return;
    }
    for &(mid, def) in ctx.roster {
        if let Some(count) = ctx.override_count(def) {
            let count = count.min(capacity - vacancies.len());
            vacancies.extend(std::iter::repeat_n(Some((mid, def)), count));
        }
    }
    for ordinal in vacancies.len()..ctx.count.min(capacity) {
        let mid = spans[ordinal % spans.len()].monitor;
        if let Some(def) = roster_member(ctx, mid, ordinal) {
            vacancies.push(Some((mid, def)));
        }
    }
}

fn plan_composed_population(ctx: &PerchContext<'_>, scratch: &mut PerchScratch, capacity: usize) {
    let spans = &scratch.spans;
    let vacancies = &mut scratch.vacancies;
    let eligible_count = ctx
        .monitors
        .iter()
        .filter(|m| spans.iter().any(|s| s.monitor == m.id))
        .count();
    if eligible_count == 0 {
        return;
    }
    for (i, &(_, def)) in ctx.roster.iter().enumerate() {
        if ctx.roster[..i].iter().any(|&(_, prev)| prev == def) {
            continue;
        }
        let Some((rule, seed_offset)) = ctx.composed_rule(def) else {
            continue;
        };
        for (rank, mon) in ctx
            .monitors
            .iter()
            .filter(|m| spans.iter().any(|s| s.monitor == m.id))
            .enumerate()
        {
            let count = match rule {
                crate::config::PopulationRule::Desktop { count } => {
                    crate::world::systems::spawn_system::desktop_monitor_share(
                        usize::from(count),
                        rank,
                        eligible_count,
                        seed_offset,
                    )
                }
                crate::config::PopulationRule::PerMonitor { count } => usize::from(count),
                crate::config::PopulationRule::Off | crate::config::PopulationRule::Auto => 0,
            };
            let clamped = count.min(capacity.saturating_sub(vacancies.len()));
            vacancies.extend(std::iter::repeat_n(Some((mon.id, def)), clamped));
        }
    }
    let target_total = vacancies.len().saturating_add(ctx.count).min(capacity);
    let mut auto_ord = 0usize;
    let mut misses = 0usize;
    while vacancies.len() < target_total && misses < spans.len() {
        let mid = spans[auto_ord % spans.len()].monitor;
        if let Some(def) = roster_member(ctx, mid, auto_ord) {
            vacancies.push(Some((mid, def)));
            misses = 0;
        } else {
            misses += 1;
        }
        auto_ord += 1;
    }
}

fn reconcile_members(
    arena: &mut GenArena<EntityInstance>,
    ctx: &PerchContext<'_>,
    scratch: &mut PerchScratch,
) {
    let vacancies = &mut scratch.vacancies;
    scratch.retained.clear();
    scratch.ids.clear();
    scratch.free_perches.clear();
    scratch.free_perches.reserve(arena.capacity());
    scratch.retained.reserve(arena.capacity());
    scratch.ids.reserve(arena.capacity());
    let current = arena
        .iter()
        .filter(|(_, ent)| matches!(ent.loco, LocomotionState::Perching(_)));
    for (id, ent) in current {
        let def_in_roster = ctx.roster.iter().any(|&(_, def)| def == ent.def);
        if def_in_roster {
            let fixed = ctx.override_count(ent.def).is_some();
            let mut slot = vacancies
                .iter()
                .position(|c| c.is_some_and(|(mid, def)| def == ent.def && mid == ent.monitor))
                .or_else(|| {
                    vacancies
                        .iter()
                        .position(|c| c.is_some_and(|(_, def)| def == ent.def))
                });
            if !fixed
                && slot.is_none()
                && (!ctx.solar_phase_changed || !scratch.retained.contains(&ent.def))
            {
                slot = vacancies
                    .iter()
                    .rposition(|v| v.is_some_and(|(_, def)| ctx.override_count(def).is_none()));
            }
            if let Some(idx) = slot {
                vacancies[idx] = None;
                scratch.retained.push(ent.def);
                continue;
            }
        }
        if ent.carried_by.is_some() || ent.flags.contains(EntityFlags::EXITING) {
            continue;
        }
        scratch.ids.push(id);
        if let LocomotionState::Perching(motion) = ent.loco {
            scratch
                .free_perches
                .push((motion.window_id, motion.offset_x));
        }
    }
    for id in scratch.ids.drain(..).rev() {
        remove_entity_cleanly(arena, id);
    }
}

pub(super) fn reconcile_population(
    arena: &mut GenArena<EntityInstance>,
    ctx: &PerchContext<'_>,
    scratch: &mut PerchScratch,
    seed: u64,
) {
    plan_population(ctx, scratch, arena.capacity());
    reconcile_members(arena, ctx, scratch);
    let spans = &scratch.spans;
    let mut available = scratch.free_perches.iter().copied();
    for (ordinal, vacancy) in scratch.vacancies.iter().enumerate() {
        let Some((mid, id)) = *vacancy else { continue };
        let Some(compiled) = ctx.registry.compiled_by_id(id) else {
            continue;
        };
        if arena.is_full() && compiled.flags.contains(EntityFlags::EVICTABLE) {
            continue;
        }
        let Some((_, victim)) = arena.insertion_slot(EntityInstance::eviction_score) else {
            break;
        };
        let mut fallback = spans[ordinal % spans.len()];
        if fallback.monitor != mid
            && let Some(span) = spans.iter().find(|s| s.monitor == mid)
        {
            fallback = *span;
        }
        let (p, x) = available
            .next()
            .and_then(|(window, offset)| {
                let span = resolve_perch_span(spans, window, offset)?;
                (span.monitor == fallback.monitor).then_some((span, span.win_left + offset))
            })
            .unwrap_or_else(|| {
                let frac = if ordinal < SPAWN_FRACS.len() {
                    SPAWN_FRACS[ordinal]
                } else {
                    (ordinal as f32 * 0.618_034).fract() * 0.88 + 0.06
                };
                (
                    fallback,
                    fallback.span_start + (fallback.span_end - fallback.span_start) * frac,
                )
            });
        let x = clamp_in_perch(&p, x);
        let Some(mon) = ctx.monitors.iter().find(|m| m.id == p.monitor) else {
            continue;
        };
        let mut ent = arena.spawn_instance(compiled, mon.id, seed, EntityFlags::NONE);
        ent.loco = LocomotionState::Perching(PerchMotion {
            window_id: p.window_id,
            offset_x: x - p.win_left,
            stroll_target_x: None,
            flight: None,
            state: PerchActivity::Perched,
            anim_phase: ordinal as f32 * 1.1,
            idle_timer: 2.2 + ordinal as f32 * 0.9,
            delivery: None,
        });
        ent.kin.pos = [x - mon.bounds.left as f32, p.y - mon.bounds.top as f32];
        ent.kin.facing_right = ordinal.is_multiple_of(2);
        if let Some(victim) = victim {
            remove_entity_cleanly(arena, victim);
        }
        arena.insert_entity(ent);
    }
}

fn roster_member(
    ctx: &PerchContext<'_>,
    monitor: MonitorInstanceId,
    ordinal: usize,
) -> Option<EntityDefId> {
    let mut choices = ctx
        .roster
        .iter()
        .filter(|(mid, def)| *mid == monitor && ctx.override_count(*def).is_none());
    let index = ordinal.checked_rem(choices.clone().count())?;
    Some(choices.nth(index)?.1)
}

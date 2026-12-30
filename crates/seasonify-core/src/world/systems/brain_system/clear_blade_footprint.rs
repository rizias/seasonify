use super::*;

pub(super) fn clear_blade_footprint(
    ctx: &SystemTickCtx<'_>,
    commands: &mut WorldCommandBuffer,
    (id, owner): (EntityInstanceId, MonitorInstanceId),
    monitor: &crate::geometry::MonitorState,
    x: f32,
    medium: &str,
    (residual_dip, spray): (f32, &str),
) {
    let s = monitor_dpi_scale(monitor);
    let radius_dip = 5.0;
    let span = [x - radius_dip * s, x + radius_dip * s];
    if ctx.cover_depth_dip(monitor.id, medium, span) <= residual_dip {
        return;
    }
    let Some(mid) = ctx.registry.medium_id_for(medium) else {
        return;
    };
    let _ = commands.push_for(
        owner,
        WorldCommand::ModifyCover {
            source: Some(id),
            surface: SurfaceRef::TaskbarTop(monitor.id),
            medium_id: mid,
            center_x: x,
            radius_dip,
            change: crate::world::entity::CoverChange::ClearTo {
                residual_dip,
                spray: ctx.registry.particle_id_for(spray),
            },
        },
    );
}

pub(super) fn sweep_tagged_debris(
    env: BrainEnv<'_>,
    arena: &GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    sweep_tags: &[String],
) {
    let Some(ent) = arena.get(id) else { return };
    let (mon_id, pos) = (ent.monitor, ent.kin.pos);
    let s = env.ctx.dpi_scale_for(mon_id);
    if !sweep_tags.is_empty() {
        let mut mask = TagMask::EMPTY;
        for t in sweep_tags {
            if let Some(tid) = env.ctx.registry.tags().lookup(t) {
                mask.insert_tag(tid);
            }
        }
        env.grid.collect_within_mask(
            SpatialMaskQuery {
                monitor: mon_id,
                origin_px: LocalPointPx {
                    x: pos[0],
                    y: pos[1],
                },
                radius_dip: 32.0,
                mask,
                dpi_scale: s,
                exclude: Some(id),
            },
            &mut commands.hits,
        );
        for index in 0..commands.hits.len() {
            let d = commands.hits[index];
            if !arena.get(d.id).is_some_and(can_sweep) {
                continue;
            }
            let _ = commands.push_for(
                mon_id,
                WorldCommand::SweepDebris {
                    source: Some(id),
                    target: d.id,
                },
            );
        }
    }
}

pub(crate) fn can_sweep(ent: &EntityInstance) -> bool {
    ent.kin.grounded && !matches!(ent.anchor, Anchor::Socket { .. })
}

pub(super) fn surface_action_at_goal(ent: &EntityInstance, action: &BehaviorAction) -> bool {
    match action {
        BehaviorAction::BurrowIntoSurface { .. } => ent.loco.emerge_fraction() == Some(0.0),
        BehaviorAction::EmergeFromSurface { .. } => ent.loco.emerge_fraction() == Some(1.0),
        _ => false,
    }
}

fn step_surface_transition(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    clip: &str,
    (windup, max_dur): (f32, f32),
    emerging: bool,
) -> ActionStepResult {
    act.intent = MotionIntent::HoldInPlace;
    set_entity_clip_by_name(ctx, arena, id, clip);
    let Some(ent) = arena.get_mut(id) else {
        return ActionStepResult::Failed;
    };
    if act.elapsed < windup {
        return if act.elapsed >= max_dur {
            ActionStepResult::Failed
        } else {
            ActionStepResult::Running
        };
    }
    let (goal, rate, normal_duration) = if emerging {
        (1.0, 1.0, 0.55)
    } else {
        (0.0, -1.0, 0.4)
    };
    let duration = (max_dur - windup).clamp(0.01, normal_duration);
    let dt = ctx.dt_sec.min(act.elapsed - windup);
    let exposure = ent.loco.emerge_fraction().unwrap_or(1.0 - goal);
    let next = if act.elapsed >= max_dur {
        goal
    } else {
        (exposure + rate * dt / duration).clamp(0.0, 1.0)
    };
    ent.loco = LocomotionState::Crawling {
        burrowed: !emerging,
        emerge_frac: next,
        phase_t: act.elapsed,
    };
    if next == goal {
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Running
    }
}

pub(super) fn step_secondary_action(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    action: &BehaviorAction,
    max_dur: f32,
) -> ActionStepResult {
    match action {
        BehaviorAction::PlayClipInPlace { clip } => {
            if is_percher_airborne(arena, id) {
                return ActionStepResult::Failed;
            }
            act.phase = EventPhase::Perform;
            act.intent = MotionIntent::HoldInPlace;
            set_entity_clip_by_name(env.ctx, arena, id, clip);
            let dur = env
                .ctx
                .registry
                .clip_by_name(clip)
                .map_or(0.5, |(_, c)| c.duration_sec)
                .clamp(0.01, max_dur.max(0.01));
            if act.elapsed >= dur {
                ActionStepResult::Succeeded
            } else {
                ActionStepResult::Running
            }
        }
        BehaviorAction::EmergeFromSurface { clip, windup_sec } => {
            step_surface_transition(env.ctx, arena, id, act, clip, (*windup_sec, max_dur), true)
        }
        BehaviorAction::BurrowIntoSurface { clip, windup_sec } => {
            step_surface_transition(env.ctx, arena, id, act, clip, (*windup_sec, max_dur), false)
        }
        BehaviorAction::LeapToNearbyLedge => step_leap_to_ledge(env, arena, id, act, max_dur),
        BehaviorAction::RestInPlace {
            clip,
            min_sec,
            max_sec,
            wake_on,
        } => step_rest_in_place(
            env,
            arena,
            id,
            act,
            (clip, *min_sec, *max_sec, wake_on, max_dur),
        ),
        other => step_manipulator_or_tactical_action(env, arena, commands, id, act, other, max_dur),
    }
}

fn step_leap_to_ledge(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    max_dur: f32,
) -> ActionStepResult {
    let Some(mon_id) = arena
        .get(id)
        .filter(|e| !matches!(e.anchor, Anchor::Socket { .. }))
        .map(|e| e.monitor)
    else {
        return ActionStepResult::Failed;
    };
    let Some(mon) = env.ctx.find_monitor(mon_id) else {
        return ActionStepResult::Failed;
    };
    let target_win = env.ctx.windows.iter().find(|w| {
        w.is_participating()
            && !w.is_maximized_with_chrome
            && w.geometry.visible_frame.right > mon.bounds.left + 32
            && w.geometry.visible_frame.left < mon.bounds.right - 32
            && w.geometry.visible_frame.top > mon.bounds.top + 32
            && w.geometry.visible_frame.top < mon.bounds.bottom - 32
    });
    let Some(win) = target_win else {
        return ActionStepResult::Failed;
    };
    let r = win.geometry.visible_frame;
    let tx = (i32::midpoint(r.left, r.right) - mon.bounds.left) as f32;
    let ty = (r.top - mon.bounds.top) as f32;
    act.intent = MotionIntent::MoveToPoint {
        target: [tx, ty],
        run: true,
        stop_dist_dip: 12.0,
    };
    if act.elapsed >= 0.55_f32.min(max_dur) {
        if let Some(ent) = arena.get_mut(id) {
            ent.anchor = Anchor::Surface {
                surface: SurfaceRef::WindowTop(win.id),
                offset_x: (r.width() as f32) * 0.5,
            };
            ent.kin.pos = [tx, ty];
            ent.kin.grounded = true;
        }
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Running
    }
}

fn is_percher_airborne(arena: &GenArena<EntityInstance>, id: EntityInstanceId) -> bool {
    arena.get(id).is_some_and(|e| {
        matches!(
            e.loco,
            LocomotionState::Perching(m)
                if matches!(
                    m.state,
                    crate::world::entity::perch::PerchActivity::Flying
                        | crate::world::entity::perch::PerchActivity::ToSocket
                )
        )
    })
}

fn step_rest_in_place(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    (clip, min_sec, max_sec, wake_on, max_dur): (&str, f32, f32, &[TriggerPredicate], f32),
) -> ActionStepResult {
    if is_percher_airborne(arena, id) {
        return ActionStepResult::Failed;
    }
    act.phase = EventPhase::Perform;
    act.intent = MotionIntent::HoldInPlace;
    set_entity_clip_by_name(env.ctx, arena, id, clip);
    let woken = wake_on
        .iter()
        .any(|p| eval_entity_predicate(env.ctx, arena, env.grid, env.topology, id, p));
    if woken {
        return ActionStepResult::Succeeded;
    }
    let goal_dur = max_sec.max(min_sec).clamp(0.01, max_dur.max(0.01));
    if act.elapsed >= goal_dur {
        ActionStepResult::Succeeded
    } else {
        ActionStepResult::Running
    }
}

fn step_manipulator_or_tactical_action(
    env: BrainEnv<'_>,
    arena: &mut GenArena<EntityInstance>,
    commands: &mut WorldCommandBuffer,
    id: EntityInstanceId,
    act: &mut ActiveEvent,
    action: &BehaviorAction,
    max_dur: f32,
) -> ActionStepResult {
    match action {
        BehaviorAction::Carry {
            stop_dist_dip,
            clip,
            ..
        } => step_carry_action(
            env,
            arena,
            commands,
            id,
            act,
            (*stop_dist_dip, clip, max_dur),
        ),
        BehaviorAction::DropCarried { location } => {
            step_drop_carried(env, arena, commands, id, act, location, max_dur)
        }
        BehaviorAction::DeliverPart {
            part_tags,
            to_blueprint_tag,
            max_travel_sec,
        } => step_deliver_part(
            env,
            arena,
            commands,
            id,
            act,
            (part_tags, to_blueprint_tag, *max_travel_sec),
        ),
        BehaviorAction::SelfAssemble {
            part_tags,
            search_radius_dip,
        } => step_self_assemble(env, arena, commands, id, part_tags, *search_radius_dip),
        BehaviorAction::FireProjectile { .. } => {
            step_fire_projectile(env, arena, commands, id, act, action, max_dur)
        }
        BehaviorAction::FollowTarget { keep_dist_dip, .. } => {
            step_follow_target(env, arena, id, act, *keep_dist_dip, max_dur)
        }
        BehaviorAction::Patrol {
            waypoints,
            pause_sec,
        } => step_patrol(env, arena, id, act, waypoints, *pause_sec, max_dur),
        _ => ActionStepResult::Failed,
    }
}

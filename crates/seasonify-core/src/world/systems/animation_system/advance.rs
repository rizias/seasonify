use super::*;

pub fn animation_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    commands: &mut WorldCommandBuffer,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        if !ent.is_respawning() && ctx.find_monitor(ent.monitor).is_some() {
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
        step_entity_animation(ctx, arena, grid, &mut queues, id);
    }
    effects.id_scratch.clear();
}

fn has_explicit_approach_clip(ctx: &SystemTickCtx<'_>, ent: &EntityInstance, rule_idx: u8) -> bool {
    ctx.registry
        .entity_by_id(ent.def)
        .and_then(|def| def.behaviors.get(usize::from(rule_idx)))
        .is_some_and(|rule| {
            matches!(
                &rule.action,
                crate::world::BehaviorAction::ApproachAndInteract {
                    approach_clip: Some(_),
                    ..
                }
            )
        })
}

fn motion_drives_clip(ctx: &SystemTickCtx<'_>, ent: &EntityInstance) -> bool {
    let percher_drives_clip = matches!(
        ent.loco,
        LocomotionState::Perching(m)
            if matches!(
                m.state,
                crate::world::entity::perch::PerchActivity::Flying
                    | crate::world::entity::perch::PerchActivity::ToSocket
            ) || !ent.brain.active.is_some_and(|act| {
                matches!(act.phase, EventPhase::Perform | EventPhase::Transferring)
            })
    );
    percher_drives_clip
        || ent.brain.active.is_some_and(|act| {
            !matches!(act.phase, EventPhase::Perform | EventPhase::Transferring)
                && !has_explicit_approach_clip(ctx, ent, act.rule)
                && (act.socket.is_some()
                    || matches!(
                        act.phase,
                        EventPhase::Patrolling { .. } | EventPhase::Tracking
                    )
                    || matches!(
                        act.intent,
                        crate::world::MotionIntent::FleeFrom { .. }
                            | crate::world::MotionIntent::WalkForward
                            | crate::world::MotionIntent::MoveToPoint { .. }
                            | crate::world::MotionIntent::FollowEntity { .. }
                    ))
        })
}

fn update_clip_sample(
    ctx: &SystemTickCtx<'_>,
    compiled: &CompiledEntityDef,
    ent: &mut EntityInstance,
) -> (Option<ClipId>, f32, f32) {
    let cid = ent.anim.clip;
    let dt = ctx.dt_sec * ent.genome.tempo_mul;
    let Some(clip) = ctx.registry.clip(cid) else {
        ent.anim.sample = PoseSample::Idle {
            phase: ent.life.age_sec as f32 * 4.2 * ent.genome.tempo_mul,
        };
        return (None, 0.0, 0.0);
    };
    let (p_t, n_t, s_t) = entity_clip_clock(ent, dt, clip);
    ent.anim.t = n_t;
    let anchored = matches!(ent.loco, LocomotionState::Static)
        .then(|| (ent.life.charges, sway_displacement(ctx, compiled, ent)));
    ent.anim.sample = PoseSample::Clip {
        id: cid,
        time: s_t,
        travel: match ent.loco {
            LocomotionState::Wheeled {
                wheel_angle_rad, ..
            } => Some(wheel_angle_rad),
            _ => None,
        },
        emergence: ent.loco.emerge_fraction(),
        anchored,
    };
    (Some(cid), p_t, n_t)
}

fn step_entity_animation(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
) {
    let Some(def_id) = arena.get(id).map(|e| e.def) else {
        return;
    };
    let Some(compiled) = ctx.registry.compiled_by_id(def_id) else {
        return;
    };

    let (clip_id, prev_t, next_t) = {
        let Some(ent) = arena.get_mut(id) else {
            return;
        };
        let desired_slot = select_anim_slot(ent, compiled);
        ent.anim.slot = desired_slot;
        if (ent.brain.active.is_none() || motion_drives_clip(ctx, ent))
            && let Some(next_cid) = select_clip_for_entity(ent, compiled, desired_slot)
            && ent.anim.clip != next_cid
        {
            ent.anim.clip = next_cid;
            ent.anim.t = 0.0;
        }
        update_clip_sample(ctx, compiled, ent)
    };
    if (compiled.blueprint_id.is_some()
        || compiled.sockets.iter().any(|s| s.bone_index.is_some())
        || compiled.emitters.iter().any(|e| e.bone_index.is_some()))
        && let Some(ent) = arena.get_mut(id)
    {
        let pose = ent.anim.sample.evaluate(ctx.registry, compiled);
        ent.anim.bone_offsets = pose.bones.map(|bone| bone.offset_dip);
    }

    if let Some(cid) = clip_id
        && let Some(clip) = ctx.registry.clip(cid)
        && !clip.events.is_empty()
    {
        dispatch_crossed_cues(ctx, arena, grid, queues, id, clip, (prev_t, next_t));
    }
}

fn select_anim_slot(ent: &EntityInstance, compiled: &CompiledEntityDef) -> AnimSlot {
    if let LocomotionState::Perching(motion) = ent.loco {
        return motion.slot();
    }
    if let LocomotionState::Hopping {
        airborne, phase_t, ..
    } = ent.loco
        && let LocomotionSpec::Hopper { crouch_sec, .. } = compiled.locomotion
    {
        if ent
            .brain
            .active
            .is_some_and(|act| matches!(act.intent, crate::world::MotionIntent::HoldInPlace))
            && compiled.anim_slots.get(&AnimSlot::Sleep) == Some(&ent.anim.clip)
        {
            return AnimSlot::Sleep;
        }
        return if airborne {
            AnimSlot::Airborne
        } else if crouch_sec > 0.0 && phase_t <= crouch_sec {
            AnimSlot::Crouch
        } else {
            AnimSlot::Idle
        };
    }
    if let Some(act) = ent.brain.active
        && matches!(act.phase, EventPhase::Perform | EventPhase::Transferring)
    {
        return AnimSlot::Interact;
    }
    if !ent.kin.grounded
        && !matches!(
            ent.loco,
            LocomotionState::Ballistic { resting: true, .. } | LocomotionState::Static
        )
    {
        return AnimSlot::Airborne;
    }
    let speed = ent.kin.vel[0].hypot(ent.kin.vel[1]);
    if speed > 110.0 {
        AnimSlot::FastMove
    } else if speed > 2.0 {
        AnimSlot::Move
    } else {
        AnimSlot::Idle
    }
}

pub(crate) fn select_clip_for_entity(
    ent: &EntityInstance,
    compiled: &CompiledEntityDef,
    slot: AnimSlot,
) -> Option<ClipId> {
    if let Some(st) = compiled.stages.get(usize::from(ent.life.stage)) {
        if let Some(&cid) = st.anim_slots.get(&slot) {
            return Some(cid);
        }
        if let Some(cid) = st.clip {
            return Some(cid);
        }
    }
    compiled
        .anim_slots
        .get(&slot)
        .or_else(|| {
            matches!(slot, AnimSlot::FastMove | AnimSlot::Airborne)
                .then(|| compiled.anim_slots.get(&AnimSlot::Move))
                .flatten()
        })
        .or_else(|| compiled.anim_slots.get(&AnimSlot::Idle))
        .or_else(|| compiled.anim_slots.get(&AnimSlot::Move))
        .or_else(|| compiled.anim_slots.values().next())
        .copied()
}

fn entity_clip_clock(ent: &EntityInstance, dt: f32, clip: &AnimationClip) -> (f32, f32, f32) {
    use std::f32::consts::TAU;
    if let LocomotionState::Perching(motion) = &ent.loco
        && motion.anim_phase.is_finite()
    {
        let brain_perform_in_place = ent.brain.active.is_some_and(|act| {
            matches!(act.phase, EventPhase::Perform | EventPhase::Transferring)
                && !matches!(
                    motion.state,
                    crate::world::entity::perch::PerchActivity::Flying
                        | crate::world::entity::perch::PerchActivity::ToSocket
                )
        });
        if brain_perform_in_place {
            return advance_clip_clock(ent.anim.t, dt, clip);
        }
        let dur = clip.duration_sec.max(1e-4);
        let wrapped = (motion.anim_phase.rem_euclid(TAU) / TAU) * dur;
        let all_wave_driven = clip.events.is_empty()
            && clip.sprite_frames.is_empty()
            && !clip.bone_tracks.is_empty()
            && clip
                .bone_tracks
                .iter()
                .all(|track| track.wave.is_some() || track.keyframes.len() <= 1);
        let sample = if all_wave_driven {
            (motion.anim_phase / TAU) * dur
        } else {
            wrapped
        };
        return (ent.anim.t, wrapped, sample);
    }
    advance_clip_clock(ent.anim.t, dt, clip)
}

pub(crate) fn advance_clip_clock(prev_t: f32, dt: f32, clip: &AnimationClip) -> (f32, f32, f32) {
    let dur = clip.duration_sec.max(1e-4);
    if !dt.is_finite() || dt <= 0.0 {
        return (prev_t, prev_t, prev_t.clamp(0.0, dur));
    }
    match clip.loop_mode {
        LoopMode::Once => {
            let next = (prev_t + dt).min(dur);
            (prev_t, next, next)
        }
        LoopMode::Loop => {
            let next = prev_t + dt;
            let next = if next >= 0.0 && next < dur {
                next
            } else {
                next.rem_euclid(dur)
            };
            (prev_t, next, next)
        }
        LoopMode::PingPong => {
            let cycle = 2.0 * dur;
            let next = (prev_t + dt).rem_euclid(cycle);
            let sample = if next <= dur { next } else { cycle - next };
            (prev_t, next, sample.clamp(0.0, dur))
        }
    }
}

fn sway_displacement(
    ctx: &SystemTickCtx<'_>,
    compiled: &CompiledEntityDef,
    ent: &EntityInstance,
) -> f32 {
    compiled
        .anim_slots
        .get(&AnimSlot::Sway)
        .and_then(|id| ctx.registry.clip(*id))
        .and_then(|clip| clip.sway_motion)
        .map_or_else(
            || ent.kin.rotation_rad.sin(),
            |motion| {
                motion.displacement(
                    ent.life.age_sec as f32,
                    ent.kin.pos[0] / ctx.dpi_scale_for(ent.monitor),
                    ctx.climate.wind_vx_dip_s,
                )
            },
        )
}

impl PoseSample {
    pub(crate) fn evaluate(
        self,
        registry: &ContentRegistry,
        compiled: &CompiledEntityDef,
    ) -> PoseBuf {
        let mut pose = PoseBuf::IDENTITY;
        match self {
            Self::Identity => {}
            Self::Idle { phase } => apply_idle_breathing_pose(phase, &mut pose),
            Self::Clip {
                id,
                time,
                travel,
                emergence,
                anchored,
            } => {
                let Some(clip) = registry.clip(id) else {
                    return pose;
                };
                let rig = compiled.rig_id.and_then(|rid| registry.rig_by_id(rid));
                if let Some((_, slots)) = compiled.track_slots.iter().find(|(cid, _)| *cid == id) {
                    sample_moving_pose(clip, slots, time, travel, &mut pose);
                } else {
                    sample_clip_with_travel(clip, rig, time, travel, &mut pose);
                }
                if let (Some(fraction), Some(rig)) = (emergence, rig) {
                    sample_emergence_pose(registry, compiled, rig, fraction, &mut pose);
                }
                if let Some((charges, displacement)) = anchored {
                    if let Some(rig) = rig {
                        sample_anchored_channels(
                            registry,
                            compiled,
                            rig,
                            charges,
                            |_| displacement,
                            &mut pose,
                        );
                    } else if !clip.sprite_frames.is_empty()
                        && compiled.anim_slots.get(&AnimSlot::Idle) == Some(&id)
                        && let Some(ch_clip) = compiled
                            .anim_slots
                            .get(&AnimSlot::Charges)
                            .and_then(|cid| registry.clip(*cid))
                        && !ch_clip.sprite_frames.is_empty()
                    {
                        let frac = f32::from(charges) / f32::from(compiled.max_charges.max(1));
                        sample_clip_into_pose_buf(
                            ch_clip,
                            None,
                            frac * ch_clip.duration_sec,
                            &mut pose,
                        );
                    }
                }
            }
        }
        pose
    }
}

fn sample_moving_pose(
    clip: &AnimationClip,
    slots: &[u8],
    t: f32,
    travel: Option<f32>,
    pose: &mut PoseBuf,
) {
    pose.reset();
    let mut previous_wave = None;
    let mut phase = 0.0;
    for (track, &slot) in clip.bone_tracks.iter().zip(slots.iter()) {
        let index = usize::from(slot);
        if index >= pose.bones.len() {
            continue;
        }
        let sample = if let Some(wave) = track.wave {
            if previous_wave != Some(wave) {
                phase = wave.sample(t, travel);
                previous_wave = Some(wave);
            }
            track.sample_linear_at(phase)
        } else {
            track.sample_at(t)
        };
        if let Some(key) = sample {
            store_key(pose, index, &key);
        }
    }
}

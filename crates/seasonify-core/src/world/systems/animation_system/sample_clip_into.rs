use super::*;

pub fn sample_clip_into_pose_buf(
    clip: &AnimationClip,
    rig: Option<&RigDef>,
    t: f32,
    pose: &mut PoseBuf,
) {
    sample_clip_with_travel(clip, rig, t, None, pose);
}

pub(crate) fn sample_clip_with_travel(
    clip: &AnimationClip,
    rig: Option<&RigDef>,
    t: f32,
    travel_angle: Option<f32>,
    pose: &mut PoseBuf,
) {
    pose.reset();

    if !clip.sprite_frames.is_empty() {
        let mut acc = 0.0_f32;
        let mut chosen = &clip.sprite_frames[0];
        for fr in &clip.sprite_frames {
            acc += fr.duration_sec;
            chosen = fr;
            if t <= acc {
                break;
            }
        }
        pose.sprite_col = chosen.col;
        pose.sprite_row = chosen.row;
    }

    sample_bone_tracks(clip, rig, t, pose, |track, time| {
        track.sample_with_travel(time, travel_angle)
    });
}

pub(crate) fn sample_emergence_pose(
    registry: &ContentRegistry,
    def: &CompiledEntityDef,
    rig: &RigDef,
    fraction: f32,
    pose: &mut PoseBuf,
) {
    if let Some(clip) = def
        .anim_slots
        .get(&AnimSlot::Emerge)
        .and_then(|id| registry.clip(*id))
    {
        sample_bone_tracks(
            clip,
            Some(rig),
            fraction.clamp(0.0, 1.0) * clip.duration_sec,
            pose,
            BoneTrack::sample_at,
        );
    }
}

pub(crate) fn sample_anchored_channels(
    registry: &ContentRegistry,
    def: &CompiledEntityDef,
    rig: &RigDef,
    charges: u8,
    displacement: impl FnOnce(&AnimationClip) -> f32,
    pose: &mut PoseBuf,
) {
    let clip_for = |slot| def.anim_slots.get(&slot).and_then(|id| registry.clip(*id));
    if let Some(clip) = clip_for(AnimSlot::Sway) {
        let t = (clip.duration_sec * 0.5 + displacement(clip)).clamp(0.0, clip.duration_sec);
        sample_bone_tracks(clip, Some(rig), t, pose, BoneTrack::sample_linear_at);
    }
    if let Some(clip) = clip_for(AnimSlot::Charges) {
        let fraction = f32::from(charges) / f32::from(def.max_charges.max(1));
        sample_bone_tracks(
            clip,
            Some(rig),
            fraction * clip.duration_sec,
            pose,
            BoneTrack::sample_linear_at,
        );
    }
}

fn sample_bone_tracks(
    clip: &AnimationClip,
    rig: Option<&RigDef>,
    t: f32,
    pose: &mut PoseBuf,
    sample: impl Fn(&BoneTrack, f32) -> Option<BoneKeyframe>,
) {
    for (track_idx, track) in clip.bone_tracks.iter().enumerate() {
        let bone_slot = match rig {
            Some(r) => match r.bone_index(&track.bone) {
                Some(bi) => usize::from(bi),
                None => continue,
            },
            None => track_idx,
        };
        if bone_slot < pose.bones.len()
            && let Some(sample) = sample(track, t)
        {
            store_key(pose, bone_slot, &sample);
        }
    }
}

pub(super) fn store_key(pose: &mut PoseBuf, slot: usize, key: &BoneKeyframe) {
    pose.sampled |= 1 << slot;
    pose.bones[slot] = CompactBonePose::new(key.offset, key.rotation_deg, key.scale);
    pose.bone_alpha[slot] = if key.alpha == 1.0 {
        255
    } else {
        (key.alpha * 255.0).round() as u8
    };
}

pub(super) fn apply_idle_breathing_pose(phase: f32, pose: &mut PoseBuf) {
    pose.sampled |= 1;
    pose.bones[0] = CompactBonePose::new(
        [0.0, -(phase.sin().abs() * 1.2)],
        (phase * 0.5).sin().to_degrees() * 0.03,
        [1.0, 1.0],
    );
}

pub(super) fn dispatch_crossed_cues(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    clip: &AnimationClip,
    (prev_t, next_t): (f32, f32),
) {
    let Some(origin) = arena
        .get(id)
        .map(|ent| EffectEmitOrigin::new(id, ent, ent.brain.active.and_then(|a| a.target)))
    else {
        return;
    };

    let mut tag_delta = (TagMask::EMPTY, TagMask::EMPTY);
    let dur = clip.duration_sec.max(1e-4);

    for cue in &clip.events {
        let crossed = if next_t >= prev_t {
            cue.time_sec > prev_t && cue.time_sec <= next_t
        } else {
            (cue.time_sec > prev_t && cue.time_sec <= dur) || cue.time_sec <= next_t
        };
        if crossed {
            queue_behavior_effects(
                ctx,
                &origin,
                std::slice::from_ref(&cue.effect),
                grid,
                queues,
                &mut tag_delta,
            );
        }
    }

    if (!tag_delta.0.is_empty() || !tag_delta.1.is_empty())
        && let Some(ent) = arena.get_mut(id)
    {
        apply_local_self_deltas(ent, tag_delta);
    }
}

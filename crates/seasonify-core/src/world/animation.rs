use crate::world::types::{
    AnimationClip, BehaviorEffect, BoneKeyframe, BoneTrack, ClipId, LoopMode, RigDef,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EvaluatedBone {
    pub bone_index: u8,
    pub offset: [f32; 2],
    pub rotation_rad: f32,
    pub scale: [f32; 2],
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FiredAnimCue {
    pub effect: BehaviorEffect,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct EvaluatedPose {
    pub sprite_col: u16,
    pub sprite_row: u16,
    pub bones: Vec<EvaluatedBone>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationPlayer {
    pub clip_id: ClipId,
    pub time_sec: f32,
    pub speed: f32,
    pub finished: bool,
    pub ping_reverse: bool,
    fired_initial_zero: bool,
}

impl AnimationPlayer {
    pub fn new(clip_id: ClipId) -> Self {
        Self {
            clip_id,
            time_sec: 0.0,
            speed: 1.0,
            finished: false,
            ping_reverse: false,
            fired_initial_zero: false,
        }
    }

    pub fn set_clip(&mut self, clip_id: ClipId) {
        if self.clip_id != clip_id {
            self.clip_id = clip_id;
            self.time_sec = 0.0;
            self.finished = false;
            self.ping_reverse = false;
            self.fired_initial_zero = false;
        }
    }

    pub fn advance(&mut self, clip: &AnimationClip, dt_sec: f32, out_cues: &mut Vec<FiredAnimCue>) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 || clip.duration_sec <= 0.0 {
            return;
        }
        let dur = clip.duration_sec;
        let prev_t = self.time_sec;
        let delta = dt_sec * self.speed.clamp(0.0, 4.0);
        let include_zero = !self.fired_initial_zero && prev_t <= 0.0;
        if include_zero {
            self.fired_initial_zero = true;
        }

        match clip.loop_mode {
            LoopMode::Once => {
                if self.finished {
                    return;
                }
                let next_t = (prev_t + delta).min(dur);
                collect_cues(
                    clip,
                    if include_zero { -0.001 } else { prev_t },
                    next_t,
                    out_cues,
                );
                self.time_sec = next_t;
                if next_t >= dur {
                    self.finished = true;
                }
            }
            LoopMode::Loop => {
                let raw = prev_t + delta;
                if raw >= dur {
                    let wrapped = raw.rem_euclid(dur);
                    collect_cues(
                        clip,
                        if include_zero { -0.001 } else { prev_t },
                        dur,
                        out_cues,
                    );
                    collect_cues(clip, -0.001, wrapped, out_cues);
                    self.time_sec = wrapped;
                } else {
                    collect_cues(
                        clip,
                        if include_zero { -0.001 } else { prev_t },
                        raw,
                        out_cues,
                    );
                    self.time_sec = raw;
                }
            }
            LoopMode::PingPong => {
                let signed = if self.ping_reverse { -delta } else { delta };
                let mut next = prev_t + signed;
                if next >= dur {
                    collect_cues(
                        clip,
                        if include_zero { -0.001 } else { prev_t },
                        dur,
                        out_cues,
                    );
                    next = (dur - (next - dur)).clamp(0.0, dur);
                    self.ping_reverse = true;
                } else if next <= 0.0 {
                    next = (-next).clamp(0.0, dur);
                    self.ping_reverse = false;
                    collect_cues(clip, -0.001, next, out_cues);
                } else if !self.ping_reverse {
                    collect_cues(
                        clip,
                        if include_zero { -0.001 } else { prev_t },
                        next,
                        out_cues,
                    );
                }
                self.time_sec = next;
            }
        }
    }

    pub fn sample_with_rig(
        &self,
        clip: &AnimationClip,
        rig: Option<&RigDef>,
        out_pose: &mut EvaluatedPose,
    ) {
        out_pose.bones.clear();
        let t = self.time_sec.clamp(0.0, clip.duration_sec);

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
            out_pose.sprite_col = chosen.col;
            out_pose.sprite_row = chosen.row;
        }

        for (idx, track) in clip.bone_tracks.iter().enumerate() {
            let resolved_idx = match rig {
                Some(r) => match r.bone_index(&track.bone) {
                    Some(bi) => bi,
                    None => continue,
                },
                None => builtin_bone_index_fallback(&track.bone).unwrap_or(idx.min(255) as u8),
            };
            let Some(sample) = track.sample_at(t) else {
                continue;
            };
            out_pose.bones.push(EvaluatedBone {
                bone_index: resolved_idx,
                offset: sample.offset,
                rotation_rad: sample.rotation_deg.to_radians(),
                scale: sample.scale,
                alpha: sample.alpha,
            });
        }
    }

    pub fn sample(&self, clip: &AnimationClip, out_pose: &mut EvaluatedPose) {
        self.sample_with_rig(clip, None, out_pose);
    }
}

fn builtin_bone_index_fallback(name: &str) -> Option<u8> {
    match name {
        "body" | "root" | "trunk" | "chassis" => Some(0),
        "head" | "canopy" | "wheels" => Some(1),
        "wing" | "arm" | "blade" => Some(2),
        "tail" | "beak" => Some(3),
        "legs" | "feet" => Some(4),
        _ => None,
    }
}

fn collect_cues(clip: &AnimationClip, prev_t: f32, next_t: f32, out: &mut Vec<FiredAnimCue>) {
    for cue in &clip.events {
        if cue.time_sec > prev_t && cue.time_sec <= next_t {
            out.push(FiredAnimCue {
                effect: cue.effect.clone(),
            });
        }
    }
}

impl BoneTrack {
    pub(crate) fn sample_at(&self, t: f32) -> Option<BoneKeyframe> {
        self.sample_with_travel(t, None)
    }

    pub(crate) fn sample_with_travel(
        &self,
        t: f32,
        travel_angle: Option<f32>,
    ) -> Option<BoneKeyframe> {
        if let Some(wave) = self.wave {
            return self.sample_linear_at(wave.sample(t, travel_angle));
        }
        self.interpolate(t, |u| u * u * (3.0 - 2.0 * u))
    }

    pub(crate) fn sample_linear_at(&self, t: f32) -> Option<BoneKeyframe> {
        self.interpolate(t, |u| u)
    }

    #[inline]
    fn interpolate(&self, t: f32, ease: impl FnOnce(f32) -> f32) -> Option<BoneKeyframe> {
        let first = self.keyframes.first()?;
        if t <= first.time_sec {
            return Some(first.clone());
        }
        for pair in self.keyframes.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if t <= b.time_sec {
                let u = ((t - a.time_sec) / (b.time_sec - a.time_sec).max(1e-4)).clamp(0.0, 1.0);
                let weight = ease(u);
                let lerp = |a: f32, b: f32| a + (b - a) * weight;
                return Some(BoneKeyframe {
                    time_sec: t,
                    offset: std::array::from_fn(|i| lerp(a.offset[i], b.offset[i])),
                    rotation_deg: lerp(a.rotation_deg, b.rotation_deg),
                    scale: std::array::from_fn(|i| lerp(a.scale[i], b.scale[i])),
                    alpha: lerp(a.alpha, b.alpha),
                });
            }
        }
        self.keyframes.last().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::types::{AnimEventCue, BehaviorEffect, SpriteFrameKey};

    fn sample_drum_clip() -> AnimationClip {
        AnimationClip {
            pose_tag: None,
            sway_motion: None,
            id: "test.drum".into(),
            duration_sec: 0.4,
            loop_mode: LoopMode::Loop,
            bone_tracks: vec![BoneTrack {
                wave: None,
                bone: "head".into(),
                keyframes: vec![
                    BoneKeyframe {
                        alpha: 1.0,
                        time_sec: 0.0,
                        offset: [0.0, 0.0],
                        rotation_deg: 0.0,
                        scale: [1.0, 1.0],
                    },
                    BoneKeyframe {
                        alpha: 1.0,
                        time_sec: 0.2,
                        offset: [4.0, 0.0],
                        rotation_deg: 18.0,
                        scale: [1.0, 1.0],
                    },
                    BoneKeyframe {
                        alpha: 1.0,
                        time_sec: 0.4,
                        offset: [0.0, 0.0],
                        rotation_deg: 0.0,
                        scale: [1.0, 1.0],
                    },
                ],
            }],
            sprite_frames: vec![
                SpriteFrameKey {
                    col: 0,
                    row: 0,
                    duration_sec: 0.2,
                },
                SpriteFrameKey {
                    col: 1,
                    row: 0,
                    duration_sec: 0.2,
                },
            ],
            events: vec![AnimEventCue {
                time_sec: 0.2,
                effect: BehaviorEffect::EmitParticles {
                    particle: "wood_chip".into(),
                    count: 2,
                    speed_dip_s: 60.0,
                    color_hex: Some("#8B5A2B".into()),
                },
            }],
        }
    }

    #[test]
    fn animation_player_interpolates_bones_samples_sprites_and_fires_cues_once_per_loop() {
        let clip = sample_drum_clip();
        let mut player = AnimationPlayer::new(ClipId(0));
        let mut cues = Vec::new();
        let mut pose = EvaluatedPose::default();

        player.advance(&clip, 0.1, &mut cues);
        assert!(cues.is_empty());
        player.sample(&clip, &mut pose);
        assert_eq!(pose.sprite_col, 0);
        assert!((pose.bones[0].offset[0] - 2.0).abs() < 0.05);

        player.advance(&clip, 0.12, &mut cues);
        assert_eq!(cues.len(), 1, "cue at t=0.2 must fire exactly once");
        player.sample(&clip, &mut pose);
        assert_eq!(pose.sprite_col, 1);

        cues.clear();
        player.advance(&clip, 0.2, &mut cues);
        assert!(cues.is_empty());
    }

    #[test]
    fn animation_player_resolves_rig_bone_indices_and_zero_time_once_cues() {
        let clip = sample_drum_clip();
        let mut player = AnimationPlayer::new(ClipId(0));
        let mut cues = Vec::new();
        let mut pose = EvaluatedPose::default();
        player.advance(&clip, 0.1, &mut cues);

        let rig = RigDef {
            unit_scale: 1.0,
            id: "test.bird".into(),
            bones: vec![
                crate::world::types::RigBoneDef {
                    hidden_in: None,
                    visible_in: None,
                    attachment: None,
                    name: "body".into(),
                    parent: None,
                    pivot: [0.0, 0.0],
                    shapes: Vec::new(),
                },
                crate::world::types::RigBoneDef {
                    hidden_in: None,
                    visible_in: None,
                    attachment: None,
                    name: "wing".into(),
                    parent: Some("body".into()),
                    pivot: [0.0, 0.0],
                    shapes: Vec::new(),
                },
                crate::world::types::RigBoneDef {
                    hidden_in: None,
                    visible_in: None,
                    attachment: None,
                    name: "head".into(),
                    parent: Some("body".into()),
                    pivot: [0.0, 0.0],
                    shapes: Vec::new(),
                },
            ],
            default_palette: std::collections::BTreeMap::new(),
            palette_by_theme: std::collections::BTreeMap::new(),
        };
        player.sample_with_rig(&clip, Some(&rig), &mut pose);
        assert_eq!(pose.bones[0].bone_index, 2);

        let mut once_clip = clip;
        once_clip.loop_mode = LoopMode::Once;
        once_clip.events[0].time_sec = 0.0;
        let mut p2 = AnimationPlayer::new(ClipId(1));
        cues.clear();
        p2.advance(&once_clip, 0.05, &mut cues);
        assert_eq!(cues.len(), 1, "t=0.0 cue must fire on first advance");
        cues.clear();
        p2.advance(&once_clip, 0.1, &mut cues);
        assert!(cues.is_empty(), "t=0.0 cue must not fire twice");
    }
}

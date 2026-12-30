use super::*;

impl TrackWave {
    pub(crate) fn sample(self, time: f32, travel_angle: Option<f32>) -> f32 {
        let angle = time * self.rate_rad_s;
        let phase = angle + self.phase_rad;
        let unit = match self.kind {
            WaveKind::Sine => {
                let envelope = self
                    .envelope_rate_rad_s
                    .map_or(1.0, |rate| (time * rate).sin().max(0.0));
                phase.sin() * envelope * 0.5 + 0.5
            }
            WaveKind::PositiveSine => phase.sin().max(0.0),
            WaveKind::AbsoluteSine => phase.sin().abs(),
            WaveKind::Sawtooth => (phase / std::f32::consts::TAU).rem_euclid(1.0),
            WaveKind::WheelTurn => ((travel_angle.map_or(angle, |a| a * self.travel_ratio)
                + self.phase_rad)
                / std::f32::consts::TAU)
                .rem_euclid(1.0),
        };
        if self.exponent == 1.0 {
            unit
        } else {
            unit.powf(self.exponent)
        }
    }

    pub(super) fn is_valid(self) -> bool {
        (0.0..=1_000.0).contains(&self.rate_rad_s)
            && self
                .envelope_rate_rad_s
                .is_none_or(|rate| (0.0..=1_000.0).contains(&rate))
            && self.travel_ratio.is_finite()
            && self.phase_rad.is_finite()
            && (0.01..=16.0).contains(&self.exponent)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpriteFrameKey {
    pub col: u16,
    pub row: u16,
    pub duration_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimEventCue {
    pub time_sec: f32,
    pub effect: BehaviorEffect,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwayMotion {
    pub rate_rad_s: f32,
    #[serde(default)]
    pub phase_rad_per_dip: f32,
    #[serde(default)]
    pub wind_gain: f32,
    pub amplitude: [f32; 2],
}

impl SwayMotion {
    pub(crate) fn displacement(self, time_sec: f32, x_dip: f32, wind_dip_s: f32) -> f32 {
        let amplitude =
            (wind_dip_s.abs() * self.wind_gain).clamp(self.amplitude[0], self.amplitude[1]);
        (time_sec * self.rate_rad_s + x_dip * self.phase_rad_per_dip).sin() * amplitude
    }

    pub(super) fn is_valid(self, duration: f32) -> bool {
        let [lo, hi] = self.amplitude;
        [
            self.rate_rad_s,
            self.phase_rad_per_dip,
            self.wind_gain,
            lo,
            hi,
        ]
        .into_iter()
        .all(f32::is_finite)
            && self.rate_rad_s >= 0.0
            && self.wind_gain >= 0.0
            && (0.0..=hi).contains(&lo)
            && hi <= duration * 0.5
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationClip {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose_tag: Option<std::sync::Arc<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sway_motion: Option<SwayMotion>,
    pub id: String,
    pub duration_sec: f32,
    #[serde(default)]
    pub loop_mode: LoopMode,
    #[serde(default)]
    pub bone_tracks: Vec<BoneTrack>,
    #[serde(default)]
    pub sprite_frames: Vec<SpriteFrameKey>,
    #[serde(default)]
    pub events: Vec<AnimEventCue>,
}

impl AnimationClip {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_at("animation")
    }

    pub fn validate_at(&self, path: &str) -> Result<(), String> {
        if self.id.trim().is_empty() || self.id.len() > 64 {
            return Err(format!("{path}.id: must be 1..=64 chars"));
        }
        if self
            .pose_tag
            .as_ref()
            .is_some_and(|tag| tag.trim().is_empty() || tag.len() > 64)
        {
            return Err(format!("{path}.poseTag: must be 1..=64 bytes"));
        }
        if !self.duration_sec.is_finite()
            || self.duration_sec <= 0.0
            || self.duration_sec > MAX_DURATION_SEC
        {
            return Err(format!(
                "{path}.durationSec: must be finite in (0, {MAX_DURATION_SEC}]"
            ));
        }
        if self.bone_tracks.is_empty() && self.sprite_frames.is_empty() {
            return Err(format!("{path}: must define boneTracks or spriteFrames"));
        }
        if self
            .sway_motion
            .is_some_and(|motion| !motion.is_valid(self.duration_sec))
        {
            return Err(format!(
                "{path}.swayMotion: invalid sway rate, wind gain or amplitude range"
            ));
        }
        if self.bone_tracks.len() > MAX_RIG_BONES || self.sprite_frames.len() > 256 {
            return Err(format!("{path}: exceeds track or spriteFrame limits"));
        }
        self.validate_bone_tracks(path)?;
        for (idx, fr) in self.sprite_frames.iter().enumerate() {
            if !fr.duration_sec.is_finite()
                || fr.duration_sec <= 0.0
                || fr.duration_sec > MAX_DURATION_SEC
            {
                return Err(format!(
                    "{path}.spriteFrames[{idx}].durationSec: must be finite in (0, {MAX_DURATION_SEC}]"
                ));
            }
        }
        for (idx, cue) in self.events.iter().enumerate() {
            if !cue.time_sec.is_finite() || cue.time_sec < 0.0 || cue.time_sec > self.duration_sec {
                return Err(format!(
                    "{path}.events[{idx}].timeSec: out of clip duration range"
                ));
            }
        }
        Ok(())
    }

    fn validate_bone_tracks(&self, path: &str) -> Result<(), String> {
        for (t_idx, track) in self.bone_tracks.iter().enumerate() {
            if track.wave.is_some_and(|wave| !wave.is_valid()) {
                return Err(format!(
                    "{path}.boneTracks[{t_idx}].wave: invalid oscillator"
                ));
            }
            if track.bone.trim().is_empty() || track.bone.len() > 32 {
                return Err(format!(
                    "{path}.boneTracks[{t_idx}].bone: invalid bone name"
                ));
            }
            if track.keyframes.is_empty() || track.keyframes.len() > 128 {
                return Err(format!(
                    "{path}.boneTracks[{t_idx}].keyframes: must have 1..=128 keyframes"
                ));
            }
            for (k_idx, kf) in track.keyframes.iter().enumerate() {
                let finite = kf.time_sec.is_finite()
                    && (0.0..=MAX_DURATION_SEC).contains(&kf.time_sec)
                    && kf.rotation_deg.is_finite()
                    && kf.offset[0].is_finite()
                    && kf.offset[1].is_finite()
                    && kf.scale[0].is_finite()
                    && kf.scale[1].is_finite();
                if !(0.0..=1.0).contains(&kf.alpha) {
                    return Err(format!(
                        "{path}.boneTracks[{t_idx}].keyframes[{k_idx}].alpha: must be in 0..=1"
                    ));
                }
                if !finite {
                    return Err(format!(
                        "{path}.boneTracks[{t_idx}].keyframes[{k_idx}]: non-finite keyframe value"
                    ));
                }
            }
        }
        Ok(())
    }
}

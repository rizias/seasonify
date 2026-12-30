use super::*;

impl PackRuleMicroEvent {
    pub(super) fn step_approach_and_interact(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        target_tag: &str,
        stop_dist_dip: f32,
        clip: &str,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        let Some(target) = (ctx.find_target)(target_tag) else {
            return Some(MicroEventOutcome::Failed);
        };
        self.intent.target_pos = Some(target);
        let s = ctx.dpi_scale.max(0.5);
        let dx = target.x - ctx.actor_pos.x;
        let dy = target.y - ctx.actor_pos.y;
        let dist = dx.hypot(dy);
        let reach_px = stop_dist_dip.max(4.0) * s;
        if dist <= reach_px {
            self.intent.desired_clip = Some(clip.to_string());
            self.intent.facing_right = Some(dx >= 0.0);
            return Some(MicroEventOutcome::Succeeded);
        }
        if self.elapsed_sec >= max_dur {
            return Some(MicroEventOutcome::Failed);
        }
        let inv = dist.max(1e-3);
        self.intent.move_dir = [dx / inv, dy / inv];
        self.intent.speed_mul = 1.65;
        self.intent.facing_right = Some(dx >= 0.0);
        None
    }

    pub(super) fn step_evade_tags(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        threat_tags: &[String],
        trigger_radius_dip: f32,
        exit_radius_dip: f32,
        flee_mode: FleeMode,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        let s = ctx.dpi_scale.max(0.5);
        let (tag_ids, threats) = (ctx.collect_threats)(threat_tags);
        let decision = BehaviorEvaluator::evaluate_evade(
            ctx.actor_world_pos,
            self.evading,
            &tag_ids,
            trigger_radius_dip * s,
            exit_radius_dip * s,
            &threats,
        );
        match decision {
            Some(BehaviorDecision::StartEvade {
                flee_dir_x,
                flee_dir_y,
            }) => {
                self.evading = true;
                self.intent.move_dir = [flee_dir_x, flee_dir_y];
                self.intent.facing_right = Some(flee_dir_x >= 0.0);
                self.intent.speed_mul = match flee_mode {
                    FleeMode::FlyAway => 2.1,
                    FleeMode::HopAway => 1.8,
                    FleeMode::RunAway => 1.9,
                    FleeMode::Burrow => 0.0,
                };
                if flee_mode == FleeMode::Burrow {
                    self.intent.emerge_override =
                        Some((1.0 - self.elapsed_sec / 0.35).clamp(0.0, 1.0));
                } else if flee_mode == FleeMode::HopAway && self.phase_elapsed_sec <= 0.08 {
                    self.intent.launch_hop = true;
                }
                (self.elapsed_sec >= max_dur).then_some(MicroEventOutcome::Succeeded)
            }
            Some(BehaviorDecision::EndEvade) => {
                self.evading = false;
                Some(MicroEventOutcome::Succeeded)
            }
            _ => {
                if self.evading {
                    self.evading = false;
                    Some(MicroEventOutcome::Succeeded)
                } else {
                    Some(MicroEventOutcome::Failed)
                }
            }
        }
    }

    pub(super) fn step_approach_cursor(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        clip: &str,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        let Some(cpos) = ctx.cursor_local else {
            return Some(MicroEventOutcome::Failed);
        };
        let s = ctx.dpi_scale.max(0.5);
        let dx = cpos.x - ctx.actor_pos.x;
        let dy = cpos.y - ctx.actor_pos.y;
        let dist = dx.hypot(dy);
        if dist <= 28.0 * s {
            self.intent.desired_clip = Some(clip.to_string());
            self.intent.facing_right = Some(dx >= 0.0);
            return Some(MicroEventOutcome::Succeeded);
        }
        if self.elapsed_sec >= max_dur {
            return Some(MicroEventOutcome::Failed);
        }
        let inv = dist.max(1e-3);
        self.intent.move_dir = [dx / inv, dy / inv];
        self.intent.speed_mul = 1.35;
        self.intent.facing_right = Some(dx >= 0.0);
        None
    }

    pub(super) fn step_evade_cursor(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        exit_radius_dip: f32,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        let Some(cursor) = ctx.cursor_local else {
            return Some(MicroEventOutcome::Succeeded);
        };
        let dx = ctx.actor_pos.x - cursor.x;
        let dy = ctx.actor_pos.y - cursor.y;
        let distance = dx.hypot(dy);
        if distance >= exit_radius_dip * ctx.dpi_scale || self.elapsed_sec >= max_dur {
            return Some(MicroEventOutcome::Succeeded);
        }
        self.evading = true;
        self.intent.move_dir = if distance > f32::EPSILON {
            [dx / distance, dy / distance]
        } else {
            [1.0, 0.0]
        };
        self.intent.facing_right = Some(dx >= 0.0);
        self.intent.speed_mul = 2.1;
        None
    }

    pub(super) fn step_play_clip(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        clip: &str,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        self.intent.desired_clip = Some(clip.to_string());
        self.intent.speed_mul = 0.0;
        let target_dur = (ctx.clip_duration)(clip).unwrap_or(0.5).clamp(0.1, max_dur);
        (self.elapsed_sec >= target_dur).then_some(MicroEventOutcome::Succeeded)
    }

    pub(super) fn step_traverse_clear(&mut self, max_dur: f32) -> Option<MicroEventOutcome> {
        self.intent.speed_mul = 1.15;
        self.intent.clear_medium = true;
        (self.elapsed_sec >= max_dur.min(1.2)).then_some(MicroEventOutcome::Succeeded)
    }

    pub(super) fn step_emerge(&mut self, clip: &str, max_dur: f32) -> Option<MicroEventOutcome> {
        let span = 0.45_f32.min(max_dur);
        self.intent.desired_clip = Some(clip.to_string());
        self.intent.speed_mul = 0.0;
        self.intent.emerge_override = Some((self.elapsed_sec / span).clamp(0.0, 1.0));
        (self.elapsed_sec >= span).then_some(MicroEventOutcome::Succeeded)
    }

    pub(super) fn step_burrow(
        &mut self,
        clip: &str,
        windup_sec: f32,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        let windup = windup_sec.clamp(0.0, 5.0);
        self.intent.desired_clip = Some(clip.to_string());
        self.intent.speed_mul = 0.0;
        if self.elapsed_sec < windup {
            return (self.elapsed_sec >= max_dur).then_some(MicroEventOutcome::Failed);
        }
        let span = 0.4_f32.min((max_dur - windup).max(0.05));
        let frac = 1.0 - ((self.elapsed_sec - windup) / span).clamp(0.0, 1.0);
        self.intent.emerge_override = Some(frac);
        (self.elapsed_sec >= windup + span).then_some(MicroEventOutcome::Succeeded)
    }

    pub(super) fn step_leap(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        max_dur: f32,
    ) -> Option<MicroEventOutcome> {
        if !ctx.has_nearby_ledge {
            return Some(MicroEventOutcome::Failed);
        }
        if self.sub_stage == 0 {
            self.sub_stage = 1;
            self.intent.launch_hop = true;
        }
        self.intent.speed_mul = 1.3;
        (self.elapsed_sec >= 0.55_f32.min(max_dur)).then_some(MicroEventOutcome::Succeeded)
    }

    pub(super) fn step_socket_interaction(
        &mut self,
        ctx: &MicroEventStepCtx<'_>,
        target_tag: &str,
        max_travel_sec: f32,
        dwell_sec: f32,
        perform_clip: &str,
        undock_mode: UndockMode,
    ) -> Option<MicroEventOutcome> {
        let s = ctx.dpi_scale.max(0.5);
        match self.sub_stage {
            0 => {
                let Some(target) = (ctx.find_target)(target_tag) else {
                    return Some(MicroEventOutcome::Failed);
                };
                self.intent.target_pos = Some(target);
                let dx = target.x - ctx.actor_pos.x;
                let dy = target.y - ctx.actor_pos.y;
                let dist = dx.hypot(dy);
                if dist <= 14.0 * s {
                    self.sub_stage = 1;
                    self.phase_elapsed_sec = 0.0;
                    self.intent.desired_clip = Some(perform_clip.to_string());
                    return None;
                }
                if self.phase_elapsed_sec >= max_travel_sec.max(0.25) {
                    return Some(MicroEventOutcome::Failed);
                }
                let inv = dist.max(1e-3);
                self.intent.move_dir = [dx / inv, dy / inv];
                self.intent.speed_mul = 1.75;
                self.intent.facing_right = Some(dx >= 0.0);
                None
            }
            1 => {
                let Some(target) = (ctx.find_target)(target_tag) else {
                    return Some(MicroEventOutcome::Failed);
                };
                self.intent.target_pos = Some(target);
                self.intent.desired_clip = Some(perform_clip.to_string());
                self.intent.speed_mul = 0.0;
                if self.phase_elapsed_sec >= dwell_sec.max(0.15) {
                    self.sub_stage = 2;
                    self.phase_elapsed_sec = 0.0;
                }
                None
            }
            _ => {
                self.intent.move_dir = match undock_mode {
                    UndockMode::FlyAway => [0.7, -0.7],
                    UndockMode::HopOff => [1.0, -0.3],
                };
                self.intent.speed_mul = 1.5;
                (self.phase_elapsed_sec >= 0.25).then_some(MicroEventOutcome::Succeeded)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct FiredPackRule {
    pub rule_index: usize,
    pub action: BehaviorAction,
    pub outcome: MicroEventOutcome,
    pub effects: Vec<BehaviorEffect>,
}

#[derive(Debug, Clone, Default)]
pub struct PackRuleTickOutput {
    pub intent: Option<ActionMotionIntent>,
    pub tick_effects: Vec<BehaviorEffect>,
    pub finished: Option<FiredPackRule>,
}

#[derive(Debug, Default, Clone)]
pub struct PackRuleRunner {
    pub(super) cooldowns: Vec<f32>,
    pub(super) active_event: Option<PackRuleMicroEvent>,
    pub(super) legacy_active_rule: Option<usize>,
    pub(super) legacy_active_remaining: f32,
}

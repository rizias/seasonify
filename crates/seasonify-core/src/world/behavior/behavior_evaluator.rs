use super::*;

impl BehaviorEvaluator {
    pub fn can_preempt(ctx: RuleEvalContext, candidate_priority: u8) -> bool {
        let cand_band = PriorityBand::from_priority(candidate_priority);
        if cand_band == PriorityBand::System {
            return true;
        }
        let active_band = PriorityBand::from_priority(ctx.active_priority);
        if active_band == PriorityBand::System {
            return false;
        }
        if !ctx.active_interruptible && cand_band <= active_band {
            return false;
        }
        candidate_priority > ctx.active_priority
    }

    pub fn evaluate_evade(
        self_pos: WorldPointPx,
        currently_evading: bool,
        threat_tags: &[TagId],
        trigger_radius_px: f32,
        exit_radius_px: f32,
        nearby_threats: &[EvadeInput],
    ) -> Option<BehaviorDecision> {
        if !trigger_radius_px.is_finite()
            || !exit_radius_px.is_finite()
            || !self_pos.x.is_finite()
            || !self_pos.y.is_finite()
        {
            return None;
        }
        let eff_trigger = trigger_radius_px.max(0.0);
        let eff_exit = exit_radius_px.max(eff_trigger * 1.4).max(1e-3);
        let (any_in_trigger, any_in_exit, sum_x, sum_y) =
            accumulate_threat_vectors(self_pos, threat_tags, eff_trigger, eff_exit, nearby_threats);

        if currently_evading {
            if !any_in_exit {
                return Some(BehaviorDecision::EndEvade);
            }
            let (fx, fy) = unit_escape_vector(sum_x, sum_y);
            return Some(BehaviorDecision::StartEvade {
                flee_dir_x: fx,
                flee_dir_y: fy,
            });
        }
        if any_in_trigger {
            let (fx, fy) = unit_escape_vector(sum_x, sum_y);
            return Some(BehaviorDecision::StartEvade {
                flee_dir_x: fx,
                flee_dir_y: fy,
            });
        }
        None
    }
}

fn accumulate_threat_vectors(
    self_pos: WorldPointPx,
    threat_tags: &[TagId],
    eff_trigger: f32,
    eff_exit: f32,
    nearby_threats: &[EvadeInput],
) -> (bool, bool, f32, f32) {
    let mut any_in_trigger = false;
    let mut any_in_exit = false;
    let mut sum_x = 0.0_f32;
    let mut sum_y = 0.0_f32;
    for t in nearby_threats {
        if !threat_tags.contains(&t.threat_tag)
            || !t.threat_pos.x.is_finite()
            || !t.threat_pos.y.is_finite()
        {
            continue;
        }
        let dx = self_pos.x - t.threat_pos.x;
        let dy = self_pos.y - t.threat_pos.y;
        let dist = dx.hypot(dy);
        if dist <= eff_trigger {
            any_in_trigger = true;
        }
        if dist <= eff_exit {
            any_in_exit = true;
            let inv_w = (eff_exit - dist).max(1.0) / eff_exit;
            let (nx, ny) = if dist > 1e-3 {
                (dx / dist, dy / dist)
            } else {
                (1.0, -0.5)
            };
            sum_x += nx * inv_w;
            sum_y += ny * inv_w;
        }
    }
    (any_in_trigger, any_in_exit, sum_x, sum_y)
}

fn unit_escape_vector(sx: f32, sy: f32) -> (f32, f32) {
    let mag = sx.hypot(sy);
    if mag < 1e-3 || !mag.is_finite() {
        (0.0, -1.0)
    } else {
        (sx / mag, sy / mag)
    }
}

use crate::geometry::{WindowInstanceId, WorldPointPx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerchActivity {
    Perched,
    Sleeping,
    Walking,
    HoppingToCursor,
    Pecking,
    Digging,
    Flying,
    ToSocket,
    OnSocket,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlightArc {
    p0: WorldPointPx,
    p1: WorldPointPx,
    pub(crate) p2: WorldPointPx,
    pub(crate) target: WorldPointPx,
    pub(crate) progress: f32,
    pub(crate) duration_sec: f32,
}

impl FlightArc {
    pub(crate) fn takeoff(
        start: WorldPointPx,
        target: WorldPointPx,
        arc_height: f32,
        min_dur: f32,
        speed: f32,
    ) -> Self {
        let dist = (target.x - start.x).hypot(target.y - start.y);
        let safe_speed = if speed.is_finite() {
            speed.max(1.0)
        } else {
            100.0
        };
        let min_dur = if min_dur.is_finite() {
            min_dur.max(0.25)
        } else {
            0.45
        };
        let max_dur = min_dur.max(7.5);
        let raw_dur = if dist.is_finite() {
            dist / safe_speed
        } else {
            min_dur
        };
        let duration_sec = raw_dur.clamp(min_dur, max_dur);
        let p1 = WorldPointPx {
            x: start.x + (target.x - start.x) * 0.30,
            y: start.y.min(target.y) - arc_height,
        };
        let p2 = WorldPointPx {
            x: start.x + (target.x - start.x) * 0.72,
            y: target.y - arc_height * 0.72,
        };
        Self {
            p0: start,
            p1,
            p2,
            target,
            progress: 0.0,
            duration_sec,
        }
    }

    pub(crate) fn retarget(
        curr_pos: WorldPointPx,
        [curr_vel_x, curr_vel_y]: [f32; 2],
        target: WorldPointPx,
        speed: f32,
    ) -> Self {
        let dx = target.x - curr_pos.x;
        let dy = target.y - curr_pos.y;
        let rem = dx.hypot(dy);
        let rem = if rem.is_finite() { rem } else { 0.0 };
        let current_speed = curr_vel_x.hypot(curr_vel_y);
        let reversing =
            current_speed > 20.0 && rem > 1.0 && (curr_vel_x * dx + curr_vel_y * dy) < 0.0;
        let safe_speed = if speed.is_finite() {
            speed.max(1.0)
        } else {
            100.0
        };
        let min_dur = (rem / (safe_speed * 1.15)).max(0.45);
        let max_dur = min_dur.max(8.5);
        let extra_bank_sec = if reversing { 0.30 } else { 0.0 };
        let base_dur = ((rem / safe_speed) + extra_bank_sec).clamp(min_dur, max_dur);
        let arc_height = (rem * 0.22).clamp(18.0, 130.0);

        let duration_sec = if reversing {
            base_dur.min((405.0 / current_speed.max(1.0)).max(min_dur))
        } else {
            base_dur
        };
        let max_vel = (safe_speed * 1.45).max(160.0);
        let v_scale = if current_speed > max_vel {
            max_vel / current_speed
        } else {
            1.0
        };
        let p1 = WorldPointPx {
            x: curr_pos.x + curr_vel_x * v_scale * duration_sec / 3.0,
            y: curr_pos.y + curr_vel_y * v_scale * duration_sec / 3.0,
        };
        let bank_lift = if reversing { 26.0 } else { 0.0 };
        let p2 = WorldPointPx {
            x: curr_pos.x * 0.25 + target.x * 0.75,
            y: target.y - arc_height * 0.72 - bank_lift,
        };
        Self {
            p0: curr_pos,
            p1,
            p2,
            target,
            progress: 0.0,
            duration_sec,
        }
    }

    pub(crate) fn eval(&self, t: f32) -> (WorldPointPx, f32, f32) {
        let t = t.clamp(0.0, 1.0);
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let p3 = self.target;
        let x = u2 * u * self.p0.x
            + 3.0 * u2 * t * self.p1.x
            + 3.0 * u * t2 * self.p2.x
            + t2 * t * p3.x;
        let y = u2 * u * self.p0.y
            + 3.0 * u2 * t * self.p1.y
            + 3.0 * u * t2 * self.p2.y
            + t2 * t * p3.y;

        let inv_dur = 1.0 / self.duration_sec.max(0.25);
        let vx = (3.0 * u2 * (self.p1.x - self.p0.x)
            + 6.0 * u * t * (self.p2.x - self.p1.x)
            + 3.0 * t2 * (p3.x - self.p2.x))
            * inv_dur;
        let vy = (3.0 * u2 * (self.p1.y - self.p0.y)
            + 6.0 * u * t * (self.p2.y - self.p1.y)
            + 3.0 * t2 * (p3.y - self.p2.y))
            * inv_dur;
        (WorldPointPx { x, y }, vx, vy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerchMotion {
    pub(crate) window_id: WindowInstanceId,
    pub(crate) offset_x: f32,
    pub(crate) stroll_target_x: Option<f32>,
    pub(crate) flight: Option<FlightArc>,
    pub(crate) state: PerchActivity,
    pub(crate) anim_phase: f32,
    pub(crate) idle_timer: f32,
    pub(crate) delivery: Option<Delivery>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Delivery {
    pub(crate) assembly: crate::world::EntityInstanceId,
    pub(crate) blueprint: crate::world::BlueprintId,
    pub(crate) slot: u8,
    pub(crate) dig_sec: f32,
}

impl PerchMotion {
    pub(crate) fn attachment<'a>(
        &self,
        registry: &'a crate::world::ContentRegistry,
    ) -> Option<&'a std::sync::Arc<str>> {
        self.delivery
            .filter(|job| job.dig_sec <= 0.0)
            .and_then(|job| {
                registry
                    .blueprint(job.blueprint)?
                    .parts
                    .get(usize::from(job.slot))?
                    .delivery_label
                    .as_ref()
            })
    }

    pub(crate) fn pose_tag(self) -> &'static str {
        match self.state {
            PerchActivity::Perched | PerchActivity::OnSocket => "perched",
            PerchActivity::Sleeping => "sleeping",
            PerchActivity::Pecking => "pecking",
            PerchActivity::Flying | PerchActivity::ToSocket => "flying",
            PerchActivity::Digging => "digging",
            PerchActivity::Walking | PerchActivity::HoppingToCursor => {
                let u = self.anim_phase.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                if u < 0.16 {
                    "crouching"
                } else if u <= 0.68 {
                    "hopping"
                } else {
                    "walking"
                }
            }
        }
    }

    pub(crate) fn slot(self) -> crate::world::AnimSlot {
        use crate::world::AnimSlot;
        match self.state {
            PerchActivity::Perched | PerchActivity::OnSocket => AnimSlot::Idle,
            PerchActivity::Walking | PerchActivity::HoppingToCursor => AnimSlot::Move,
            PerchActivity::Pecking => AnimSlot::Interact,
            PerchActivity::Digging => AnimSlot::Burrow,
            PerchActivity::Flying | PerchActivity::ToSocket => AnimSlot::Airborne,
            PerchActivity::Sleeping => AnimSlot::Sleep,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_monitor_retarget_and_large_min_dur_takeoff_never_panic() {
        let start = WorldPointPx { x: 40.0, y: 120.0 };
        let far_target = WorldPointPx {
            x: 3840.0,
            y: 300.0,
        };
        for vel in [[110.0, 0.0], [-140.0, 30.0]] {
            let arc = FlightArc::retarget(start, vel, far_target, 110.0);
            assert!(arc.duration_sec.is_finite() && arc.duration_sec >= 8.5);
            for t in [0.0, 0.5, 1.0] {
                let (pt, vx, vy) = arc.eval(t);
                assert!(pt.x.is_finite() && pt.y.is_finite());
                assert!(vx.is_finite() && vy.is_finite());
            }
        }
        let takeoff = FlightArc::takeoff(start, far_target, 80.0, 10.0, 120.0);
        assert!(takeoff.duration_sec.is_finite() && takeoff.duration_sec >= 10.0);
    }
}

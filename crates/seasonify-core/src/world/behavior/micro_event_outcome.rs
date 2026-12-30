use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicroEventOutcome {
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostWindowEventFlags {
    pub minimized: bool,
    pub shaken: bool,
    pub dragged: bool,
    pub closed: bool,
}

impl HostWindowEventFlags {
    pub const fn matches(self, trigger: HostWindowTrigger) -> bool {
        match trigger {
            HostWindowTrigger::Minimized => self.minimized,
            HostWindowTrigger::Shaken => self.shaken,
            HostWindowTrigger::Dragged => self.dragged,
            HostWindowTrigger::Closed => self.closed,
        }
    }
}

pub struct MicroEventTriggerCtx<'a> {
    pub actor_pos: LocalPointPx,
    pub dpi_scale: f32,
    pub idle_sec: f32,
    pub weather_style: WeatherStyle,
    pub effective_season: SeasonId,
    pub solar_is_night: bool,
    pub chance: &'a dyn Fn(f32) -> bool,
    pub cursor_local: Option<LocalPointPx>,
    pub cursor_speed_dip_s: f32,
    pub host_events: HostWindowEventFlags,
    pub near_tag: &'a dyn Fn(&str, f32, Option<SocketKind>) -> bool,
    pub approaching_tag: &'a dyn Fn(&str, f32) -> bool,
    pub medium_above: &'a dyn Fn(&str, f32) -> bool,
}

pub fn eval_trigger_predicate(pred: &TriggerPredicate, ctx: &MicroEventTriggerCtx<'_>) -> bool {
    match pred {
        TriggerPredicate::Always => true,
        TriggerPredicate::IdleFor { min_sec } => ctx.idle_sec >= *min_sec,
        TriggerPredicate::CursorWithin {
            radius_dip,
            max_cursor_speed_dip_s,
        } => eval_cursor_within(ctx, *radius_dip, *max_cursor_speed_dip_s),
        TriggerPredicate::WeatherMatches { styles, seasons } => {
            (styles.is_empty()
                || styles
                    .iter()
                    .any(|w| w.matches_runtime(ctx.weather_style, ctx.effective_season)))
                && (seasons.is_empty() || seasons.contains(&ctx.effective_season))
        }
        TriggerPredicate::NearEntityWithTag {
            tag,
            radius_dip,
            requires_free_socket,
        } => (ctx.near_tag)(tag, *radius_dip, *requires_free_socket),
        TriggerPredicate::EntityWithTagApproaching { tag, radius_dip } => {
            (ctx.approaching_tag)(tag, *radius_dip)
        }
        TriggerPredicate::SurfaceMediumAbove {
            medium,
            min_depth_dip,
        } => (ctx.medium_above)(medium, *min_depth_dip),
        TriggerPredicate::HostWindowEvent { event } => ctx.host_events.matches(*event),
        TriggerPredicate::TimeOfDay { phase } => {
            matches!(phase, DayNightPhase::Night) == ctx.solar_is_night
        }
        TriggerPredicate::Chance { per_sec } => (ctx.chance)(*per_sec),
        TriggerPredicate::StageIs { .. }
        | TriggerPredicate::HasCharge { .. }
        | TriggerPredicate::HpBelow { .. }
        | TriggerPredicate::HpAbove { .. }
        | TriggerPredicate::Health { .. }
        | TriggerPredicate::Carrying { .. }
        | TriggerPredicate::AssemblyMissing { .. } => false,
        TriggerPredicate::All { items } => items.iter().all(|p| eval_trigger_predicate(p, ctx)),
        TriggerPredicate::Any { items } => items.iter().any(|p| eval_trigger_predicate(p, ctx)),
        TriggerPredicate::Not { inner } => !eval_trigger_predicate(inner, ctx),
    }
}

fn eval_cursor_within(
    ctx: &MicroEventTriggerCtx<'_>,
    radius_dip: f32,
    max_cursor_speed_dip_s: Option<f32>,
) -> bool {
    let Some(cpos) = ctx.cursor_local else {
        return false;
    };
    if let Some(max_spd) = max_cursor_speed_dip_s
        && ctx.cursor_speed_dip_s > max_spd
    {
        return false;
    }
    let s = ctx.dpi_scale.max(0.5);
    (cpos.x - ctx.actor_pos.x).hypot(cpos.y - ctx.actor_pos.y) <= radius_dip * s
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionMotionIntent {
    pub move_dir: [f32; 2],
    pub speed_mul: f32,
    pub facing_right: Option<bool>,
    pub desired_clip: Option<String>,
    pub emerge_override: Option<f32>,
    pub launch_hop: bool,
    pub clear_medium: bool,
    pub target_pos: Option<LocalPointPx>,
}

pub type ThreatQueryFn<'a> = &'a dyn Fn(&[String]) -> (Vec<TagId>, Vec<EvadeInput>);

pub struct MicroEventStepCtx<'a> {
    pub actor_pos: LocalPointPx,
    pub actor_world_pos: WorldPointPx,
    pub dpi_scale: f32,
    pub cursor_local: Option<LocalPointPx>,
    pub has_nearby_ledge: bool,
    pub find_target: &'a dyn Fn(&str) -> Option<LocalPointPx>,
    pub collect_threats: ThreatQueryFn<'a>,
    pub clip_duration: &'a dyn Fn(&str) -> Option<f32>,
}

pub trait MicroEventSpec {
    fn can_trigger(&self, ctx: &MicroEventTriggerCtx<'_>) -> bool;
    fn step_action(
        &mut self,
        dt_sec: f32,
        ctx: &MicroEventStepCtx<'_>,
    ) -> Option<MicroEventOutcome>;
    fn on_complete(&mut self) -> Option<BehaviorEffect>;
    fn on_failed(&mut self) -> Option<BehaviorEffect>;
}

#[derive(Debug, Clone)]
pub struct PackRuleMicroEvent {
    pub rule_index: usize,
    pub rule: BehaviorRuleDef,
    pub elapsed_sec: f32,
    pub phase_elapsed_sec: f32,
    pub tick_effect_timer: f32,
    pub sub_stage: u8,
    pub evading: bool,
    pub intent: ActionMotionIntent,
}

impl PackRuleMicroEvent {
    pub fn new(rule_index: usize, rule: BehaviorRuleDef) -> Self {
        Self {
            rule_index,
            rule,
            elapsed_sec: 0.0,
            phase_elapsed_sec: 0.0,
            tick_effect_timer: 0.0,
            sub_stage: 0,
            evading: false,
            intent: ActionMotionIntent::default(),
        }
    }
}

impl MicroEventSpec for PackRuleMicroEvent {
    fn can_trigger(&self, ctx: &MicroEventTriggerCtx<'_>) -> bool {
        eval_trigger_predicate(&self.rule.when, ctx)
    }

    fn step_action(
        &mut self,
        dt_sec: f32,
        ctx: &MicroEventStepCtx<'_>,
    ) -> Option<MicroEventOutcome> {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return None;
        }
        let dt = dt_sec.clamp(0.0, 0.1);
        self.intent = ActionMotionIntent::default();
        let max_dur = self.rule.max_duration_sec.clamp(0.05, 600.0);
        self.elapsed_sec += dt;
        self.phase_elapsed_sec += dt;

        let action = self.rule.action.clone();
        match &action {
            BehaviorAction::ApproachAndInteract {
                target_tag,
                stop_dist_dip,
                clip,
                ..
            } => self.step_approach_and_interact(ctx, target_tag, *stop_dist_dip, clip, max_dur),
            BehaviorAction::EvadeTags {
                threat_tags,
                trigger_radius_dip,
                exit_radius_dip,
                flee_mode,
            } => self.step_evade_tags(
                ctx,
                threat_tags,
                *trigger_radius_dip,
                *exit_radius_dip,
                *flee_mode,
                max_dur,
            ),
            BehaviorAction::ApproachCursorAndReact { clip, .. } => {
                self.step_approach_cursor(ctx, clip, max_dur)
            }
            BehaviorAction::EvadeCursor { exit_radius_dip } => {
                self.step_evade_cursor(ctx, *exit_radius_dip, max_dur)
            }
            BehaviorAction::PlayClipInPlace { clip } => self.step_play_clip(ctx, clip, max_dur),
            BehaviorAction::TraverseAndClearMedium { .. } => self.step_traverse_clear(max_dur),
            BehaviorAction::EmergeFromSurface { clip, .. } => self.step_emerge(clip, max_dur),
            BehaviorAction::BurrowIntoSurface { clip, windup_sec } => {
                self.step_burrow(clip, *windup_sec, max_dur)
            }
            BehaviorAction::LeapToNearbyLedge => self.step_leap(ctx, max_dur),
            BehaviorAction::UseSocket {
                target_tag,
                max_travel_sec,
                dwell_sec,
                perform_clip,
                undock_mode,
                ..
            } => self.step_socket_interaction(
                ctx,
                target_tag,
                *max_travel_sec,
                *dwell_sec,
                perform_clip,
                *undock_mode,
            ),
            BehaviorAction::RestInPlace { clip, min_sec, .. } => {
                self.intent.desired_clip = Some(clip.clone());
                self.intent.speed_mul = 0.0;
                (self.elapsed_sec >= min_sec.clamp(0.1, max_dur))
                    .then_some(MicroEventOutcome::Succeeded)
            }
            BehaviorAction::RoamSurface | BehaviorAction::Patrol { .. } => {
                self.intent.speed_mul = 1.0;
                (self.elapsed_sec >= max_dur.min(0.6)).then_some(MicroEventOutcome::Succeeded)
            }
            BehaviorAction::Carry { .. }
            | BehaviorAction::DropCarried { .. }
            | BehaviorAction::DeliverPart { .. }
            | BehaviorAction::SelfAssemble { .. }
            | BehaviorAction::FireProjectile { .. }
            | BehaviorAction::FollowTarget { .. } => Some(MicroEventOutcome::Failed),
        }
    }

    fn on_complete(&mut self) -> Option<BehaviorEffect> {
        self.rule.on_complete.first().cloned()
    }

    fn on_failed(&mut self) -> Option<BehaviorEffect> {
        self.rule.on_fail.first().cloned()
    }
}

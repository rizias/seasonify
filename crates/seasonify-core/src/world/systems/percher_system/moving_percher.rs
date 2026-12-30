use super::*;

pub(super) struct MovingPercher {
    pub(super) motion: PerchMotion,
    pub(super) world_pos: WorldPointPx,
    pub(super) velocity: [f32; 2],
    pub(super) facing_right: bool,
    pub(super) wind_factor: f32,
    pub(super) hop_speed: f32,
    pub(super) flight_speed: f32,
    pub(super) ground_gait: PercherGroundGait,
    pub(super) flight_style: PercherFlightStyle,
    pub(super) locked_in_place: bool,
    pub(super) can_deliver: bool,
    pub(super) sleep_at_night: bool,
}

impl MovingPercher {
    pub(super) fn retarget(&self, target: WorldPointPx) -> FlightArc {
        FlightArc::retarget(self.world_pos, self.velocity, target, self.flight_speed)
    }

    pub(super) fn takeoff_arc(
        &mut self,
        start: WorldPointPx,
        target: WorldPointPx,
        arc_height: f32,
        min_dur: f32,
    ) -> FlightArc {
        if (target.x - start.x).abs() > 2.0 {
            self.facing_right = target.x >= start.x;
        }
        let (eff_arc, eff_min_dur) = match self.flight_style {
            PercherFlightStyle::Direct => (arc_height, min_dur),
            PercherFlightStyle::FlapGlide => {
                ((arc_height * 0.52).clamp(26.0, 68.0), min_dur.max(0.80))
            }
        };
        FlightArc::takeoff(start, target, eff_arc, eff_min_dur, self.flight_speed)
    }

    pub(super) fn advance_wingbeat_phase(&mut self, progress: f32, duration_sec: f32, dt: f32) {
        use std::f32::consts::TAU;
        match self.flight_style {
            PercherFlightStyle::Direct => {
                self.anim_phase += dt * 22.0;
            }
            PercherFlightStyle::FlapGlide => {
                const OWL_FLAP_RATE: f32 = 9.4;
                let u = self.anim_phase.rem_euclid(TAU) / TAU;
                let in_cruise_window = duration_sec >= 0.90 && (0.34..=0.76).contains(&progress);
                if in_cruise_window && (0.28..=0.46).contains(&u) {
                    self.anim_phase += dt * 0.25;
                } else {
                    self.anim_phase += dt * OWL_FLAP_RATE;
                }
            }
        }
    }
}

impl std::ops::Deref for MovingPercher {
    type Target = PerchMotion;
    fn deref(&self) -> &PerchMotion {
        &self.motion
    }
}

impl std::ops::DerefMut for MovingPercher {
    fn deref_mut(&mut self) -> &mut PerchMotion {
        &mut self.motion
    }
}

pub(super) const SPAWN_FRACS: [f32; 10] =
    [0.16, 0.84, 0.50, 0.30, 0.70, 0.40, 0.60, 0.22, 0.78, 0.45];

pub(super) type MovementRoll = (f32, f32, f32, usize);

#[derive(Clone, Copy)]
pub(crate) struct DeliveryRequest {
    pub host: crate::world::EntityInstanceId,
    pub window: WindowInstanceId,
    pub pos: WorldPointPx,
    pub slot: u8,
    pub blueprint: crate::world::BlueprintId,
    pub host_tags: crate::world::TagMask,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DesktopFlock {
    pub(crate) awaiting_clock: bool,
    pub(crate) previous_night: Option<bool>,
    pub(crate) pending_fg: Option<WindowInstanceId>,
    pub(crate) roster: Vec<(MonitorInstanceId, crate::world::EntityDefId)>,
    pub(crate) blizzard_wind_vx: f32,
    pub(crate) delivery: DeliveryEffects,
}

pub(crate) struct PerchContext<'a> {
    pub(crate) monitors: &'a [&'a MonitorState],
    pub(crate) windows: &'a [crate::geometry::WindowSurface],
    pub(crate) ledges: &'a [VisibleSupport],
    pub(crate) topology: &'a super::super::TopologyState,
    pub(crate) cursor: Option<CursorSample>,
    pub(crate) registry: &'a ContentRegistry,
    pub(crate) roster: &'a [(MonitorInstanceId, crate::world::EntityDefId)],
    pub(crate) count: usize,
    pub(crate) counts: &'a std::collections::BTreeMap<String, u16>,
    pub(crate) scene: &'a crate::config::EditablePreset,
    pub(crate) night: bool,
    pub(crate) solar_phase_changed: bool,
    pub(crate) blizzard_wind_vx: f32,
    pub(crate) dt: f32,
}

impl PerchContext<'_> {
    pub(super) fn override_count(&self, id: EntityDefId) -> Option<usize> {
        let def = self.registry.entity_by_id(id)?;
        if let Some((rule, _)) =
            crate::world::systems::spawn_system::resolve_entity_population_rule(self.scene, def)
        {
            return match rule {
                crate::config::PopulationRule::Off => Some(0),
                crate::config::PopulationRule::Auto => None,
                crate::config::PopulationRule::Desktop { count }
                | crate::config::PopulationRule::PerMonitor { count } => Some(usize::from(count)),
            };
        }
        self.counts.get(&def.id).copied().map(usize::from)
    }

    pub(super) fn composed_rule(
        &self,
        id: EntityDefId,
    ) -> Option<(crate::config::PopulationRule, usize)> {
        let def = self.registry.entity_by_id(id)?;
        let (rule, _) =
            crate::world::systems::spawn_system::resolve_entity_population_rule(self.scene, def)?;
        let seed_offset = self
            .registry
            .compiled_by_id(id)
            .map_or(0, |c| c.seed_key as usize);
        Some((rule, seed_offset))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PerchScratch {
    pub(super) spans: Vec<PerchSpan>,
    pub(super) ids: Vec<crate::world::EntityInstanceId>,
    pub(super) vacancies: Vec<Option<(MonitorInstanceId, EntityDefId)>>,
    pub(super) retained: Vec<EntityDefId>,
    pub(super) free_perches: Vec<(WindowInstanceId, f32)>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PerchSpan {
    pub(super) monitor: MonitorInstanceId,
    pub(super) window_id: WindowInstanceId,
    pub(super) win_left: f32,
    pub(super) span_start: f32,
    pub(super) span_end: f32,
    pub(super) y: f32,
}

pub(super) struct PerchStep<'a> {
    pub(super) ctx: &'a PerchContext<'a>,
    pub(super) perches: &'a [PerchSpan],
    pub(super) default_perch: PerchSpan,
    pub(super) nearest_cursor: Option<usize>,
    pub(super) needed_delivery: Option<DeliveryRequest>,
    pub(super) assigned_delivery: bool,
    pub(super) arena: &'a GenArena<EntityInstance>,
    pub(super) flock: &'a [crate::world::EntityInstanceId],
    pub(super) delivered_slot: Option<(crate::world::EntityInstanceId, u8)>,
    pub(super) dig_puff: Option<(MonitorInstanceId, WindowInstanceId, WorldPointPx, f32)>,
}

pub(super) fn clamp_in_perch(p: &PerchSpan, desired_world_x: f32) -> f32 {
    let pad = 18.0_f32.min((p.span_end - p.span_start) * 0.35);
    desired_world_x.clamp(
        p.span_start + pad,
        (p.span_end - pad).max(p.span_start + pad),
    )
}

pub(super) fn collect_visible_perches(ctx: &PerchContext<'_>, perches: &mut Vec<PerchSpan>) {
    perches.clear();
    let eligible = |id| ctx.roster.iter().any(|(mid, _)| *mid == id);
    for ledge in ctx.ledges {
        let SurfaceKey::Window { id } = ledge.surface else {
            continue;
        };
        if ledge.x_end - ledge.x_start < 56 || !eligible(ledge.monitor) {
            continue;
        }
        let Some(win) = ctx
            .windows
            .iter()
            .find(|w| w.id == id && w.is_participating())
        else {
            continue;
        };
        let has_headroom = ctx.monitors.iter().any(|m| {
            let m_dpi = (m.dpi.x as f32 / 96.0).max(0.5);
            let top_pad = (28.0 * m_dpi) as i32;
            let bot_pad = (40.0 * m_dpi) as i32;
            ledge.x_start < m.bounds.right
                && ledge.x_end > m.bounds.left
                && ledge.baseline_y > m.bounds.top + top_pad
                && ledge.baseline_y < m.bounds.bottom - bot_pad
        });
        if has_headroom {
            perches.push(PerchSpan {
                monitor: ledge.monitor,
                window_id: id,
                win_left: win.geometry.visible_frame.left as f32,
                span_start: ledge.x_start as f32,
                span_end: ledge.x_end as f32,
                y: ledge.baseline_y as f32,
            });
        }
    }

    for &mon in ctx.monitors.iter().filter(|m| eligible(m.id)) {
        let needs_perch = ctx
            .roster
            .iter()
            .any(|&(mid, id)| mid == mon.id && ctx.override_count(id).is_some());
        if !perches.is_empty()
            && (!needs_perch || perches.iter().any(|span| span.monitor == mon.id))
        {
            continue;
        }
        let (_, gy, gx0, gx1) = ground_baseline_for_monitor(mon);
        perches.push(PerchSpan {
            monitor: mon.id,
            window_id: WindowInstanceId {
                token: 0,
                generation: 0,
            },
            win_left: mon.bounds.left as f32,
            span_start: (gx0 + 40) as f32,
            span_end: (gx1 - 40).max(gx0 + 120) as f32,
            y: gy as f32,
        });
    }
}

pub(super) fn resolve_perch_span(
    perches: &[PerchSpan],
    tw: WindowInstanceId,
    off_x: f32,
) -> Option<PerchSpan> {
    perches
        .iter()
        .copied()
        .filter(|p| p.window_id == tw)
        .min_by(|a, b| {
            let dist_to_span = |p: &PerchSpan| {
                let x = p.win_left + off_x;
                if x < p.span_start {
                    p.span_start - x
                } else if x > p.span_end {
                    x - p.span_end
                } else {
                    0.0
                }
            };
            dist_to_span(a).total_cmp(&dist_to_span(b))
        })
}

impl PerchStep<'_> {
    pub(super) fn flight_inbound(&self, perch: PerchSpan) -> bool {
        self.flock.iter().any(|&id| {
            let Some(ent) = self.arena.get(id) else {
                return false;
            };
            matches!(&ent.loco, LocomotionState::Perching(m)
                if m.window_id == perch.window_id && m.flight.is_some_and(|flight|
                    (perch.span_start..=perch.span_end).contains(&flight.target.x)))
        })
    }

    pub(super) fn landed_neighbors(
        &self,
        window: WindowInstanceId,
        actor: usize,
    ) -> impl Iterator<Item = (usize, f32)> {
        self.flock.iter().enumerate().filter_map(move |(i, &id)| {
            let ent = self.arena.get(id)?;
            let LocomotionState::Perching(motion) = &ent.loco else {
                return None;
            };
            (i != actor
                && motion.window_id == window
                && motion.flight.is_none()
                && !matches!(ent.anchor, crate::world::Anchor::Socket { .. }))
            .then(|| (i, world_position(self.ctx, ent.monitor, ent.kin.pos).x))
        })
    }
}

pub(super) fn pick_spaced_perch_x(
    perch: &PerchSpan,
    desired_x: f32,
    self_idx: usize,
    state: &PerchStep<'_>,
) -> f32 {
    let span_w = (perch.span_end - perch.span_start).max(0.0);
    let peers_on_win = state.landed_neighbors(perch.window_id, self_idx).count();
    let min_gap = 40.0_f32
        .min(((span_w - 36.0).max(16.0) / (peers_on_win + 1) as f32) * 0.92)
        .max(2.0);
    let step_px = (min_gap * 0.85).clamp(4.0, 44.0);
    let base = clamp_in_perch(perch, desired_x);
    let mut best_x = base;
    let mut best_min_dist = -1.0_f32;
    let max_steps = ((span_w / step_px).ceil() as i32).max(5);
    for step_idx in 0..=max_steps {
        let d = step_idx as f32 * step_px;
        let offsets = [d, -d];
        let count = if step_idx == 0 { 1 } else { 2 };
        for &step in &offsets[..count] {
            let cand = clamp_in_perch(perch, base + step);
            let min_d = state
                .landed_neighbors(perch.window_id, self_idx)
                .map(|(_, sx)| (cand - sx).abs())
                .fold(f32::INFINITY, f32::min);
            if min_d >= min_gap {
                return cand;
            }
            if min_d > best_min_dist {
                best_min_dist = min_d;
                best_x = cand;
            }
        }
    }
    best_x
}

pub(super) fn hovered_span(cursor: CursorSample, spans: &[PerchSpan]) -> Option<PerchSpan> {
    let cx = cursor.pos.x as f32;
    let cy = cursor.pos.y as f32;
    spans
        .iter()
        .copied()
        .find(|p| cx >= p.span_start && cx <= p.span_end && (cy - p.y).abs() <= 28.0)
}

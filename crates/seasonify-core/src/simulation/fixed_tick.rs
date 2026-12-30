use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedTick {
    pub tick_index: u64,
    pub dt_sec: f32,
}

impl FixedTick {
    pub const HZ_60: f32 = 1.0 / 60.0;

    pub fn new(tick_index: u64, dt_sec: f32) -> Option<Self> {
        if dt_sec.is_finite() && dt_sec > 0.0 && dt_sec <= 0.1 {
            Some(Self { tick_index, dt_sec })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PauseReasons {
    pub user_paused: bool,
    pub monitor_disabled: bool,
    pub fullscreen_window: bool,
}

impl PauseReasons {
    pub fn is_paused(&self) -> bool {
        self.user_paused || self.monitor_disabled || self.fullscreen_window
    }
}

pub struct PausePolicy;

impl PausePolicy {
    pub fn evaluate(
        monitor: &MonitorState,
        obs: &DesktopObservation,
        prefs: &AppPreferences,
    ) -> PauseReasons {
        let monitor_disabled = match &prefs.monitors {
            MonitorSelection::All => false,
            MonitorSelection::Only { keys } => !keys.contains(&monitor.display_key),
        };

        let fullscreen_window = prefs.pause_on_fullscreen
            && obs.windows_front_to_back.iter().any(|w| {
                w.is_participating()
                    && w.is_foreground
                    && !w.is_maximized_with_chrome
                    && w.geometry.visible_frame.covers(&monitor.bounds, 2)
            });

        PauseReasons {
            user_paused: prefs.user_paused,
            monitor_disabled,
            fullscreen_window,
        }
    }
}

pub struct SimInput<'a> {
    pub observation: &'a DesktopObservation,
    pub preferences: &'a AppPreferences,
    pub active_scene: &'a EditablePreset,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct WorldTelemetry {
    pub live_entities: u32,
    pub entity_capacity: u32,
    pub live_entities_by_pack: std::collections::BTreeMap<String, u32>,
    pub live_particles: u32,
    pub deferred_commands: u32,
}

#[derive(Debug, Clone)]
pub struct SimulationWorld {
    pub(super) seed: u64,
    pub(super) ticks_simulated: u64,
    pub(super) sim_time_sec: f32,
    pub(super) prev_windows: HashMap<WindowInstanceId, DesktopRectPx>,
    pub(super) prev_foreground_window: Option<WindowInstanceId>,
    pub(super) flock: crate::world::systems::percher_system::DesktopFlock,
    pub(super) prev_cursor: Option<CursorSample>,
    pub(super) last_topology_epoch: u64,
    pub(super) layout: Arc<DesktopLayout>,
    pub(super) last_monitor_identities: HashMap<MonitorInstanceId, (DisplayKey, DesktopRectPx)>,
    pub(super) particles: HashMap<MonitorInstanceId, ParticlePool>,
    pub(super) appearances: Arc<[Arc<ParticleAppearance>]>,
    pub(super) emissions: crate::world::ArenaStepOutput,
    pub(super) content_registry: Arc<ContentRegistry>,
    pub(super) disabled_pack_ids: Vec<String>,
    pub(super) cached_roster_key: Option<(String, SeasonId, bool, Vec<String>)>,
    pub(super) cached_composed_flock: Option<(SeasonId, ContentSelection)>,
    pub(super) last_composition: Option<SceneComposition>,
    pub(super) active_bird_ids: Vec<String>,
    pub(super) world_arena: WorldArena,
    pub(super) pending_snapshot: Option<persistence::WorldSnapshot>,
    pub(super) climate: ClimateDirector,
    pub(super) last_climate_field: ClimateField,
    pub(super) clock_day_of_year: u16,
    pub(super) clock_hour_of_day: u8,
}

#[derive(Debug, Clone, Default)]
pub(super) struct DesktopLayout {
    pub(super) epoch: u64,
    pub(super) monitors: Arc<[MonitorState]>,
    pub(super) windows: Vec<crate::geometry::WindowSurface>,
    pub(super) active: Vec<(usize, std::ops::Range<usize>)>,
    pub(super) connected: Vec<MonitorInstanceId>,
    pub(super) ledges: Vec<VisibleSupport>,
    pub(super) covered: Vec<(i32, i32)>,
}

impl DesktopLayout {
    pub(super) fn current(&self, obs: &DesktopObservation, prefs: &AppPreferences) -> bool {
        self.epoch == obs.topology_epoch
            && self.monitors.as_ref() == obs.monitors
            && self.windows == obs.windows_front_to_back
            && self.active.iter().map(|(i, _)| *i).eq(obs
                .monitors
                .iter()
                .enumerate()
                .filter(|(_, mon)| !PausePolicy::evaluate(mon, obs, prefs).is_paused())
                .map(|(i, _)| i))
    }

    pub(super) fn refresh(&mut self, obs: &DesktopObservation, prefs: &AppPreferences) {
        self.epoch = obs.topology_epoch;
        if self.monitors.as_ref() != obs.monitors {
            self.monitors = Arc::from(obs.monitors.as_slice());
        }
        self.windows.clone_from(&obs.windows_front_to_back);
        self.active.clear();
        self.connected.clear();
        self.ledges.clear();
        for (i, mon) in self.monitors.iter().enumerate() {
            self.connected.push(mon.id);
            if !PausePolicy::evaluate(mon, obs, prefs).is_paused() {
                let start = self.ledges.len();
                crate::occlusion::append_visible_ledges(
                    mon,
                    &self.windows,
                    true,
                    true,
                    &mut self.ledges,
                    &mut self.covered,
                );
                self.active.push((i, start..self.ledges.len()));
            }
        }
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (&MonitorState, &[VisibleSupport], f32)> {
        self.active.iter().map(|(i, range)| {
            let mon = &self.monitors[*i];
            (
                mon,
                &self.ledges[range.clone()],
                (mon.dpi.x as f32 / 96.0).max(0.5),
            )
        })
    }

    pub(super) fn with_monitors(&self, run: impl FnOnce(&[&MonitorState])) {
        let Some(first) = self.monitors.first() else {
            return run(&[]);
        };
        let mut local = [first; 16];
        if let Some(slice) = local.get_mut(..self.active.len()) {
            for (dst, (index, _)) in slice.iter_mut().zip(&self.active) {
                *dst = &self.monitors[*index];
            }
            run(slice);
        } else {
            let monitors: Vec<_> = self
                .active
                .iter()
                .map(|(index, _)| &self.monitors[*index])
                .collect();
            run(&monitors);
        }
    }
}

use super::collision::ParticleDynamics;
use crate::geometry::{WindowInstanceId, WorldPointPx};
use crate::world::systems::TopologyState;
use crate::world::{ContentRegistry, ParticleDef, ParticleId, SplitMix64, ToggleId};
use std::sync::Arc;

pub(crate) const PARTICLE_CAPACITY: usize = 1200;
pub(crate) const MAX_SLABS_PER_MONITOR: usize = 160;

pub(crate) fn particle_capacity(pct: u16) -> usize {
    PARTICLE_CAPACITY * usize::from(pct.min(200)) / 100
}

#[derive(Debug)]
pub(crate) struct ParticleBuffer<T>(pub Vec<T>);

impl<T> Default for ParticleBuffer<T> {
    fn default() -> Self {
        Self(Vec::with_capacity(PARTICLE_CAPACITY))
    }
}

impl<T: Clone> Clone for ParticleBuffer<T> {
    fn clone(&self) -> Self {
        let mut copy = Self(Vec::with_capacity(self.0.capacity()));
        copy.0.extend_from_slice(&self.0);
        copy
    }
}

impl<T> std::ops::Deref for ParticleBuffer<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> std::ops::DerefMut for ParticleBuffer<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

pub(crate) struct ShedImpulse {
    pub pos: WorldPointPx,
    pub vx: f32,
    pub vy: f32,
    pub mass_px: f32,
    pub ignore_window: Option<WindowInstanceId>,
    pub pass_through_taskbar: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ParticleMotion {
    pub pos: WorldPointPx,
    pub vx: f32,
    pub vy: f32,
    pub target_vx: f32,
    pub target_vy: f32,
    pub radius: f32,
    pub mass_px: f32,
    pub rotation_rad: f32,
    pub vrot: f32,
    pub life: f32,
    pub alpha: f32,
    pub base_alpha: f32,
    pub ignore_window: Option<WindowInstanceId>,
    pub pass_through_taskbar: bool,
}

impl ParticleMotion {
    fn sample(def: &ParticleDef, rng: &mut SplitMix64, pos: WorldPointPx, dpi: f32) -> Self {
        let mut sample = |[min, max]: [f32; 2]| rng.range_f32(min, max);
        let alpha = sample(def.alpha);
        let vx = sample(def.velocity_x_dip_s) * dpi;
        let vy = sample(def.velocity_y_dip_s) * dpi;
        Self {
            pos,
            vx,
            vy,
            target_vx: vx,
            target_vy: vy,
            radius: sample(def.size_dip) * dpi * 0.5,
            mass_px: def
                .on_land
                .as_ref()
                .map_or(0.0, |hit| hit.deposit_dip * dpi),
            rotation_rad: sample([0.0, std::f32::consts::TAU]),
            vrot: sample(def.spin_deg_s).to_radians(),
            life: sample(def.lifetime_sec),
            alpha,
            base_alpha: alpha,
            ignore_window: None,
            pass_through_taskbar: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ParticleInstance {
    pub def_id: ParticleId,
    pub motion: ParticleMotion,
    pub colors: [[u8; 4]; 3],
    pub(super) weather_source: Option<WeatherSource>,
    pub retiring: bool,
    pub shed: bool,
    pub opacity: f32,
    pub velocity: [f32; 2],
    pub melt_sec: f32,
    pub melt_floor_y: f32,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum WeatherSource {
    Global,
    Cloud,
}

impl WeatherSource {
    pub fn budget_index(self, id: ParticleId) -> usize {
        usize::from(id.0) * 2 + self as usize
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct WeatherBudget {
    pub target: usize,
    pub previous_target: usize,
    pub arrival_opacity: f32,
    pub current: usize,
    pub retiring: usize,
    pub spawned: bool,
    pub credit: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct ParticlePool {
    pub(super) registry: Arc<ContentRegistry>,
    pub instances: ParticleBuffer<ParticleInstance>,
    appearances: Arc<[Arc<crate::ParticleAppearance>]>,
    pub(super) rng: SplitMix64,
    dpi: f32,
    pub(super) weather: Vec<WeatherBudget>,
    pub(super) had_weather: bool,
    pub(super) fading: bool,
    pub(super) dynamics: Vec<ParticleDynamics>,
    pub(super) capacity: usize,
    shed_count: usize,
    gates: Vec<(Option<ToggleId>, bool)>,
    pub(super) impacts: ParticleBuffer<(ParticleId, WorldPointPx, u8)>,
}

impl ParticlePool {
    #[cfg(test)]
    pub(crate) fn rng_state(&self) -> u64 {
        self.rng.state()
    }

    pub fn new(
        seed: u64,
        registry: Arc<ContentRegistry>,
        appearances: Arc<[Arc<crate::ParticleAppearance>]>,
    ) -> Self {
        Self {
            appearances,
            dpi: 1.0,
            weather: vec![WeatherBudget::default(); registry.particles().len() * 2],
            had_weather: false,
            fading: false,
            dynamics: registry
                .particles()
                .iter()
                .map(|def| ParticleDynamics::new(def, &registry))
                .collect(),
            capacity: PARTICLE_CAPACITY,
            shed_count: 0,
            gates: registry
                .particles()
                .iter()
                .map(|def| {
                    (
                        def.gate
                            .as_deref()
                            .and_then(|name| registry.toggle_id_for(name)),
                        true,
                    )
                })
                .collect(),
            registry,
            rng: SplitMix64::from_raw_state(seed),
            instances: ParticleBuffer::default(),
            impacts: ParticleBuffer::default(),
        }
    }

    pub fn set_density(&mut self, pct: u16) {
        let limit = particle_capacity(pct);
        if self.capacity == limit {
            return;
        }
        self.capacity = limit;
        while self.instances.len() > limit {
            self.remove(self.instances.len() - 1);
        }
        let extra = limit - self.instances.len();
        self.instances.reserve_exact(extra);
        let extra = limit.saturating_sub(self.impacts.len());
        self.impacts.reserve_exact(extra);
    }

    pub fn begin_tick(&mut self, topology: &TopologyState, dpi: f32) {
        self.dpi = dpi;
        for ((gate, enabled), def) in self.gates.iter_mut().zip(self.registry.particles()) {
            *enabled = self.registry.pack_active(def.pack_index, &topology.scope)
                && gate.is_none_or(|id| topology.is_toggle_enabled(id));
        }
    }

    pub(super) fn enabled(&self, id: ParticleId) -> bool {
        self.gates
            .get(usize::from(id.0))
            .is_some_and(|(_, enabled)| *enabled)
    }

    pub fn spawn(
        &mut self,
        def_id: ParticleId,
        pos: WorldPointPx,
        dpi: f32,
    ) -> Option<&mut ParticleInstance> {
        if self.instances.len() >= self.capacity || !self.enabled(def_id) {
            return None;
        }
        let def = self.registry.particle_by_id(def_id)?;
        let motion = ParticleMotion::sample(def, &mut self.rng, pos, dpi);
        self.push(def_id, motion)
    }

    fn push(
        &mut self,
        def_id: ParticleId,
        motion: ParticleMotion,
    ) -> Option<&mut ParticleInstance> {
        if self.instances.len() >= self.capacity {
            return None;
        }
        let appearance = self.appearances.get(usize::from(def_id.0))?;
        let sample = self.rng.next_u64() as usize;
        self.instances.push(ParticleInstance {
            def_id,
            motion,
            weather_source: None,
            retiring: false,
            shed: false,
            opacity: 1.0,
            velocity: [motion.vx, motion.vy],
            colors: appearance.colors(sample),
            melt_sec: 0.0,
            melt_floor_y: 0.0,
        });
        self.instances.last_mut()
    }

    pub fn emit_shed(&mut self, id: ParticleId, impulse: &ShedImpulse) {
        if !self.enabled(id) {
            return;
        }
        if (self.shed_count >= MAX_SLABS_PER_MONITOR || self.instances.len() >= self.capacity)
            && !self.make_room_for_shed(id, impulse.mass_px)
        {
            return;
        }
        let Some(p) = self.spawn(id, impulse.pos, self.dpi) else {
            return;
        };
        p.shed = true;
        let m = &mut p.motion;
        m.vx += impulse.vx;
        m.vy += impulse.vy;
        p.velocity = [m.vx, m.vy];
        m.mass_px = impulse.mass_px;
        m.ignore_window = impulse.ignore_window;
        m.pass_through_taskbar = impulse.pass_through_taskbar;
        self.shed_count += 1;
    }

    pub(super) fn remove(&mut self, index: usize) {
        let p = self.instances.swap_remove(index);
        self.shed_count -= usize::from(p.shed);
        if let Some(source) = p.weather_source {
            let budget = &mut self.weather[source.budget_index(p.def_id)];
            budget.current -= 1;
            budget.retiring -= usize::from(p.retiring);
        }
    }

    fn make_room_for_shed(&mut self, id: ParticleId, mass: f32) -> bool {
        if mass <= 0.0 {
            return false;
        }
        if let Some(i) = self
            .instances
            .iter()
            .position(|p| p.shed && p.motion.mass_px == 0.0)
        {
            self.remove(i);
            return true;
        }
        if let Some(other) = self
            .instances
            .iter_mut()
            .rev()
            .find(|p| p.shed && p.def_id == id && p.motion.mass_px > 0.0)
        {
            other.motion.mass_px += mass;
            return false;
        }
        if self.shed_count < MAX_SLABS_PER_MONITOR
            && let Some(i) = self
                .instances
                .iter()
                .position(|p| p.motion.mass_px == 0.0 || p.weather_source.is_some())
        {
            self.remove(i);
            return true;
        }
        false
    }
}

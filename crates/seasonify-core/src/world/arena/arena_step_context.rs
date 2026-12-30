use super::*;

pub(super) const DEFAULT_WORLD_SEED: u64 = 0x5EA5_01F1;

pub struct ArenaStepContext<'a> {
    pub tick_index: u64,
    pub dt_sec: f32,
    pub world_seed: u64,
    pub day_of_year: u16,
    pub scene: &'a EditablePreset,
    pub climate: &'a ClimateField,
    pub registry: &'a ContentRegistry,
    pub active_monitors: &'a [&'a MonitorState],
    pub connected_monitors: &'a [MonitorInstanceId],
    pub windows: &'a [WindowSurface],
    pub visible_ledges: &'a [crate::geometry::VisibleSupport],
    pub active_bird_ids: &'a [String],
    pub cursor: Option<CursorSample>,
    pub ambient_cadence: AmbientCadence,
}

pub struct ArenaEmitContext<'a> {
    pub visible_ledges: &'a [crate::VisibleSupport],
    pub monitors: &'a [MonitorState],
    pub monitor: &'a MonitorState,
    pub scene: &'a EditablePreset,
    pub climate: &'a ClimateField,
    pub registry: &'a ContentRegistry,
}

pub struct ArenaEmitBuffers<'a> {
    pub out_decor: &'a mut Vec<DecorVisual>,
    pub out_cover: &'a mut Vec<CoverVisual>,
    pub out_entities: &'a mut Vec<EntityVisual>,
    pub out_atmosphere: &'a mut Vec<AtmosphereVisual>,
}

#[derive(Debug, Default, Clone)]
pub struct ArenaStepOutput {
    pub emitted_particles: Vec<(MonitorInstanceId, ParticleEmission)>,
    pub(super) remaining: Vec<(MonitorInstanceId, usize)>,
}

impl ArenaStepOutput {
    pub fn begin_frame(&mut self, monitors: &[&MonitorState]) {
        self.begin_frame_with_density(monitors, 100);
    }

    pub(crate) fn begin_frame_with_density(
        &mut self,
        monitors: &[&MonitorState],
        density_pct: u16,
    ) {
        let capacity = crate::world::systems::particle_system::pool::particle_capacity(density_pct);
        self.emitted_particles.clear();
        self.emitted_particles.reserve(monitors.len() * capacity);
        self.remaining.clear();
        self.remaining
            .extend(monitors.iter().map(|mon| (mon.id, capacity)));
    }

    pub(crate) fn emit_particle(&mut self, monitor: MonitorInstanceId, particle: ParticleEmission) {
        if let Some((_, left)) = self.remaining.iter_mut().find(|(id, _)| *id == monitor)
            && *left > 0
        {
            *left -= 1;
            self.emitted_particles.push((monitor, particle));
        }
    }

    pub(crate) fn remaining_particles(&self, monitor: MonitorInstanceId) -> usize {
        self.remaining
            .iter()
            .find(|(id, _)| *id == monitor)
            .map_or(0, |(_, left)| *left)
    }
}

#[derive(Debug, Clone)]
pub struct WorldArena {
    pub(super) entities: GenArena<EntityInstance>,
    pub(crate) commands: WorldCommandBuffer,
    pub(crate) topology: TopologyState,
    pub(super) side_effects: SystemSideEffects,
    pub(super) persistence: PersistenceState,
    pub(super) world_seed: u64,
    pub(super) spatial_grid: FlatSpatialGrid,
    pub(crate) cover: CoverField,
    pub(crate) decor: DecorField,
    pub(crate) atmosphere: AtmosphereField,
    pub(super) draw_order: Vec<crate::world::systems::emit_system::ProjectedEntity>,
    pub(super) pose_pool: Vec<Vec<crate::world::EvaluatedBone>>,
    pub(super) perches: crate::world::systems::percher_system::PerchScratch,
}

impl Default for WorldArena {
    fn default() -> Self {
        Self::new()
    }
}

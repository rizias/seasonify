use super::*;

pub const COMMANDS_PER_ENTITY_SLOT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CoverChange {
    Add(f32),
    ClearTo {
        residual_dip: f32,
        spray: Option<crate::world::ParticleId>,
    },
}

impl CoverChange {
    pub fn apply(self, height: f32, scale: f32) -> f32 {
        match self {
            Self::Add(delta) => (height + delta * scale).max(0.0),
            Self::ClearTo { residual_dip, .. } => height.min(residual_dip * scale),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorldCommand {
    SetStage {
        source: EntityInstanceId,
        stage: u8,
    },
    Despawn {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
    },
    SweepDebris {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
    },
    Damage {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
        amount: f32,
    },
    Heal {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
        amount: f32,
    },
    Impulse {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
        delta_vel: [f32; 2],
    },
    Startle {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
    },
    Shake {
        source: Option<EntityInstanceId>,
        target: EntityInstanceId,
        intensity: f32,
    },
    LaunchProjectile {
        source: EntityInstanceId,
        target: Option<EntityInstanceId>,
        def: EntityDefId,
        monitor: MonitorInstanceId,
        pos: [f32; 2],
        vel: [f32; 2],
    },
    SpawnChild {
        source: Option<EntityInstanceId>,
        blueprint_slot: Option<u8>,
        def: EntityDefId,
        monitor: MonitorInstanceId,
        pos: [f32; 2],
        vel: [f32; 2],
    },
    DeliverPart {
        source: Option<EntityInstanceId>,
        host: EntityInstanceId,
        part_entity: EntityInstanceId,
        part_index: u8,
    },
    DetachPart {
        source: Option<EntityInstanceId>,
        host: EntityInstanceId,
        part_index: Option<u8>,
        impulse: [f32; 2],
        cascade: bool,
    },
    PickUp {
        carrier: EntityInstanceId,
        target: EntityInstanceId,
        socket: u8,
    },
    Drop {
        carrier: EntityInstanceId,
        release_vel: [f32; 2],
    },
    DropCarried {
        carrier: EntityInstanceId,
        guest: EntityInstanceId,
        dock: Option<(EntityInstanceId, u8, SocketKind)>,
    },
    OccupySocket {
        guest: EntityInstanceId,
        host: EntityInstanceId,
        socket: u8,
    },
    ReleaseSocket {
        guest: EntityInstanceId,
        host: EntityInstanceId,
        socket: u8,
    },
    ModifyCover {
        source: Option<EntityInstanceId>,
        surface: SurfaceRef,
        medium_id: crate::world::MediumId,
        center_x: f32,
        change: CoverChange,
        radius_dip: f32,
    },
    CutDecor {
        source: Option<EntityInstanceId>,
        monitor: MonitorInstanceId,
        pos: [f32; 2],
        radius_dip: f32,
    },
    EmitParticles {
        source: Option<EntityInstanceId>,
        monitor: MonitorInstanceId,
        particle_id: u16,
        pos: [f32; 2],
        speed_dip_s: f32,
        count: u8,
        color_rgba: Option<[u8; 4]>,
    },
    VisualWave {
        source: Option<EntityInstanceId>,
        monitor: MonitorInstanceId,
        pos: [f32; 2],
        facing_right: bool,
        color_rgba: [u8; 4],
        rings: u8,
    },
}

impl WorldCommand {
    pub(super) fn is_cleanup(self) -> bool {
        match self {
            Self::ReleaseSocket { .. } | Self::Drop { .. } | Self::DropCarried { .. } => true,
            Self::Despawn { source, target } => source == Some(target),
            _ => false,
        }
    }

    pub(super) fn remapped(
        mut self,
        remap: &impl Fn(EntityInstanceId) -> Option<EntityInstanceId>,
    ) -> Option<Self> {
        match &mut self {
            Self::DropCarried {
                carrier,
                guest,
                dock,
            } => {
                *carrier = remap(*carrier)?;
                *guest = remap(*guest)?;
                if let Some((host, _, _)) = dock {
                    *host = remap(*host)?;
                }
                Some(self)
            }
            Self::LaunchProjectile { source, target, .. } => {
                *source = remap(*source)?;
                *target = target.and_then(remap);
                Some(self)
            }
            Self::SetStage { source, .. }
            | Self::Drop {
                carrier: source, ..
            } => {
                *source = remap(*source)?;
                Some(self)
            }
            Self::PickUp {
                carrier: guest,
                target: host,
                ..
            }
            | Self::OccupySocket { guest, host, .. }
            | Self::ReleaseSocket { guest, host, .. } => {
                *guest = remap(*guest)?;
                *host = remap(*host)?;
                Some(self)
            }
            Self::Damage { source, target, .. } | Self::Heal { source, target, .. } => {
                *target = remap(*target)?;
                *source = source.and_then(remap);
                Some(self)
            }
            Self::SpawnChild {
                source,
                blueprint_slot: None,
                ..
            }
            | Self::VisualWave { source, .. } => {
                *source = source.and_then(remap);
                Some(self)
            }
            _ => self.remap_with_source(remap),
        }
    }

    fn remap_with_source(
        mut self,
        remap: &impl Fn(EntityInstanceId) -> Option<EntityInstanceId>,
    ) -> Option<Self> {
        let source = match &mut self {
            Self::DeliverPart {
                source,
                host,
                part_entity,
                ..
            } => {
                *host = remap(*host)?;
                *part_entity = remap(*part_entity)?;
                source
            }
            Self::Despawn { source, target }
            | Self::SweepDebris { source, target }
            | Self::Impulse { source, target, .. }
            | Self::Startle { source, target }
            | Self::Shake { source, target, .. }
            | Self::DetachPart {
                source,
                host: target,
                ..
            } => {
                *target = remap(*target)?;
                source
            }
            Self::SpawnChild { source, .. }
            | Self::ModifyCover { source, .. }
            | Self::CutDecor { source, .. }
            | Self::EmitParticles { source, .. } => source,
            _ => return Some(self),
        };
        if let Some(id) = source {
            *id = remap(*id)?;
        }
        Some(self)
    }

    pub const fn source(&self) -> Option<EntityInstanceId> {
        match *self {
            Self::SetStage { source, .. } | Self::LaunchProjectile { source, .. } => Some(source),
            Self::Despawn { source, .. }
            | Self::SweepDebris { source, .. }
            | Self::Damage { source, .. }
            | Self::Heal { source, .. }
            | Self::Impulse { source, .. }
            | Self::Startle { source, .. }
            | Self::Shake { source, .. }
            | Self::SpawnChild { source, .. }
            | Self::DeliverPart { source, .. }
            | Self::DetachPart { source, .. }
            | Self::ModifyCover { source, .. }
            | Self::CutDecor { source, .. }
            | Self::EmitParticles { source, .. }
            | Self::VisualWave { source, .. } => source,
            Self::PickUp { carrier, .. }
            | Self::Drop { carrier, .. }
            | Self::DropCarried { carrier, .. } => Some(carrier),
            Self::OccupySocket { guest, .. } | Self::ReleaseSocket { guest, .. } => Some(guest),
        }
    }

    pub const fn target_entity(&self) -> Option<EntityInstanceId> {
        match *self {
            Self::LaunchProjectile { target, .. } => target,
            Self::SetStage { source, .. } => Some(source),
            Self::Despawn { target, .. }
            | Self::SweepDebris { target, .. }
            | Self::Damage { target, .. }
            | Self::Heal { target, .. }
            | Self::Impulse { target, .. }
            | Self::Startle { target, .. }
            | Self::Shake { target, .. }
            | Self::PickUp { target, .. } => Some(target),
            Self::DeliverPart { host, .. }
            | Self::DetachPart { host, .. }
            | Self::OccupySocket { host, .. }
            | Self::ReleaseSocket { host, .. } => Some(host),
            Self::Drop { carrier, .. } => Some(carrier),
            Self::DropCarried { guest, .. } => Some(guest),
            Self::SpawnChild { .. }
            | Self::ModifyCover { .. }
            | Self::CutDecor { .. }
            | Self::EmitParticles { .. }
            | Self::VisualWave { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueuedWorldCommand {
    pub(super) budget: usize,
    pub(crate) rule: Option<u8>,
    pub source_slot: u32,
    pub seq: u32,
    pub cmd: WorldCommand,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct MonitorBudget {
    pub(super) monitor: Option<MonitorInstanceId>,
    pub(super) active: usize,
    pub(super) deferred: usize,
    pub(super) cleanup: usize,
}

#[derive(Debug)]
pub struct WorldCommandBuffer {
    pub(super) budgets: Vec<MonitorBudget>,
    pub(super) active: Vec<QueuedWorldCommand>,
    pub(super) deferred: Vec<QueuedWorldCommand>,
    pub(super) cleanup: Vec<QueuedWorldCommand>,
    pub(crate) hits: Vec<crate::world::SpatialHit>,
    pub(super) max_commands: usize,
    pub(super) next_seq: u32,
    pub(crate) emitting_rule: Option<u8>,
    pub(super) dropped_this_tick: u32,
}

impl Clone for WorldCommandBuffer {
    fn clone(&self) -> Self {
        let mut copy = Self::with_arena_capacity(self.max_commands / COMMANDS_PER_ENTITY_SLOT);
        copy.reserve_monitors(self.budgets.capacity());
        copy.budgets.clone_from(&self.budgets);
        copy.active.extend_from_slice(&self.active);
        copy.deferred.extend_from_slice(&self.deferred);
        copy.cleanup.extend_from_slice(&self.cleanup);
        copy.hits.extend_from_slice(&self.hits);
        copy.next_seq = self.next_seq;
        copy.emitting_rule = self.emitting_rule;
        copy.dropped_this_tick = self.dropped_this_tick;
        copy
    }
}

impl Default for WorldCommandBuffer {
    fn default() -> Self {
        Self::with_arena_capacity(DEFAULT_ARENA_CAPACITY)
    }
}

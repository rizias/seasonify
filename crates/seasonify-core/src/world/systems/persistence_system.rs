use crate::geometry::MonitorInstanceId;
use crate::world::entity::{EntityFlags, EntityInstance};
use crate::world::gen_arena::GenArena;
use crate::world::types::EntityDefId;
use crate::world::{ContentRegistry, EntityInstanceId, MAX_BLUEPRINT_DEPTH};

pub const SNAPSHOT_INTERVAL_SEC: f32 = 60.0;

pub(crate) fn attached_parent<'a>(
    ent: &EntityInstance,
    arena: &'a GenArena<EntityInstance>,
) -> Option<(EntityInstanceId, &'a EntityInstance)> {
    let id = ent.assembly.parent?;
    let host = arena.get(id)?;
    host.assembly
        .filled
        .contains(usize::from(ent.assembly.parent_part))
        .then_some((id, host))
}

pub(crate) fn persists_with_world<'a>(
    mut ent: &'a EntityInstance,
    arena: &'a GenArena<EntityInstance>,
    registry: &ContentRegistry,
) -> bool {
    for _ in 0..=MAX_BLUEPRINT_DEPTH {
        if registry
            .compiled_by_id(ent.def)
            .is_some_and(|d| d.flags.contains(EntityFlags::PERSISTENT))
        {
            return true;
        }
        let Some((_, parent)) = attached_parent(ent, arena) else {
            return false;
        };
        ent = parent;
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersistentEntityRecord {
    pub def: EntityDefId,
    pub monitor: MonitorInstanceId,
    pub pos: [f32; 2],
    pub stage: u8,
    pub charges: u8,
    pub hp: f32,
    pub filled_parts_bits: [u64; 4],
}

#[derive(Debug, Clone, Default)]
pub struct PersistenceState {
    elapsed_since_snapshot_sec: f32,
    snapshot_epoch: u64,
    records: Vec<PersistentEntityRecord>,
}

impl PersistenceState {
    pub(crate) fn reserve(&mut self, capacity: usize) {
        self.records
            .reserve(capacity.saturating_sub(self.records.len()));
    }

    pub fn snapshot_epoch(&self) -> u64 {
        self.snapshot_epoch
    }

    pub fn records(&self) -> &[PersistentEntityRecord] {
        &self.records
    }

    pub fn capture_now(&mut self, arena: &GenArena<EntityInstance>) {
        self.records.clear();
        for (_, ent) in arena.iter() {
            if !ent.flags.contains(EntityFlags::PERSISTENT) {
                continue;
            }
            self.records.push(PersistentEntityRecord {
                def: ent.def,
                monitor: ent.monitor,
                pos: ent.kin.pos,
                stage: ent.life.stage,
                charges: ent.life.charges,
                hp: ent.life.hp,
                filled_parts_bits: ent.assembly.filled.0,
            });
        }
        self.snapshot_epoch = self.snapshot_epoch.saturating_add(1);
    }
}

pub fn persistence_tick(
    dt_sec: f32,
    arena: &GenArena<EntityInstance>,
    state: &mut PersistenceState,
) -> bool {
    if !dt_sec.is_finite() || dt_sec <= 0.0 {
        return false;
    }
    state.elapsed_since_snapshot_sec += dt_sec;
    if state.elapsed_since_snapshot_sec < SNAPSHOT_INTERVAL_SEC {
        return false;
    }
    state.elapsed_since_snapshot_sec %= SNAPSHOT_INTERVAL_SEC;
    state.capture_now(arena);
    true
}

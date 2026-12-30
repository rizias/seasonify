use super::*;

pub const MIN_ARENA_CAPACITY: usize = 16;

pub const MAX_ARENA_CAPACITY: usize = 65_536;

pub const DEFAULT_ARENA_CAPACITY: usize = 512;

pub const SPATIAL_CELL_DIP: f32 = 64.0;

pub(super) const SPATIAL_BUCKET_COUNT: usize = 256;

pub(super) const SPATIAL_BUCKET_MASK: usize = SPATIAL_BUCKET_COUNT - 1;

pub fn clamp_arena_capacity(requested: usize) -> usize {
    requested.clamp(MIN_ARENA_CAPACITY, MAX_ARENA_CAPACITY)
}

#[derive(Debug, Clone)]
pub(super) enum SlotState<T> {
    Occupied(T),
    Free { next_free: Option<u32> },
}

#[derive(Debug, Clone)]
pub(super) struct GenSlot<T> {
    pub(super) generation: u32,
    pub(super) state: SlotState<T>,
}

#[derive(Debug, Clone)]
pub struct GenArena<T> {
    pub(super) slots: Box<[GenSlot<T>]>,
    pub(super) free_head: Option<u32>,
    pub(super) len: usize,
    pub(super) generation_floor: u32,
    pub(crate) spawn_seq: u64,
    pub(crate) spawn_ordinals:
        std::collections::HashMap<(MonitorInstanceId, crate::world::EntityDefId), u64>,
}

impl<T> Default for GenArena<T> {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_ARENA_CAPACITY)
    }
}

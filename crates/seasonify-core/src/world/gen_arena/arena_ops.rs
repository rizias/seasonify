use super::*;

impl<T> GenArena<T> {
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.min(u32::MAX as usize);
        let mut vec = Vec::with_capacity(cap);
        for idx in 0..cap {
            let next_free = if idx + 1 < cap {
                u32::try_from(idx + 1).ok()
            } else {
                None
            };
            vec.push(GenSlot {
                generation: 1,
                state: SlotState::Free { next_free },
            });
        }
        let free_head = if cap > 0 { Some(0) } else { None };
        Self {
            slots: vec.into_boxed_slice(),
            free_head,
            len: 0,
            generation_floor: 1,
            spawn_seq: 0,
            spawn_ordinals: std::collections::HashMap::default(),
        }
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn is_full(&self) -> bool {
        self.len >= self.slots.len()
    }

    pub fn insert(&mut self, val: T) -> Option<EntityInstanceId> {
        if self.len >= self.slots.len() {
            return None;
        }
        let slot_u32 = self.free_head?;
        let idx = usize::try_from(slot_u32).ok()?;
        let slot = self.slots.get_mut(idx)?;
        let SlotState::Free { next_free } = slot.state else {
            return None;
        };
        self.free_head = next_free;
        slot.state = SlotState::Occupied(val);
        self.len += 1;
        Some(EntityInstanceId {
            slot: slot_u32,
            generation: slot.generation,
        })
    }

    pub fn get(&self, id: EntityInstanceId) -> Option<&T> {
        let idx = usize::try_from(id.slot).ok()?;
        let slot = self.slots.get(idx)?;
        if slot.generation != id.generation {
            return None;
        }
        match &slot.state {
            SlotState::Occupied(val) => Some(val),
            SlotState::Free { .. } => None,
        }
    }

    pub fn get_mut(&mut self, id: EntityInstanceId) -> Option<&mut T> {
        let idx = usize::try_from(id.slot).ok()?;
        let slot = self.slots.get_mut(idx)?;
        if slot.generation != id.generation {
            return None;
        }
        match &mut slot.state {
            SlotState::Occupied(val) => Some(val),
            SlotState::Free { .. } => None,
        }
    }

    pub fn remove(&mut self, id: EntityInstanceId) -> Option<T> {
        let idx = usize::try_from(id.slot).ok()?;
        let slot = self.slots.get_mut(idx)?;
        if slot.generation != id.generation || matches!(slot.state, SlotState::Free { .. }) {
            return None;
        }
        let prev = std::mem::replace(
            &mut slot.state,
            SlotState::Free {
                next_free: self.free_head,
            },
        );
        slot.generation = next_non_zero_gen(slot.generation);
        self.free_head = Some(id.slot);
        self.len = self.len.saturating_sub(1);
        match prev {
            SlotState::Occupied(val) => Some(val),
            SlotState::Free { .. } => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (EntityInstanceId, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(idx, slot)| match &slot.state {
                SlotState::Occupied(val) => Some((
                    EntityInstanceId {
                        slot: idx as u32,
                        generation: slot.generation,
                    },
                    val,
                )),
                SlotState::Free { .. } => None,
            })
            .take(self.len)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (EntityInstanceId, &mut T)> {
        self.slots
            .iter_mut()
            .enumerate()
            .filter_map(|(idx, slot)| {
                let generation = slot.generation;
                match &mut slot.state {
                    SlotState::Occupied(val) => Some((
                        EntityInstanceId {
                            slot: idx as u32,
                            generation,
                        },
                        val,
                    )),
                    SlotState::Free { .. } => None,
                }
            })
            .take(self.len)
    }

    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            if matches!(slot.state, SlotState::Occupied(_)) {
                slot.generation = next_non_zero_gen(slot.generation);
            }
            slot.state = SlotState::Free { next_free: None };
        }
        self.rebuild_free_list();
    }

    pub fn evict_one_evictable<F, Score>(
        &mut self,
        evict_priority: F,
    ) -> Option<(EntityInstanceId, T)>
    where
        F: FnMut(&T) -> Option<Score>,
        Score: Into<f64>,
    {
        let id = self.eviction_candidate(evict_priority)?;
        Some((id, self.remove(id)?))
    }

    pub(crate) fn insertion_slot<Score: Into<f64>>(
        &self,
        evict_priority: impl FnMut(&T) -> Option<Score>,
    ) -> Option<(EntityInstanceId, Option<EntityInstanceId>)> {
        if let Some(slot) = self.free_head {
            return Some((
                EntityInstanceId {
                    slot,
                    generation: self.slots[slot as usize].generation,
                },
                None,
            ));
        }
        let victim = self.eviction_candidate(evict_priority)?;
        let id = EntityInstanceId {
            slot: victim.slot,
            generation: next_non_zero_gen(victim.generation),
        };
        Some((id, Some(victim)))
    }

    pub(super) fn eviction_candidate<Score: Into<f64>>(
        &self,
        mut evict_priority: impl FnMut(&T) -> Option<Score>,
    ) -> Option<EntityInstanceId> {
        let mut best: Option<(EntityInstanceId, f64)> = None;
        for (idx, slot) in self.slots.iter().enumerate() {
            let SlotState::Occupied(val) = &slot.state else {
                continue;
            };
            let Some(score) = evict_priority(val) else {
                continue;
            };
            let score = score.into();
            if score.is_nan() {
                continue;
            }
            let candidate_id = EntityInstanceId {
                slot: idx as u32,
                generation: slot.generation,
            };
            if best.is_none_or(|(_, best_score)| score < best_score) {
                best = Some((candidate_id, score));
            }
        }
        best.map(|(id, _)| id)
    }

    pub fn rebuild_with_capacity<F>(&mut self, new_capacity: usize, is_evictable: F)
    where
        F: FnMut(&T) -> bool,
    {
        let _ = self.rebuild_with_capacity_remapped(new_capacity, is_evictable);
    }

    pub fn rebuild_with_capacity_remapped<F>(
        &mut self,
        new_capacity: usize,
        is_evictable: F,
    ) -> Vec<(EntityInstanceId, EntityInstanceId)>
    where
        F: FnMut(&T) -> bool,
    {
        let new_cap = new_capacity.min(u32::MAX as usize);
        if self.len > new_cap {
            self.drop_excess_for_rebuild(new_cap, is_evictable);
        }
        if new_cap < self.slots.len() {
            self.advance_generation_floor_from_tail(new_cap);
        }
        let remapped = self.relocate_slots_to_capacity(new_cap);
        self.rebuild_free_list();
        remapped
    }

    pub(super) fn drop_excess_for_rebuild<F>(&mut self, target_cap: usize, mut is_evictable: F)
    where
        F: FnMut(&T) -> bool,
    {
        for slot in self.slots.iter_mut().rev() {
            if self.len <= target_cap {
                return;
            }
            if matches!(&slot.state, SlotState::Occupied(val) if is_evictable(val)) {
                slot.state = SlotState::Free { next_free: None };
                slot.generation = next_non_zero_gen(slot.generation);
                self.len -= 1;
            }
        }
        for slot in self.slots.iter_mut().rev() {
            if self.len <= target_cap {
                return;
            }
            if matches!(slot.state, SlotState::Occupied(_)) {
                slot.state = SlotState::Free { next_free: None };
                slot.generation = next_non_zero_gen(slot.generation);
                self.len -= 1;
            }
        }
    }

    pub(super) fn advance_generation_floor_from_tail(&mut self, new_cap: usize) {
        for slot in &self.slots[new_cap..] {
            let needed = next_non_zero_gen(slot.generation);
            if needed > self.generation_floor {
                self.generation_floor = needed;
            }
        }
    }

    pub(super) fn relocate_slots_to_capacity(
        &mut self,
        new_cap: usize,
    ) -> Vec<(EntityInstanceId, EntityInstanceId)> {
        let old_vec = std::mem::take(&mut self.slots).into_vec();
        let mut new_vec = Vec::with_capacity(new_cap);
        let mut remapped = Vec::with_capacity(self.len.min(new_cap));
        let mut write_free = 0usize;
        for (idx, slot) in old_vec.into_iter().enumerate() {
            let old_gen = slot.generation;
            if idx < new_cap {
                if matches!(slot.state, SlotState::Occupied(_)) {
                    let id = EntityInstanceId {
                        slot: idx as u32,
                        generation: old_gen,
                    };
                    remapped.push((id, id));
                }
                new_vec.push(slot);
            } else if let SlotState::Occupied(val) = slot.state {
                while write_free < new_vec.len()
                    && matches!(new_vec[write_free].state, SlotState::Occupied(_))
                {
                    write_free += 1;
                }
                if let Some(dst) = new_vec.get_mut(write_free) {
                    let dst_gen = dst.generation;
                    dst.state = SlotState::Occupied(val);
                    remapped.push((
                        EntityInstanceId {
                            slot: idx as u32,
                            generation: old_gen,
                        },
                        EntityInstanceId {
                            slot: write_free as u32,
                            generation: dst_gen,
                        },
                    ));
                    write_free += 1;
                }
            }
        }
        while new_vec.len() < new_cap {
            new_vec.push(GenSlot {
                generation: self.generation_floor,
                state: SlotState::Free { next_free: None },
            });
        }
        self.slots = new_vec.into_boxed_slice();
        remapped
    }

    pub(super) fn rebuild_free_list(&mut self) {
        let mut free_head = None;
        let mut count = 0usize;
        for (idx, slot) in self.slots.iter_mut().enumerate().rev() {
            match &mut slot.state {
                SlotState::Occupied(_) => {
                    count += 1;
                }
                SlotState::Free { next_free } => {
                    *next_free = free_head;
                    free_head = u32::try_from(idx).ok();
                }
            }
        }
        self.free_head = free_head;
        self.len = count;
    }
}

pub(super) const fn next_non_zero_gen(cur: u32) -> u32 {
    let next = cur.wrapping_add(1);
    if next == 0 { 1 } else { next }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialCellEntry {
    pub id: EntityInstanceId,
    pub monitor: MonitorInstanceId,
    pub x_px: f32,
    pub y_px: f32,
    pub vx_px_s: f32,
    pub vy_px_s: f32,
    pub tag_mask_or_id: u32,
    pub tags: TagMask,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialHit {
    pub id: EntityInstanceId,
    pub pos_px: LocalPointPx,
    pub dist_px: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct SpatialQuery {
    pub monitor: MonitorInstanceId,
    pub origin_px: LocalPointPx,
    pub radius_dip: f32,
    pub tag_mask_or_id: u32,
    pub dpi_scale: f32,
    pub exclude: Option<EntityInstanceId>,
}

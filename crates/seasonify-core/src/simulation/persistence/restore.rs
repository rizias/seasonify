use super::*;
use crate::occlusion::ground_baseline_for_monitor;
use crate::world::{PartMask, SplitMix64, systems::monitor_ground_local_y};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreReport {
    Queued,
    PackMismatch,
    Invalid(&'static str),
    Restored { entities: usize, cover: usize },
}

impl SimulationWorld {
    pub fn queue_world_snapshot(&mut self, snapshot: WorldSnapshot) {
        self.pending_snapshot = Some(snapshot);
    }

    pub fn restore_world_snapshot(&mut self, snapshot: &WorldSnapshot) -> RestoreReport {
        self.pending_snapshot = None;
        let order = match snapshot.validated_order() {
            Ok(order) => order,
            Err(reason) => return RestoreReport::Invalid(reason),
        };
        let mut scope = self.world_arena.topology.scope.clone();
        let exclusive = scope.exclusive;
        self.switch_world(exclusive);
        scope.exclusive = if self.layout.monitors.is_empty() {
            snapshot
                .exclusive_world_pack_id
                .as_deref()
                .and_then(|id| self.content_registry.resolve_world_pack(id))
        } else {
            exclusive
        };
        if !snapshot.matches_packs(&self.content_registry, &scope) {
            return RestoreReport::PackMismatch;
        }
        if self.layout.monitors.is_empty() {
            self.queue_world_snapshot(snapshot.clone());
            return RestoreReport::Queued;
        }
        let ctx = RestoreContext {
            registry: &self.content_registry,
            monitors: &self.layout.monitors,
            scope: &scope,
            seed: self.seed,
        };
        let arena = self.world_arena.entities_mut();
        ctx.restore_entities(arena, &snapshot.entities, &order);
        let entities = arena.len();
        let cover = ctx.restore_cover(&mut self.world_arena.cover, &snapshot.cover);
        RestoreReport::Restored { entities, cover }
    }
}

impl WorldSnapshot {
    fn matches_packs(
        &self,
        registry: &ContentRegistry,
        scope: &crate::world::registry::ActiveWorldScope,
    ) -> bool {
        let active = scope.exclusive.and_then(|id| registry.pack_metadata(id));
        if self.exclusive_world_pack_id.as_deref() != active.map(|p| p.pack_id.as_str()) {
            return false;
        }
        let mut count = 0;
        for id in registry
            .pack_indices()
            .filter(|&id| registry.pack_active(id, scope))
        {
            let Some(pack) = registry.pack_metadata(id) else {
                return false;
            };
            if self.packs.get(&pack.pack_id) != Some(&pack.version) {
                return false;
            }
            count += 1;
        }
        count == self.packs.len()
    }
}

struct RestoreContext<'a> {
    registry: &'a ContentRegistry,
    monitors: &'a [MonitorState],
    scope: &'a crate::world::registry::ActiveWorldScope,
    seed: u64,
}

impl RestoreContext<'_> {
    fn monitor(&self, key: &DisplayKey) -> Option<&MonitorState> {
        self.monitors.iter().find(|m| &m.display_key == key)
    }

    fn restore_entities(
        &self,
        arena: &mut GenArena<EntityInstance>,
        saved: &[SavedEntity],
        order: &[usize],
    ) {
        let mut handles = vec![None; saved.len()];
        for &index in order {
            let entity = &saved[index];
            let parent = entity.assembly.parent.and_then(|i| handles[i as usize]);
            if entity.assembly.parent.is_some() && parent.is_none() {
                continue;
            }
            if let Some(id) = self.insert(arena, entity, parent) {
                handles[index] = Some(id);
                self.restore_socket(arena, entity, id, &handles);
            } else if let Some(parent) = parent.and_then(|id| arena.get_mut(id)) {
                parent
                    .assembly
                    .filled
                    .remove(usize::from(entity.assembly.part_index));
            }
        }
    }

    fn insert(
        &self,
        arena: &mut GenArena<EntityInstance>,
        saved: &SavedEntity,
        parent: Option<EntityInstanceId>,
    ) -> Option<EntityInstanceId> {
        let def = self.registry.compiled_for(&saved.entity_id)?;
        if self.registry.entity_by_id(def.def_id)?.id != saved.entity_id
            || !self.registry.pack_active(def.pack_index, self.scope)
            || (parent.is_none() && !def.flags.contains(EntityFlags::PERSISTENT))
        {
            return None;
        }
        let mon = self
            .monitor(&saved.monitor_key)
            .or_else(|| {
                self.monitors
                    .iter()
                    .find(|m| m.bounds.left == 0 && m.bounds.top == 0)
            })
            .or_else(|| self.monitors.first())?;
        let flags = if saved.from_parent || def.spawn_count == 0 {
            EntityFlags::FROM_PARENT
        } else {
            EntityFlags::NONE
        };
        let mut ent = arena.spawn_instance(def, mon.id, self.seed, flags);
        saved.restore_state(&mut ent, mon);
        ent.tags = saved.tags.as_ref().map_or_else(
            || stage_tags(def, saved.stage),
            |tags| self.registry.tags().mask(tags),
        );
        ent.tags.remove_tag(TagInterner::CARRIED);
        if let Some(host) = parent {
            let root = arena.get(host)?;
            let slot = saved.assembly.part_index;
            let bp = self.registry.compiled_by_id(root.def)?.blueprint_id?;
            self.registry.blueprint(bp)?.parts.get(usize::from(slot))?;
            ent.monitor = root.monitor;
            ent.assembly.parent = Some(host);
            ent.assembly.parent_part = slot;
            ent.anchor = Anchor::Socket { host, socket: slot };
            ent.kin.grounded = true;
        }
        arena.insert_entity(ent)
    }

    fn restore_socket(
        &self,
        arena: &mut GenArena<EntityInstance>,
        entity: &SavedEntity,
        id: EntityInstanceId,
        handles: &[Option<EntityInstanceId>],
    ) {
        let SavedAnchor::Socket { host, socket } = entity.anchor else {
            return;
        };
        let Some(&Some(host)) = handles.get(host as usize) else {
            return;
        };
        if entity.assembly.parent.is_some() || host == id {
            return;
        }
        let Some(owner) = arena.get_mut(host) else {
            return;
        };
        let slot = usize::from(socket);
        let Some(def) = self
            .registry
            .compiled_by_id(owner.def)
            .and_then(|d| d.sockets.get(slot))
        else {
            return;
        };
        let Some(count) = owner.assembly.socket_occupancy.get_mut(slot) else {
            return;
        };
        if *count < def.capacity {
            *count += 1;
            let monitor = owner.monitor;
            if let Some(guest) = arena.get_mut(id) {
                guest.monitor = monitor;
                guest.anchor = Anchor::Socket { host, socket };
                guest.kin.grounded = true;
            }
        }
    }

    fn restore_cover(
        &self,
        cover: &mut crate::world::systems::CoverField,
        strips: &[SavedCoverStrip],
    ) -> usize {
        let mut count = 0;
        for strip in strips {
            let Some(mon) = self.monitor(&strip.monitor_key) else {
                continue;
            };
            let Some(id) = self.registry.medium_id_for(&strip.medium_id) else {
                continue;
            };
            let Some(def) = self.registry.medium_by_id(id) else {
                continue;
            };
            if self.registry.pack_active(def.pack_index, self.scope) {
                cover.restore_ground(mon, id, def, &strip.heights, strip.dpi_scale);
                count += 1;
            }
        }
        count
    }
}

impl SavedEntity {
    fn restore_state(&self, ent: &mut EntityInstance, mon: &MonitorState) {
        ent.life = LifeState {
            stage: self.stage,
            stage_t: self.stage_time,
            charges: self.charges,
            charge_t: self.charge_time,
            hp: self.hp,
            ttl: self.ttl,
            age_sec: self.age_sec,
        };
        ent.genome = Genome {
            size_mul: self.scale,
            tempo_mul: self.tempo_mul,
            appetite: self.appetite,
            boldness: self.boldness,
        };
        ent.rng = SplitMix64::from_raw_state(self.rng);
        ent.assembly.filled = PartMask(self.assembly.filled);
        ent.kin.facing_right = self.facing_right;
        let scale = monitor_dpi_scale(mon);
        let width = mon.bounds.width().max(1) as f32;
        let height = mon.bounds.height() as f32;
        let x = (self.x_dip * scale).clamp(0.0, width - 1.0);
        ent.kin.pos = [x, (self.y_dip * scale).clamp(0.0, height)];
        let (surface, y) = match self.anchor {
            SavedAnchor::Free | SavedAnchor::Socket { .. } => return,
            SavedAnchor::ScreenTop => (SurfaceRef::ScreenTop(mon.id), 0.0),
            SavedAnchor::ScreenBottom => (SurfaceRef::ScreenBottom(mon.id), height),
            SavedAnchor::WindowTop | SavedAnchor::WindowBottom | SavedAnchor::TaskbarTop => {
                match ground_baseline_for_monitor(mon).0 {
                    SurfaceKey::Taskbar { .. } => {
                        (SurfaceRef::TaskbarTop(mon.id), monitor_ground_local_y(mon))
                    }
                    _ => (SurfaceRef::ScreenBottom(mon.id), height),
                }
            }
        };
        ent.kin.pos[1] = y.clamp(0.0, height);
        ent.anchor = Anchor::Surface {
            surface,
            offset_x: x,
        };
        ent.kin.grounded = true;
    }
}

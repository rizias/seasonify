use super::SimulationWorld;
use crate::geometry::{DisplayKey, MonitorInstanceId, MonitorState, SurfaceKey};
use crate::world::systems::persistence_system::{attached_parent, persists_with_world};
use crate::world::systems::{monitor_dpi_scale, system_ctx::stage_tags};
use crate::world::{
    Anchor, ContentRegistry, EntityDefId, EntityFlags, EntityInstance, EntityInstanceId, GenArena,
    Genome, LifeState, MAX_ARENA_CAPACITY, MAX_BLUEPRINT_DEPTH, MediumId, PackIndex, PartMask,
    SurfaceRef, TagId, TagInterner, TagMask,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

mod restore;
pub use restore::RestoreReport;
#[cfg(test)]
mod tests;

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldSnapshot {
    pub schema_version: u32,
    pub packs: BTreeMap<String, String>,
    pub exclusive_world_pack_id: Option<String>,
    pub entities: Vec<SavedEntity>,
    pub cover: Vec<SavedCoverStrip>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SavedAnchor {
    Free,
    TaskbarTop,
    ScreenBottom,
    ScreenTop,
    WindowTop,
    WindowBottom,
    Socket { host: u32, socket: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAssembly {
    pub filled: [u64; 4],
    pub parent: Option<u32>,
    pub part_index: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedEntity {
    pub entity_id: String,
    pub monitor_key: DisplayKey,
    pub anchor: SavedAnchor,
    pub x_dip: f32,
    pub y_dip: f32,
    pub facing_right: bool,
    pub scale: f32,
    pub tempo_mul: f32,
    pub appetite: f32,
    pub boldness: f32,
    pub stage: u8,
    pub stage_time: f32,
    pub charges: u8,
    pub charge_time: f32,
    pub hp: f32,
    pub ttl: Option<f32>,
    pub age_sec: f64,
    pub rng: u64,
    pub assembly: SavedAssembly,
    pub from_parent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroundSurface {
    TaskbarTop,
    ScreenBottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedCoverStrip {
    pub monitor_key: DisplayKey,
    pub surface: GroundSurface,
    pub medium_id: String,
    pub dpi_scale: f32,
    pub heights: Vec<f32>,
}

struct CapturedEntity {
    def: EntityDefId,
    monitor: MonitorInstanceId,
    anchor: Anchor,
    pos: [f32; 2],
    facing_right: bool,
    genome: Genome,
    life: LifeState,
    rng: u64,
    filled: [u64; 4],
    parent: Option<EntityInstanceId>,
    part_index: u8,
    from_parent: bool,
    tags: TagMask,
}

struct CapturedStrip {
    monitor: MonitorInstanceId,
    surface: GroundSurface,
    medium: MediumId,
    samples: Range<usize>,
}

#[derive(Default)]
pub struct WorldSnapshotMirror {
    packs: Vec<PackIndex>,
    exclusive: Option<PackIndex>,
    monitors: Arc<[MonitorState]>,
    entities: Vec<CapturedEntity>,
    indices: Vec<Option<(EntityInstanceId, u32)>>,
    cover: Vec<CapturedStrip>,
    samples: Vec<f32>,
}

impl WorldSnapshotMirror {
    pub fn new(world: &SimulationWorld) -> Self {
        let mut mirror = Self::default();
        mirror.prepare(world);
        mirror
    }

    pub fn prepare(&mut self, world: &SimulationWorld) {
        let arena = world.world_arena();
        let capacity = arena.entity_capacity();
        self.indices.resize(capacity, None);
        reserve(&mut self.entities, capacity);
        reserve(&mut self.packs, world.content_registry.pack_indices().len());
        let (strips, samples) = arena
            .cover()
            .ground_strips()
            .fold((0, 0), |(n, total), (_, heights)| {
                (n + 1, total + heights.len())
            });
        reserve(&mut self.cover, strips);
        reserve(&mut self.samples, samples);
    }

    fn capture_entities(&mut self, arena: &GenArena<EntityInstance>, registry: &ContentRegistry) {
        self.indices.fill(None);
        self.entities.clear();
        for (id, ent) in arena.iter() {
            if !persists_with_world(ent, arena, registry) {
                continue;
            }
            self.indices[id.slot as usize] = Some((id, self.entities.len() as u32));
            self.entities.push(CapturedEntity {
                def: ent.def,
                monitor: ent.monitor,
                anchor: ent.anchor,
                pos: ent.kin.pos,
                facing_right: ent.kin.facing_right,
                genome: ent.genome,
                life: ent.life,
                rng: ent.rng.state(),
                filled: ent.assembly.filled.0,
                parent: attached_parent(ent, arena).map(|(id, _)| id),
                part_index: ent.assembly.parent_part,
                from_parent: ent.flags.contains(EntityFlags::FROM_PARENT),
                tags: ent.tags,
            });
        }
    }

    fn index(&self, id: EntityInstanceId) -> Option<u32> {
        let (live, index) = self.indices.get(id.slot as usize).copied().flatten()?;
        (live == id).then_some(index)
    }

    fn monitor(&self, id: MonitorInstanceId) -> Option<&MonitorState> {
        self.monitors.iter().find(|m| m.id == id)
    }

    fn anchor(&self, anchor: Anchor) -> SavedAnchor {
        match anchor {
            Anchor::Free => SavedAnchor::Free,
            Anchor::Socket { host, socket } => {
                self.index(host)
                    .map_or(SavedAnchor::Free, |host| SavedAnchor::Socket {
                        host,
                        socket,
                    })
            }
            Anchor::Surface { surface, .. } => match surface {
                SurfaceRef::TaskbarTop(_) => SavedAnchor::TaskbarTop,
                SurfaceRef::ScreenBottom(_) => SavedAnchor::ScreenBottom,
                SurfaceRef::ScreenTop(_) => SavedAnchor::ScreenTop,
                SurfaceRef::WindowTop(_) => SavedAnchor::WindowTop,
                SurfaceRef::WindowBottom(_) => SavedAnchor::WindowBottom,
            },
        }
    }
}

fn reserve<T>(vec: &mut Vec<T>, needed: usize) {
    vec.reserve(needed.saturating_sub(vec.len()));
}

impl SimulationWorld {
    pub fn registry_arc(&self) -> Arc<ContentRegistry> {
        Arc::clone(&self.content_registry)
    }

    pub fn capture_world_mirror(&self, mirror: &mut WorldSnapshotMirror) -> bool {
        let arena = &self.world_arena;
        let registry = &self.content_registry;
        if mirror.indices.len() < arena.entity_capacity()
            || mirror.packs.capacity() < registry.pack_indices().len()
            || self.layout.monitors.is_empty()
        {
            return false;
        }
        mirror.cover.clear();
        mirror.samples.clear();
        for ((monitor, surface, medium), heights) in arena.cover().ground_strips() {
            let start = mirror.samples.len();
            if mirror.cover.len() == mirror.cover.capacity()
                || heights.len() > mirror.samples.capacity() - start
            {
                return false;
            }
            let surface = match surface {
                SurfaceKey::Taskbar { .. } => GroundSurface::TaskbarTop,
                SurfaceKey::MonitorBottomEdge { .. } => GroundSurface::ScreenBottom,
                SurfaceKey::Window { .. } => continue,
            };
            mirror.samples.extend_from_slice(heights);
            mirror.cover.push(CapturedStrip {
                monitor,
                surface,
                medium,
                samples: start..mirror.samples.len(),
            });
        }
        mirror.monitors = Arc::clone(&self.layout.monitors);
        mirror.exclusive = arena.topology.scope.exclusive;
        mirror.packs.clear();
        mirror.packs.extend(
            registry
                .pack_indices()
                .filter(|&i| registry.pack_active(i, &arena.topology.scope)),
        );
        mirror.capture_entities(arena.entities(), registry);
        true
    }
}

impl CapturedEntity {
    fn save(
        &self,
        mirror: &WorldSnapshotMirror,
        registry: &ContentRegistry,
    ) -> Option<SavedEntity> {
        let mon = mirror
            .monitor(self.monitor)
            .or_else(|| mirror.monitors.first())?;
        let dpi = monitor_dpi_scale(mon);
        let def = registry.compiled_by_id(self.def)?;
        let mut tags = self.tags;
        tags.remove_tag(TagInterner::CARRIED);
        let tags = (tags != stage_tags(def, self.life.stage)).then(|| {
            (0..registry.tags().len())
                .filter(|&bit| tags.contains(bit))
                .filter_map(|bit| registry.tags().name(TagId(bit as u16)).map(str::to_owned))
                .collect()
        });
        Some(SavedEntity {
            entity_id: registry.entity_by_id(self.def)?.id.clone(),
            monitor_key: mon.display_key.clone(),
            anchor: mirror.anchor(self.anchor),
            x_dip: self.pos[0] / dpi,
            y_dip: self.pos[1] / dpi,
            facing_right: self.facing_right,
            scale: self.genome.size_mul,
            tempo_mul: self.genome.tempo_mul,
            appetite: self.genome.appetite,
            boldness: self.genome.boldness,
            stage: self.life.stage,
            stage_time: self.life.stage_t,
            charges: self.life.charges,
            charge_time: self.life.charge_t,
            hp: self.life.hp,
            ttl: self.life.ttl,
            age_sec: self.life.age_sec,
            rng: self.rng,
            assembly: SavedAssembly {
                filled: self.filled,
                parent: self.parent.and_then(|id| mirror.index(id)),
                part_index: self.part_index,
            },
            from_parent: self.from_parent,
            tags,
        })
    }
}

impl WorldSnapshot {
    pub fn from_mirror(mirror: &WorldSnapshotMirror, registry: &ContentRegistry) -> Self {
        let packs = mirror
            .packs
            .iter()
            .filter_map(|&id| registry.pack_metadata(id))
            .map(|p| (p.pack_id.clone(), p.version.clone()))
            .collect();
        let exclusive_world_pack_id = mirror
            .exclusive
            .and_then(|id| registry.pack_metadata(id))
            .map(|p| p.pack_id.clone());
        let entities = mirror
            .entities
            .iter()
            .filter_map(|e| e.save(mirror, registry))
            .collect();
        let cover = mirror
            .cover
            .iter()
            .filter_map(|strip| {
                let mon = mirror.monitor(strip.monitor)?;
                Some(SavedCoverStrip {
                    monitor_key: mon.display_key.clone(),
                    surface: strip.surface,
                    medium_id: registry.medium_by_id(strip.medium)?.id.clone(),
                    dpi_scale: monitor_dpi_scale(mon),
                    heights: mirror.samples[strip.samples.clone()].to_vec(),
                })
            })
            .collect();
        Self {
            schema_version: SCHEMA_VERSION,
            packs,
            exclusive_world_pack_id,
            entities,
            cover,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        self.validated_order().map(|_| ())
    }

    fn validated_order(&self) -> Result<Vec<usize>, &'static str> {
        if self.schema_version != SCHEMA_VERSION {
            return Err("unsupported world snapshot schema");
        }
        if self.entities.len() > MAX_ARENA_CAPACITY {
            return Err("too many entities in world snapshot");
        }
        for strip in &self.cover {
            if !strip.dpi_scale.is_finite()
                || strip.dpi_scale <= 0.0
                || strip.heights.is_empty()
                || strip.heights.iter().any(|h| !h.is_finite() || *h < 0.0)
            {
                return Err("invalid world snapshot cover strip");
            }
        }
        let order = self.hosts_first()?;
        let mut occupied = vec![PartMask::EMPTY; order.len()];
        let mut depth = vec![0; order.len()];
        for &index in &order {
            let entity = &self.entities[index];
            if !entity.valid_numbers() {
                return Err("invalid world snapshot entity");
            }
            if let Some(parent) = entity.assembly.parent {
                let host = parent as usize;
                let slot = usize::from(entity.assembly.part_index);
                let filled = PartMask(self.entities[host].assembly.filled);
                if occupied[host].contains(slot) || !filled.contains(slot) {
                    return Err("inconsistent assembly slot");
                }
                occupied[host].insert(slot);
                depth[index] = depth[host] + 1;
                if depth[index] > MAX_BLUEPRINT_DEPTH {
                    return Err("assembly depth exceeded");
                }
            }
        }
        Ok(order)
    }

    fn hosts_first(&self) -> Result<Vec<usize>, &'static str> {
        let mut visits = vec![None; self.entities.len()];
        let mut order = Vec::with_capacity(self.entities.len());
        for start in 0..self.entities.len() {
            let base = order.len();
            let mut next = Some(start);
            while let Some(index) = next {
                let entity = self.entities.get(index).ok_or("missing snapshot host")?;
                if let Some(path) = visits[index] {
                    if path == start {
                        return Err("cyclic snapshot attachment");
                    }
                    break;
                }
                visits[index] = Some(start);
                order.push(index);
                next = entity
                    .assembly
                    .parent
                    .or(match entity.anchor {
                        SavedAnchor::Socket { host, .. } => Some(host),
                        _ => None,
                    })
                    .map(|i| i as usize);
            }
            order[base..].reverse();
        }
        Ok(order)
    }
}

impl SavedEntity {
    fn valid_numbers(&self) -> bool {
        [
            self.x_dip,
            self.y_dip,
            self.appetite,
            self.boldness,
            self.stage_time,
            self.charge_time,
            self.hp,
        ]
        .into_iter()
        .all(f32::is_finite)
            && (0.1..=8.0).contains(&self.scale)
            && (0.1..=8.0).contains(&self.tempo_mul)
            && self.age_sec.is_finite()
            && self.age_sec >= 0.0
            && self.ttl.is_none_or(f32::is_finite)
    }
}

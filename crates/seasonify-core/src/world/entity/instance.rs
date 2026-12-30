use crate::geometry::MonitorInstanceId;
use crate::world::{EntityDefId, EntityInstanceId};

use super::components::{
    Anchor, AnimState, AssemblyState, BrainState, EntityFlags, Genome, Kinematics, LifeState,
    LocomotionState, SplitMix64, TagMask,
};

const EVICTABLE_NO_TTL_BASE_SCORE: f64 = 1.0e9;
const EVICTABLE_MAX_AGE_TIEBREAK: f64 = 1.0e8;

#[derive(Debug, Clone, PartialEq)]
pub struct EntityInstance {
    pub def: EntityDefId,
    pub spawn_seq: u64,
    pub monitor: MonitorInstanceId,
    pub anchor: Anchor,
    pub window_position: Option<u16>,
    pub kin: Kinematics,
    pub loco: LocomotionState,
    pub brain: BrainState,
    pub anim: AnimState,
    pub life: LifeState,
    pub assembly: AssemblyState,
    pub(crate) spawn_parent: Option<EntityInstanceId>,
    pub carry: Option<EntityInstanceId>,
    pub(crate) carried_by: Option<(EntityInstanceId, u8)>,
    pub worn_def: Option<EntityDefId>,
    pub tags: TagMask,
    pub genome: Genome,
    pub rng: SplitMix64,
    pub flags: EntityFlags,
}

impl EntityInstance {
    pub fn new(
        def: EntityDefId,
        spawn_ordinal: u64,
        monitor: MonitorInstanceId,
        world_seed: u64,
    ) -> Self {
        Self {
            def,
            spawn_seq: 0,
            monitor,
            anchor: Anchor::Free,
            window_position: None,
            kin: Kinematics::default(),
            loco: LocomotionState::Static,
            brain: BrainState::for_phase(spawn_ordinal as u32),
            anim: AnimState::default(),
            life: LifeState::default(),
            assembly: AssemblyState::default(),
            spawn_parent: None,
            carry: None,
            carried_by: None,
            worn_def: None,
            tags: TagMask::EMPTY,
            genome: Genome::UNIT,
            rng: SplitMix64::from_entity_seed(world_seed, monitor, u64::from(def.0), spawn_ordinal),
            flags: EntityFlags::NONE,
        }
    }

    pub fn assembly_wave(&self) -> f32 {
        self.construction_clock().wave
    }

    pub fn assembly_settle(&self) -> f32 {
        self.construction_clock().settle
    }

    pub(crate) fn construction_clock(&self) -> super::components::ConstructionClock {
        match self.loco {
            LocomotionState::Building(clock) => clock,
            _ => super::components::ConstructionClock::default(),
        }
    }

    pub const fn is_evictable(&self) -> bool {
        self.flags.contains(EntityFlags::EVICTABLE)
    }

    pub const fn is_persistent(&self) -> bool {
        self.flags.contains(EntityFlags::PERSISTENT)
    }

    pub const fn is_respawning(&self) -> bool {
        self.flags.contains(EntityFlags::RESPAWNING)
    }

    pub fn is_targetable(&self) -> bool {
        !self.is_respawning()
            && match self.loco {
                LocomotionState::Crawling {
                    burrowed,
                    emerge_frac,
                    ..
                } => !burrowed && emerge_frac >= 0.55,
                _ => true,
            }
    }

    pub const fn has_brain(&self) -> bool {
        !self.flags.contains(EntityFlags::NO_BRAIN)
    }

    pub(crate) fn is_live_target(&self) -> bool {
        self.is_targetable()
            && self.life.hp > 0.0
            && !self.flags.contains(EntityFlags::EXITING)
            && self.life.ttl.is_none_or(|ttl| ttl > 0.0)
    }

    pub(crate) fn can_pick_up(&self) -> bool {
        self.is_live_target()
            && self.assembly.parent.is_none()
            && self.carried_by.is_none()
            && !matches!(self.anchor, Anchor::Socket { .. })
    }

    pub(crate) fn release_passenger(
        &mut self,
        monitor: MonitorInstanceId,
        pos: [f32; 2],
        velocity: [f32; 2],
    ) {
        self.carried_by = None;
        self.tags.remove_tag(crate::world::TagInterner::CARRIED);
        self.monitor = monitor;
        self.anchor = Anchor::Free;
        self.kin.pos = pos;
        self.kin.vel = velocity;
        self.kin.grounded = false;
        self.loco = match self.loco {
            LocomotionState::Perching(_)
            | LocomotionState::FreeFlying { .. }
            | LocomotionState::Projectile { .. }
            | LocomotionState::Static => self.loco,
            LocomotionState::PerchingFlight { .. } => LocomotionState::Static,
            LocomotionState::Ballistic { cut, .. } => LocomotionState::Ballistic {
                resting: false,
                cut,
            },
            _ => LocomotionState::FALLING,
        };
    }

    pub fn eviction_score(&self) -> Option<f64> {
        if !self.is_evictable() {
            return None;
        }
        if let Some(ttl) = self.life.ttl
            && ttl.is_finite()
        {
            return Some(f64::from(ttl.max(0.0)));
        }
        let age_tiebreak = self.life.age_sec.clamp(0.0, EVICTABLE_MAX_AGE_TIEBREAK);
        Some(EVICTABLE_NO_TTL_BASE_SCORE - age_tiebreak)
    }

    pub fn remap_handles<F>(&mut self, mut remap: F)
    where
        F: FnMut(EntityInstanceId) -> Option<EntityInstanceId>,
    {
        self.anchor.remap_handles(&mut remap);
        self.assembly.parent = self.assembly.parent.and_then(&mut remap);
        self.spawn_parent = self.spawn_parent.and_then(&mut remap);
        self.carry = self.carry.and_then(&mut remap);
        if let Some((owner, socket)) = self.carried_by {
            if let Some(owner) = remap(owner) {
                self.carried_by = Some((owner, socket));
            } else {
                self.release_passenger(self.monitor, self.kin.pos, [0.0; 2]);
            }
        }
        if let Some(active) = &mut self.brain.active {
            active.remap_handles(&mut remap);
        }
        self.loco.remap_handles(&mut remap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::GenArena;
    use crate::world::entity::components::{ActiveEvent, EventPhase, MotionIntent};

    #[test]
    fn entity_instance_fits_within_1024_bytes_pod_budget() {
        let size = std::mem::size_of::<EntityInstance>();
        assert!(
            size <= 1024,
            "EntityInstance size ({size} bytes) exceeds 1024-byte cache/arena budget"
        );
    }

    #[test]
    fn eviction_score_integrates_with_gen_arena_evict_one_evictable() {
        let mut arena: GenArena<EntityInstance> = GenArena::with_capacity(4);
        let mon = MonitorInstanceId(1);

        let mut permanent = EntityInstance::new(EntityDefId(1), 0, mon, 100);
        permanent.life.ttl = Some(0.1);
        let perm_id = arena.insert(permanent);
        assert!(perm_id.is_some());

        let mut debris_long = EntityInstance::new(EntityDefId(2), 1, mon, 100);
        debris_long.flags.insert(EntityFlags::EVICTABLE);
        debris_long.life.ttl = Some(9.5);
        let long_id = arena.insert(debris_long);

        let mut debris_short = EntityInstance::new(EntityDefId(3), 2, mon, 100);
        debris_short.flags.insert(EntityFlags::EVICTABLE);
        debris_short.life.ttl = Some(1.25);
        let short_id = arena.insert(debris_short);

        let mut debris_no_ttl = EntityInstance::new(EntityDefId(4), 3, mon, 100);
        debris_no_ttl.flags.insert(EntityFlags::EVICTABLE);
        let no_ttl_id = arena.insert(debris_no_ttl);

        let first_evicted = arena.evict_one_evictable(EntityInstance::eviction_score);
        assert_eq!(first_evicted.map(|(id, _)| id), short_id);

        let second_evicted = arena.evict_one_evictable(EntityInstance::eviction_score);
        assert_eq!(second_evicted.map(|(id, _)| id), long_id);

        let third_evicted = arena.evict_one_evictable(EntityInstance::eviction_score);
        assert_eq!(third_evicted.map(|(id, _)| id), no_ttl_id);

        assert!(
            arena
                .evict_one_evictable(EntityInstance::eviction_score)
                .is_none()
        );
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn remap_handles_updates_relocated_ids_and_clears_dropped_references() {
        let old_host = EntityInstanceId {
            slot: 5,
            generation: 2,
        };
        let new_host = EntityInstanceId {
            slot: 1,
            generation: 4,
        };
        let dropped = EntityInstanceId {
            slot: 9,
            generation: 1,
        };

        let mut ent = EntityInstance::new(EntityDefId(1), 0, MonitorInstanceId(1), 77);
        ent.anchor = Anchor::Socket {
            host: old_host,
            socket: 2,
        };
        ent.assembly.parent = Some(old_host);
        ent.carry = Some(dropped);
        ent.loco = LocomotionState::Projectile {
            traveled_dip: 12.0,
            target: Some(old_host),
            owner: super::super::components::ProjectileOwner {
                source: Some(dropped),
                teams: TagMask::EMPTY,
            },
        };
        ent.brain.active = Some(ActiveEvent {
            rule: 0,
            phase: EventPhase::Approach,
            elapsed: 0.5,
            target: Some(old_host),
            socket: Some(2),
            intent: MotionIntent::FollowEntity {
                target: dropped,
                keep_dist_dip: 16.0,
            },
        });

        ent.remap_handles(|id| if id == old_host { Some(new_host) } else { None });

        assert_eq!(
            ent.anchor,
            Anchor::Socket {
                host: new_host,
                socket: 2
            }
        );
        assert_eq!(ent.assembly.parent, Some(new_host));
        assert_eq!(ent.carry, None);
        assert_eq!(
            ent.loco,
            LocomotionState::Projectile {
                traveled_dip: 12.0,
                target: Some(new_host),
                owner: super::super::components::ProjectileOwner::default(),
            }
        );
        assert_eq!(
            ent.brain.active.map(|a| (a.target, a.intent)),
            Some((Some(new_host), MotionIntent::None))
        );
    }
}

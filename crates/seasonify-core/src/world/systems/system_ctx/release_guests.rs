use super::*;

pub(super) fn release_guests(
    arena: &mut GenArena<EntityInstance>,
    victim_id: EntityInstanceId,
    removed: &EntityInstance,
) {
    if let Some(carried_id) = removed.carry
        && let Some(carried_ent) = arena.get_mut(carried_id)
        && (carried_ent
            .carried_by
            .is_some_and(|(host, _)| host == victim_id)
            || matches!(carried_ent.anchor, Anchor::Socket { host, .. } if host == victim_id))
    {
        carried_ent.release_passenger(removed.monitor, removed.kin.pos, [0.0; 2]);
        if carried_ent.assembly.motion == crate::world::entity::ConstructionMotion::Carried {
            carried_ent.assembly.parent = None;
            carried_ent.assembly.motion =
                crate::world::entity::ConstructionMotion::Loose { fragile: false };
            carried_ent.loco = LocomotionState::FALLING;
        }
    }
    if removed
        .assembly
        .socket_occupancy
        .iter()
        .any(|&count| count > 0)
    {
        for (_, guest) in arena.iter_mut().filter(|(_, ent)| {
            ent.assembly.parent.is_none()
                && matches!(ent.anchor, Anchor::Socket { host, .. } if host == victim_id)
        }) {
            super::super::anchor_system::release_orphaned_guest(guest);
        }
    }
    if removed.assembly.motion == crate::world::entity::ConstructionMotion::Building
        || !removed.assembly.filled.is_empty()
    {
        for (_, child) in arena
            .iter_mut()
            .filter(|(_, e)| e.assembly.parent == Some(victim_id))
        {
            child.assembly.parent = None;
            child.anchor = Anchor::Free;
            child.kin.grounded = false;
            child.loco = LocomotionState::FALLING;
            let fragile = matches!(
                child.assembly.motion,
                crate::world::entity::ConstructionMotion::Retained { fragile: true }
            );
            child.assembly.motion = crate::world::entity::ConstructionMotion::Loose { fragile };
        }
    }
}

impl GenArena<EntityInstance> {
    pub(crate) fn spawn_instance(
        &self,
        compiled: &CompiledEntityDef,
        monitor: MonitorInstanceId,
        seed: u64,
        flags: EntityFlags,
    ) -> EntityInstance {
        let ordinal = self
            .spawn_ordinals
            .get(&(monitor, compiled.def_id))
            .copied()
            .unwrap_or_default();
        let mut ent = EntityInstance::new(compiled.def_id, ordinal, monitor, seed);
        init_spawned_instance(&mut ent, compiled, seed, flags, ordinal);
        ent
    }

    pub(crate) fn insert_entity(&mut self, mut ent: EntityInstance) -> Option<EntityInstanceId> {
        let key = (ent.monitor, ent.def);
        let pending = ent.is_respawning();
        ent.spawn_seq = self.spawn_seq.saturating_add(1);
        let id = self.insert(ent)?;
        self.spawn_seq = self.spawn_seq.saturating_add(1);
        if !pending {
            *self.spawn_ordinals.entry(key).or_default() += 1;
        }
        Some(id)
    }
}

pub fn init_spawned_instance(
    ent: &mut EntityInstance,
    compiled: &CompiledEntityDef,
    world_seed: u64,
    extra_flags: EntityFlags,
    ordinal: u64,
) {
    ent.rng = SplitMix64::from_entity_seed(world_seed, ent.monitor, compiled.seed_key, ordinal);
    ent.genome = Genome::from_ranges(&compiled.genome_ranges, &mut ent.rng);
    let scale_jitter = ent
        .rng
        .range_f32(compiled.scale_range[0], compiled.scale_range[1]);
    ent.genome.size_mul = (ent.genome.size_mul * scale_jitter).clamp(0.1, 8.0);
    ent.flags = compiled.flags.with(extra_flags);
    ent.tags = stage_tags(compiled, 0);
    ent.life = LifeState {
        age_sec: 0.0,
        stage_t: 0.0,
        hp: compiled.max_hp.unwrap_or(1.0),
        charge_t: 0.0,
        ttl: match compiled.locomotion {
            LocomotionSpec::Projectile {
                max_lifetime_sec, ..
            } => max_lifetime_sec,
            _ => None,
        },
        stage: 0,
        charges: compiled.max_charges,
    };
    bind_behavior(
        ent,
        compiled,
        compiled.seed_key.wrapping_add(ordinal) as u32,
    );
    ent.loco = initial_locomotion_state(
        &compiled.locomotion,
        &mut ent.rng,
        &mut ent.kin.facing_right,
    );
}

pub(crate) fn stage_tags(compiled: &CompiledEntityDef, stage: u8) -> crate::world::TagMask {
    compiled
        .stages
        .get(usize::from(stage))
        .map_or(compiled.tag_mask, |st| {
            apply_stage_tag_delta(compiled.tag_mask, st.tags_add, st.tags_remove)
        })
}

pub fn apply_stage_tag_delta(
    mut base: crate::world::entity::TagMask,
    mut add: crate::world::entity::TagMask,
    mut remove: crate::world::entity::TagMask,
) -> crate::world::entity::TagMask {
    add.remove_tag(TagInterner::CARRIED);
    remove.remove_tag(TagInterner::CARRIED);
    for i in 0..4 {
        base.0[i] = (base.0[i] & !remove.0[i]) | add.0[i];
    }
    base
}

pub(crate) fn bind_behavior(ent: &mut EntityInstance, compiled: &CompiledEntityDef, phase: u32) {
    ent.brain = BrainState::for_phase(phase);
    for (cooldown, rule) in ent.brain.cooldowns.iter_mut().zip(&compiled.behaviors) {
        *cooldown = rule.initial_delay_sec;
    }
    ent.anim = AnimState {
        slot: AnimSlot::Idle,
        clip: super::super::animation_system::select_clip_for_entity(ent, compiled, AnimSlot::Idle)
            .unwrap_or(ClipId(u16::MAX)),
        ..AnimState::default()
    };
}

pub(crate) fn initial_locomotion_state(
    spec: &LocomotionSpec,
    rng: &mut SplitMix64,
    facing_right: &mut bool,
) -> LocomotionState {
    *facing_right = rng.chance(0.5);
    match spec {
        LocomotionSpec::StaticAnchored { .. } | LocomotionSpec::Percher { .. } => {
            LocomotionState::Static
        }
        LocomotionSpec::Walker { .. } => LocomotionState::Walking {
            target_x: -1.0,
            running: false,
        },
        LocomotionSpec::Hopper {
            rest_interval_sec, ..
        } => LocomotionState::Hopping {
            airborne: false,
            phase_t: rng.range_f32(rest_interval_sec[0], rest_interval_sec[1]),
            start: [0.0, 0.0],
            target: [0.0, 0.0],
            apex_px: 0.0,
        },
        LocomotionSpec::Crawler {
            initial_emerge_frac,
            ..
        } => LocomotionState::Crawling {
            burrowed: initial_emerge_frac == &Some(0.0),
            emerge_frac: initial_emerge_frac.unwrap_or(1.0),
            phase_t: 0.0,
        },
        LocomotionSpec::FreeFlyer { .. } => {
            let angle = if *facing_right {
                0.0
            } else {
                std::f32::consts::PI
            };
            LocomotionState::FreeFlying {
                heading_rad: angle,
                wander_t: rng.range_f32(0.4, 1.8),
            }
        }
        LocomotionSpec::Wheeled { direction, .. } => {
            match direction {
                WheelDirection::LeftToRight => *facing_right = true,
                WheelDirection::RightToLeft => *facing_right = false,
                WheelDirection::Either => {}
            }
            LocomotionState::Wheeled {
                speed_dip_s: 0.0,
                wheel_angle_rad: 0.0,
            }
        }
        LocomotionSpec::Ballistic { .. } => LocomotionState::FALLING,
        LocomotionSpec::Projectile { .. } => LocomotionState::Projectile {
            traveled_dip: 0.0,
            target: None,
            owner: crate::world::entity::components::ProjectileOwner::default(),
        },
    }
}

use super::*;

impl SimulationWorld {
    pub fn new(seed: u64) -> Self {
        let registry = Arc::new(ContentRegistry::with_built_ins());
        Self {
            seed,
            ticks_simulated: 0,
            sim_time_sec: 0.0,
            prev_windows: HashMap::new(),
            prev_foreground_window: None,
            flock: crate::world::systems::percher_system::DesktopFlock {
                awaiting_clock: true,
                ..Default::default()
            },
            prev_cursor: None,
            last_topology_epoch: 0,
            layout: Arc::default(),
            last_monitor_identities: HashMap::new(),
            particles: HashMap::new(),
            appearances: Self::resolve_appearances(&registry),
            emissions: crate::world::ArenaStepOutput::default(),
            content_registry: registry,
            disabled_pack_ids: Vec::new(),
            cached_roster_key: None,
            cached_composed_flock: None,
            last_composition: None,
            active_bird_ids: Vec::new(),
            world_arena: WorldArena::with_seed(seed),
            pending_snapshot: None,
            climate: ClimateDirector::new(),
            last_climate_field: ClimateField {
                effective_season: SeasonId::Winter,
                year_phase: 0.08,
                kaleidoscope_progress_pct: 8,
                is_sandbox: false,
                in_handover: false,
                temperature_c: -4.5,
                wind_vx_dip_s: 34.0,
                solar_is_night: false,
                holiday_active: true,
                moisture_gain_rate: 0.0,
            },
            clock_day_of_year: 10,
            clock_hour_of_day: 13,
        }
    }

    pub fn set_wall_clock(&mut self, day_of_year: u16, hour_of_day: u8) {
        self.clock_day_of_year = day_of_year.clamp(1, 366);
        self.clock_hour_of_day = hour_of_day.min(23);
        self.flock.awaiting_clock = false;
    }

    pub fn climate_field(&self) -> &ClimateField {
        &self.last_climate_field
    }

    pub fn world_arena(&self) -> &WorldArena {
        &self.world_arena
    }

    pub fn world_arena_mut(&mut self) -> &mut WorldArena {
        &mut self.world_arena
    }

    #[cfg(test)]
    pub(crate) fn particle_rng_state(&self, monitor: MonitorInstanceId) -> Option<u64> {
        self.particles.get(&monitor).map(ParticlePool::rng_state)
    }

    pub fn telemetry(&self) -> WorldTelemetry {
        let arena = &self.world_arena;
        let mut counts = vec![0u32; self.content_registry.pack_details().len()];
        for (_, entity) in arena.entities().iter() {
            if let Some(def) = self.content_registry.compiled_by_id(entity.def) {
                counts[usize::from(def.pack_index.0)] += 1;
            }
        }
        let live_entities_by_pack = self
            .content_registry
            .pack_details()
            .iter()
            .zip(counts)
            .filter(|(_, count)| *count != 0)
            .map(|(pack, count)| (pack.pack_id.clone(), count))
            .collect();
        WorldTelemetry {
            live_entities: arena.live_entity_count() as u32,
            entity_capacity: arena.entity_capacity() as u32,
            live_entities_by_pack,
            live_particles: self
                .particles
                .values()
                .map(|pool| pool.instances.len() as u32)
                .sum(),
            deferred_commands: arena.commands().deferred_count(),
        }
    }

    pub fn set_max_entities(&mut self, capacity: u32) {
        self.world_arena.set_entity_capacity(capacity as usize);
    }

    pub fn set_disabled_packs(&mut self, disabled: &[String]) {
        if self.disabled_pack_ids != disabled {
            disabled.clone_into(&mut self.disabled_pack_ids);
            self.set_content_registry(Arc::clone(&self.content_registry));
        }
    }

    pub fn apply_world_preferences(&mut self, prefs: &AppPreferences) {
        self.set_max_entities(prefs.max_entities);
        self.set_disabled_packs(&prefs.disabled_pack_ids);
        self.select_world(prefs);
        if !prefs.persist_world {
            self.pending_snapshot = None;
        }
    }

    pub fn set_content_registry(&mut self, registry: Arc<ContentRegistry>) {
        if let Some(index) = self.world_arena.topology.scope.exclusive {
            let next = self
                .content_registry
                .pack_metadata(index)
                .and_then(|pack| registry.resolve_exclusive_pack(&pack.pack_id));
            if next.is_none() {
                self.switch_world(None);
            } else {
                self.world_arena.topology.scope.exclusive = next;
            }
        }
        self.world_arena
            .topology
            .scope
            .set_disabled(&registry, &self.disabled_pack_ids);
        self.layout = Arc::default();
        self.appearances = Self::resolve_appearances(&registry);
        self.particles.clear();
        self.world_arena
            .rebind_entities(&self.content_registry, &registry);
        self.world_arena.cover.remap(
            &self.content_registry,
            &registry,
            &self.world_arena.topology.scope,
        );
        self.world_arena.topology.invalidate_toggle_gates();
        self.world_arena.decor.clear();
        self.world_arena.atmosphere.clear();
        self.content_registry = registry;
        self.flock.previous_night = None;
        self.cached_roster_key = None;
        self.cached_composed_flock = None;
        let exclusive = self.world_arena.topology.scope.exclusive;
        let comp = self.last_composition.as_ref();
        self.world_arena.topology.scope.set_composition(
            &self.content_registry,
            comp,
            &self.disabled_pack_ids,
            exclusive,
        );
    }

    pub fn scene_status(&self, scene: &EditablePreset) -> SceneStatusResponse {
        let arena = &self.world_arena;
        let topology = arena.topology();
        let mon_count = self.layout.active.len();
        let capacity = arena.entity_capacity();
        let at_capacity = arena.live_entity_count() >= capacity;
        let mut entities = Vec::new();
        for compiled in self.content_registry.compiled() {
            let Some(def) = self.content_registry.entity_by_id(compiled.def_id) else {
                continue;
            };
            if !def.in_catalog() {
                continue;
            }
            let status =
                self.build_entity_status(scene, compiled, def, (mon_count, at_capacity), topology);
            let include = status.live_total > 0
                || status.requested_total > 0
                || self
                    .content_registry
                    .pack_entities_active(compiled.pack_index, &topology.scope);
            if include {
                entities.push(status);
            }
        }
        SceneStatusResponse {
            entities,
            live_particles: self
                .particles
                .values()
                .map(|pool| pool.instances.len() as u32)
                .sum(),
            live_entities: arena.live_entity_count() as u32,
            entity_capacity: capacity as u32,
            active_monitor_count: mon_count as u32,
        }
    }

    pub(super) fn build_entity_status(
        &self,
        scene: &EditablePreset,
        compiled: &crate::world::CompiledEntityDef,
        def: &crate::world::EntityDef,
        (mon_count, at_capacity): (usize, bool),
        topology: &crate::world::systems::TopologyState,
    ) -> EntityPopulationStatus {
        use crate::world::systems::spawn_system::{
            is_explicit_manual_rule, resolve_entity_population_rule,
        };
        let live_total = self
            .world_arena
            .entities()
            .iter()
            .filter(|(_, e)| {
                e.def == compiled.def_id
                    && !e.flags.contains(crate::world::entity::EntityFlags::EXITING)
            })
            .count() as u32;
        let pack_ok = self
            .content_registry
            .pack_entities_active(compiled.pack_index, &topology.scope);
        let rule = resolve_entity_population_rule(scene, def);
        let manual = rule.is_some_and(|(r, _)| is_explicit_manual_rule(r));
        let toggle_ok = manual
            || compiled.gate.is_none_or(|g| {
                if rule.is_some() {
                    topology.is_non_legacy_gate_enabled(&self.content_registry, g)
                } else {
                    topology.is_toggle_enabled(g)
                }
            });
        let requested_total = match rule {
            Some((PopulationRule::Off, _)) => 0,
            Some((PopulationRule::Desktop { count }, _)) => u32::from(count),
            Some((PopulationRule::PerMonitor { count }, _)) => {
                u32::from(count).saturating_mul(mon_count.max(1) as u32)
            }
            Some((PopulationRule::Auto, _)) => u32::from(def.spawn.count),
            None => u32::from(
                scene
                    .entity_counts
                    .get(&def.id)
                    .copied()
                    .unwrap_or(def.spawn.count),
            )
            .saturating_mul(mon_count.max(1) as u32),
        };
        let ignore_season = rule.is_some_and(|(_, ig)| ig) || manual;
        let season_ok = ignore_season
            || self.last_climate_field.is_sandbox
            || def.seasons.is_empty()
            || def
                .seasons
                .contains(&self.last_climate_field.effective_season);
        let mut reasons = Vec::new();
        if mon_count == 0 {
            reasons.push(EligibilityReason::NoActiveMonitors);
        }
        if !pack_ok {
            reasons.push(EligibilityReason::PackInactive);
        } else if matches!(rule, Some((PopulationRule::Off, _)))
            || (def.spawn.explicit_only && !manual && rule.is_some())
        {
            reasons.push(EligibilityReason::EntityOff);
        } else if !toggle_ok {
            reasons.push(EligibilityReason::ToggleDisabled);
        } else if !season_ok {
            reasons.push(EligibilityReason::SeasonFiltered);
        }
        let eligible = mon_count > 0 && pack_ok && toggle_ok && season_ok && requested_total > 0;
        let effective_target = if eligible { requested_total } else { 0 };
        if effective_target > live_total && at_capacity {
            reasons.push(EligibilityReason::ArenaCapacityReached);
        }
        EntityPopulationStatus {
            entity_id: def.id.clone(),
            pack_id: def.pack_id.clone(),
            requested_total,
            effective_target,
            live_total,
            reasons,
        }
    }

    pub fn exclusive_world_pack_id(&self) -> Option<&str> {
        let index = self.world_arena.topology.scope.exclusive?;
        Some(&self.content_registry.pack_metadata(index)?.pack_id)
    }

    pub(super) fn select_world(&mut self, prefs: &AppPreferences) {
        let exclusive = match prefs.exclusive_world_pack_id.as_deref() {
            Some(id) => self.content_registry.resolve_exclusive_pack(id),
            None => self.content_registry.preview_world,
        };
        if exclusive != self.world_arena.topology.scope.exclusive {
            self.switch_world(exclusive);
        }
    }

    pub(super) fn switch_world(&mut self, exclusive: Option<crate::world::PackIndex>) {
        self.world_arena.switch_world(exclusive);
        self.particles.clear();
        self.emissions.begin_frame(&[]);
        self.flock = crate::world::systems::percher_system::DesktopFlock {
            awaiting_clock: self.flock.awaiting_clock,
            ..Default::default()
        };
        self.cached_roster_key = None;
        self.active_bird_ids.clear();
        self.prev_cursor = None;
        self.prev_windows.clear();
        self.prev_foreground_window = None;
    }

    pub(super) fn resolve_appearances(
        registry: &ContentRegistry,
    ) -> Arc<[Arc<ParticleAppearance>]> {
        registry
            .particles()
            .iter()
            .map(|def| ParticleAppearance::resolve(def, registry))
            .collect()
    }

    pub fn content_registry(&self) -> &ContentRegistry {
        &self.content_registry
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn ticks_simulated(&self) -> u64 {
        self.ticks_simulated
    }
}

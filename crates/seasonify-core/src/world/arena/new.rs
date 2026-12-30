use super::*;

impl WorldArena {
    pub fn new() -> Self {
        Self::with_seed(DEFAULT_WORLD_SEED)
    }

    pub fn with_seed(world_seed: u64) -> Self {
        let mut entities = GenArena::with_capacity(DEFAULT_ARENA_CAPACITY);
        entities.spawn_ordinals.reserve(DEFAULT_ARENA_CAPACITY);
        let mut persistence = PersistenceState::default();
        persistence.reserve(DEFAULT_ARENA_CAPACITY);
        Self {
            entities,
            commands: WorldCommandBuffer::with_arena_capacity(DEFAULT_ARENA_CAPACITY),
            topology: TopologyState::default(),
            side_effects: SystemSideEffects {
                id_scratch: Vec::with_capacity(DEFAULT_ARENA_CAPACITY),
                secondary_ids: Vec::with_capacity(DEFAULT_ARENA_CAPACITY),
                ..SystemSideEffects::default()
            },
            persistence,
            world_seed,
            spatial_grid: FlatSpatialGrid::new(),
            cover: CoverField::default(),
            decor: DecorField::default(),
            atmosphere: AtmosphereField::default(),
            draw_order: Vec::new(),
            pose_pool: Vec::new(),
            perches: crate::world::systems::percher_system::PerchScratch::default(),
        }
    }

    pub const fn entities(&self) -> &GenArena<EntityInstance> {
        &self.entities
    }

    pub fn entity_capacity(&self) -> usize {
        self.entities.capacity()
    }

    pub const fn live_entity_count(&self) -> usize {
        self.entities.len()
    }

    pub const fn commands(&self) -> &WorldCommandBuffer {
        &self.commands
    }

    pub const fn cover(&self) -> &CoverField {
        &self.cover
    }

    pub(crate) fn sync_particle_gates(
        &mut self,
        registry: &ContentRegistry,
        scene: &crate::config::EditablePreset,
    ) {
        self.topology.sync_toggle_gates(registry, scene);
    }

    pub const fn topology(&self) -> &TopologyState {
        &self.topology
    }

    pub const fn persistence(&self) -> &PersistenceState {
        &self.persistence
    }

    pub(crate) fn switch_world(&mut self, exclusive: Option<crate::world::PackIndex>) {
        self.entities.clear();
        self.entities.spawn_ordinals.clear();
        self.commands.clear();
        self.spatial_grid.clear();
        self.persistence.capture_now(&self.entities);
        self.side_effects.begin_tick(&[]);
        self.side_effects.rare_clocks.clear();
        let mut scope = std::mem::take(&mut self.topology.scope);
        scope.exclusive = exclusive;
        self.topology = TopologyState::default();
        self.topology.scope = scope;
        self.cover = CoverField::default();
        self.decor.clear();
        self.atmosphere.clear();
    }

    pub(crate) fn rebind_entities(&mut self, old: &ContentRegistry, new: &ContentRegistry) {
        self.commands.clear();
        self.spatial_grid.clear();
        let resolve = |id| {
            let canonical = &old.entity_by_id(id)?.id;
            new.compiled()
                .get(*new.entity_index.get(canonical)?)
                .filter(|def| new.pack_entities_active(def.pack_index, &self.topology.scope))
        };
        let mut ordinals =
            std::collections::HashMap::with_capacity(self.entities.spawn_ordinals.capacity());
        for ((monitor, id), count) in self.entities.spawn_ordinals.drain() {
            if let Some(def) = resolve(id) {
                *ordinals.entry((monitor, def.def_id)).or_insert(0) += count;
            }
        }
        self.entities.spawn_ordinals = ordinals;
        self.side_effects.rare_clocks = self
            .side_effects
            .rare_clocks
            .drain()
            .filter_map(|((id, scope), clock)| {
                let after = resolve(id)?;
                let before = old.entity_by_id(id)?;
                let current = new.entity_by_id(after.def_id)?;
                (before.spawn.rare == current.spawn.rare
                    && scope.is_none()
                        == spawn_system::locomotion_crosses_monitors(&after.locomotion))
                .then_some(((after.def_id, scope), clock))
            })
            .collect();

        let mut removed = std::collections::BTreeSet::new();
        let docked = &mut self.side_effects.id_scratch;
        docked.clear();
        for (id, ent) in self.entities.iter_mut() {
            let (Some(before), Some(after)) = (old.compiled_by_id(ent.def), resolve(ent.def))
            else {
                removed.insert(id);
                continue;
            };
            ent.def = after.def_id;
            if ent.is_respawning() {
                continue;
            }
            ent.flags = ent.flags.without(before.flags).with(after.flags);
            rebind_stage(ent, old, new, before, after);
            rebind_components(ent, old, new, before, after);
            if ent.assembly.parent.is_none()
                && matches!(ent.anchor, crate::world::Anchor::Socket { .. })
            {
                docked.push(id);
            }
            let phase = u32::from(ent.brain.think_phase);
            bind_behavior(ent, after, phase);
        }
        for guest in docked.drain(..) {
            release_reloaded_socket(&mut self.entities, guest);
        }
        for &id in &removed {
            remove_entity_cleanly(&mut self.entities, id);
        }
        if !removed.is_empty() {
            for (_, ent) in self.entities.iter_mut() {
                if matches!(ent.anchor, crate::world::Anchor::Socket { host, .. } if removed.contains(&host))
                {
                    ent.kin.grounded = false;
                }
                ent.remap_handles(|id| (!removed.contains(&id)).then_some(id));
            }
        }
        if !self.persistence.records().is_empty() {
            self.persistence.capture_now(&self.entities);
        }
    }

    pub fn set_entity_capacity(&mut self, capacity: usize) {
        let clamped = clamp_arena_capacity(capacity);
        if clamped == self.entities.capacity() {
            return;
        }
        let excess = self.entities.len().saturating_sub(clamped);
        if excess > 0 {
            let mut candidates: Vec<_> = self
                .entities
                .iter()
                .map(|(id, e)| (id, e.is_evictable(), e.spawn_seq))
                .collect();
            candidates.sort_unstable_by_key(|&(_, evictable, seq)| {
                (std::cmp::Reverse(evictable), std::cmp::Reverse(seq))
            });
            for (id, _, _) in candidates.into_iter().take(excess) {
                remove_entity_cleanly(&mut self.entities, id);
            }
        }
        let survivor_map = self
            .entities
            .rebuild_with_capacity_remapped(clamped, EntityInstance::is_evictable);
        let remap = |old_id: crate::world::EntityInstanceId| {
            survivor_map
                .binary_search_by_key(&old_id.slot, |(src, _)| src.slot)
                .ok()
                .and_then(|i| (survivor_map[i].0 == old_id).then_some(survivor_map[i].1))
        };
        for (_, ent) in self.entities.iter_mut() {
            ent.remap_handles(remap);
        }
        self.spatial_grid = FlatSpatialGrid::with_capacity(clamped);
        self.side_effects.id_scratch = Vec::with_capacity(clamped);
        self.side_effects.secondary_ids = Vec::with_capacity(clamped);
        self.commands.resize_remapped(clamped, remap);
        self.persistence.reserve(clamped);
    }

    pub fn purge_disconnected_monitors(&mut self, valid_monitors: &[MonitorInstanceId]) {
        purge_monitors_not_in(&mut self.entities, valid_monitors);
        self.side_effects
            .rare_clocks
            .retain(|(_, scope), _| scope.is_none_or(|monitor| valid_monitors.contains(&monitor)));
        self.cover.retain_monitors(valid_monitors);
        self.decor.retain_monitors(valid_monitors);
        self.atmosphere.retain_monitors(valid_monitors);
    }

    pub const fn active_entity_count(&self) -> usize {
        self.entities.len()
    }

    pub const fn spatial_grid(&self) -> &FlatSpatialGrid {
        &self.spatial_grid
    }

    pub(super) fn step_desktop_perchers(
        &mut self,
        step: &ArenaStepContext<'_>,
        flock: &mut DesktopFlock,
    ) {
        let auto_count = step
            .scene
            .composition
            .as_ref()
            .map_or(usize::from(step.scene.bird_count), |c| {
                usize::from(c.auto_percher_total)
            });
        let effective_cadence = step
            .scene
            .composition
            .as_ref()
            .map_or(step.ambient_cadence, |c| c.ambient_cadence);
        let ctx = &PerchContext {
            monitors: step.active_monitors,
            windows: step.windows,
            ledges: step.visible_ledges,
            topology: &self.topology,
            cursor: step.cursor,
            registry: step.registry,
            roster: &flock.roster,
            count: match effective_cadence {
                AmbientCadence::Always => auto_count,
                AmbientCadence::Occasional => auto_count.min(2),
                AmbientCadence::Rare => auto_count.min(1),
            },
            counts: &step.scene.entity_counts,
            scene: step.scene,
            night: step.climate.solar_is_night,
            solar_phase_changed: flock
                .previous_night
                .replace(step.climate.solar_is_night)
                .is_some_and(|night| night != step.climate.solar_is_night),
            blizzard_wind_vx: flock.blizzard_wind_vx,
            dt: step.dt_sec,
        };
        let hazard = self.tagged_ground_contact(ctx.registry, "hazard:ground", ctx.monitors);
        let needed = crate::world::systems::assembly_system::delivery_request(&self.entities, ctx);
        let effects = crate::world::systems::percher_system::step_perchers(
            &mut self.entities,
            &mut self.perches,
            ctx,
            self.world_seed,
            &mut flock.pending_fg,
            needed,
            hazard,
        );
        crate::world::systems::assembly_system::sync_delivery(
            &mut self.entities,
            ctx,
            &self.topology,
            self.world_seed,
            effects.delivered,
            &mut self.commands,
            &mut self.side_effects.id_scratch,
        );
        flock.delivery = effects;
    }

    pub(crate) fn entities_mut(&mut self) -> &mut GenArena<EntityInstance> {
        &mut self.entities
    }

    #[cfg(test)]
    pub(crate) fn commands_mut(&mut self) -> &mut WorldCommandBuffer {
        &mut self.commands
    }

    pub(crate) fn tagged_ground_contact(
        &self,
        registry: &ContentRegistry,
        tag: &str,
        monitors: &[&MonitorState],
    ) -> Option<(WorldPointPx, f32)> {
        let tag = registry.tags().lookup(tag)?;
        self.entities.iter().find_map(|(_, ent)| {
            if ent.is_respawning() || !ent.tags.contains_tag(tag) {
                return None;
            }
            let mon = monitors.iter().copied().find(|m| m.id == ent.monitor)?;
            let scale = crate::world::systems::system_ctx::monitor_dpi_scale(mon);
            let def = registry.entity_by_id(ent.def)?;
            let edge = def
                .behaviors
                .iter()
                .find_map(|rule| match &rule.action {
                    crate::world::BehaviorAction::TraverseAndClearMedium {
                        blade_offset_dip,
                        ..
                    } => Some(*blade_offset_dip),
                    _ => None,
                })
                .unwrap_or(0.0);
            let dir = if ent.kin.facing_right { 1.0 } else { -1.0 };
            Some((
                WorldPointPx {
                    x: mon.bounds.left as f32 + ent.kin.pos[0] + dir * edge * scale,
                    y: mon.bounds.top as f32 + ent.kin.pos[1],
                },
                scale,
            ))
        })
    }

    pub fn step_with_context(&mut self, ctx: &ArenaStepContext<'_>) -> &ArenaStepOutput {
        if ctx.dt_sec.is_finite() && ctx.dt_sec > 0.0 {
            self.topology.sync_toggle_gates(ctx.registry, ctx.scene);
            self.atmosphere.advance_clouds(
                ctx.active_monitors,
                ctx.registry,
                &self.topology,
                ctx.scene,
                ctx.climate,
                ctx.dt_sec.min(0.05),
            );
            for &monitor in ctx.active_monitors {
                self.cover.sync_ground(
                    &CoverTick {
                        monitor,
                        scene: ctx.scene,
                        climate: ctx.climate,
                        registry: ctx.registry,
                        ledges: ctx.visible_ledges,
                        dt: ctx.dt_sec.min(0.05),
                    },
                    &self.topology,
                );
            }
        }
        self.advance(ctx, None);
        &self.side_effects.particles
    }
}

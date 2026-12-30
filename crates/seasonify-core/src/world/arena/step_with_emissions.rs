use super::*;

impl WorldArena {
    pub(crate) fn step_with_emissions(
        &mut self,
        ctx: &ArenaStepContext<'_>,
        out: ArenaStepOutput,
        flock: Option<&mut DesktopFlock>,
    ) -> ArenaStepOutput {
        self.side_effects.particles = out;
        self.advance(ctx, flock);
        std::mem::take(&mut self.side_effects.particles)
    }

    pub(super) fn advance(&mut self, ctx: &ArenaStepContext<'_>, flock: Option<&mut DesktopFlock>) {
        self.side_effects
            .begin_tick_with_density(ctx.active_monitors, ctx.scene.particle_density_pct);
        if !ctx.dt_sec.is_finite() || ctx.dt_sec <= 0.0 || ctx.active_monitors.is_empty() {
            return;
        }
        let dt = ctx.dt_sec.clamp(0.0, 0.05);
        for mon in ctx.active_monitors {
            let gain = if self
                .atmosphere
                .clouds(mon.id)
                .iter()
                .any(|c| c.rain_intensity > 0.0)
            {
                0.35
            } else {
                ctx.climate.moisture_gain_rate
            };
            self.cover.update_moisture(mon.id, gain, dt);
        }
        self.run_unified_systems_pipeline(dt, ctx, flock);
    }

    pub(super) fn run_unified_systems_pipeline(
        &mut self,
        dt: f32,
        ctx: &ArenaStepContext<'_>,
        flock: Option<&mut DesktopFlock>,
    ) {
        self.commands.reserve_monitors(ctx.active_monitors.len());
        self.commands.begin_tick();
        let seed = if ctx.world_seed != 0 {
            ctx.world_seed
        } else {
            self.world_seed
        };
        if self.topology.last_ambient_cadence != ctx.ambient_cadence {
            self.topology.last_ambient_cadence = ctx.ambient_cadence;
            self.side_effects.rare_clocks.clear();
        }

        {
            let sys_ctx = build_sys_tick_ctx(ctx, dt, seed, &self.cover);

            reconcile_topology(
                &sys_ctx,
                &mut self.entities,
                &mut self.topology,
                &mut self.side_effects,
            );
            if !ctx.registry.spawn_query_tags.is_empty() {
                self.spatial_grid.clear();
                crate::world::systems::grid_system::append_matching(
                    &sys_ctx,
                    &self.entities,
                    &mut self.spatial_grid,
                    Some(ctx.registry.spawn_query_tags),
                );
            }
            if let Some(flock) = flock {
                spawn_system::collect_flock(
                    &sys_ctx,
                    &self.entities,
                    &self.spatial_grid,
                    &self.topology,
                    flock,
                );
                self.step_desktop_perchers(ctx, flock);
            }
            let sys_ctx = build_sys_tick_ctx(ctx, dt, seed, &self.cover);
            spawn_system(
                &sys_ctx,
                &mut self.entities,
                &self.spatial_grid,
                &self.topology,
                &mut self.side_effects,
            );
            crate::world::systems::assembly_system::step(
                &sys_ctx,
                &mut self.entities,
                &self.topology,
                &mut self.commands,
                &mut self.side_effects,
            );
            anchor_system(
                &sys_ctx,
                &mut self.entities,
                &self.topology,
                &mut self.side_effects,
            );
        }

        self.spatial_grid.clear();
        self.run_brain_commands_and_motion(dt, seed, ctx);
        let _ = persistence_tick(dt, &self.entities, &mut self.persistence);
    }

    pub(super) fn run_brain_commands_and_motion(
        &mut self,
        dt: f32,
        seed: u64,
        ctx: &ArenaStepContext<'_>,
    ) {
        {
            let sys_ctx = build_sys_tick_ctx(ctx, dt, seed, &self.cover);
            append_arena_entities_to_grid(&sys_ctx, &self.entities, &mut self.spatial_grid);
            brain_system(
                &sys_ctx,
                &mut self.entities,
                &self.spatial_grid,
                &self.topology,
                &mut self.commands,
                &mut self.side_effects,
            );
        }

        {
            let sys_ctx = build_sys_tick_ctx(ctx, dt, seed, &self.cover);
            apply_commands(
                &sys_ctx,
                &mut self.entities,
                &mut self.commands,
                &self.spatial_grid,
                &self.topology,
                &mut self.side_effects,
            );
            decor_system(
                &sys_ctx,
                &mut self.decor,
                &self.topology,
                &mut self.entities,
                &mut self.side_effects,
            );
            cover_system(ctx, &mut self.cover, &mut self.side_effects);
        }

        self.run_motion_lifecycle_and_fx(dt, seed, ctx);
    }

    pub(super) fn run_motion_lifecycle_and_fx(
        &mut self,
        dt: f32,
        seed: u64,
        ctx: &ArenaStepContext<'_>,
    ) {
        let sys_ctx = build_sys_tick_ctx(ctx, dt, seed, &self.cover);

        locomotion_system(
            &sys_ctx,
            &mut self.entities,
            &self.spatial_grid,
            &self.topology,
            &mut self.commands,
            &mut self.side_effects,
        );
        lifecycle_system(
            &sys_ctx,
            &mut self.entities,
            &self.spatial_grid,
            &self.topology,
            &mut self.commands,
            &mut self.side_effects,
        );
        particle_system(
            &sys_ctx,
            &mut self.entities,
            &self.spatial_grid,
            &self.topology,
            &mut self.side_effects,
        );
        atmosphere_system(
            &sys_ctx,
            &mut self.atmosphere,
            &self.side_effects.visual_waves,
        );
        animation_system(
            &sys_ctx,
            &mut self.entities,
            &self.spatial_grid,
            &self.topology,
            &mut self.commands,
            &mut self.side_effects,
        );
        crate::world::systems::anchor_system::sync_passengers(
            &sys_ctx,
            &mut self.entities,
            &self.topology,
            &mut self.side_effects.id_scratch,
        );
    }

    pub fn emit_with_context(
        &mut self,
        ctx: &ArenaEmitContext<'_>,
        out: &mut ArenaEmitBuffers<'_>,
    ) {
        self.cover.emit(ctx, out.out_cover);
        self.decor.emit(ctx, out.out_decor);
        crate::world::systems::emit_system::emit_ordered(
            ctx,
            &self.entities,
            out.out_entities,
            &mut self.draw_order,
            &mut self.pose_pool,
        );

        out.out_atmosphere.clear();
        self.atmosphere.emit(ctx.monitor.id, out.out_atmosphere);
    }
}

pub(super) fn rebind_components(
    ent: &mut EntityInstance,
    old: &ContentRegistry,
    new: &ContentRegistry,
    before: &CompiledEntityDef,
    after: &CompiledEntityDef,
) {
    use crate::world::LocomotionState;
    ent.life.hp = match (before.max_hp, after.max_hp) {
        (Some(_), Some(max)) => ent.life.hp.min(max),
        (_, max) => max.unwrap_or(1.0),
    };
    match &mut ent.loco {
        LocomotionState::Projectile { owner, .. } => {
            owner.teams = rebind_tags(owner.teams, old, new);
        }
        LocomotionState::Ballistic {
            cut: Some(piece), ..
        } => {
            piece.particle = piece
                .particle
                .and_then(|id| old.particle_by_id(id))
                .and_then(|def| new.particle_id_for(&def.id));
        }
        LocomotionState::Perching(motion) => {
            motion.delivery = motion.delivery.and_then(|mut job| {
                let previous = old.blueprint(job.blueprint)?;
                let (id, current) = new.blueprint_by_name(&previous.id)?;
                let slot = usize::from(job.slot);
                if current.parts.get(slot)?.id != previous.parts.get(slot)?.id {
                    return None;
                }
                job.blueprint = id;
                Some(job)
            });
        }
        _ => {}
    }
}

fn rebind_tags(
    tags: crate::world::TagMask,
    old: &ContentRegistry,
    new: &ContentRegistry,
) -> crate::world::TagMask {
    let mut mapped = crate::world::TagMask::EMPTY;
    for bit in 0..old.tags().len() {
        if tags.contains(bit)
            && let Some(name) = old.tags().name(crate::world::TagId(bit as u16))
            && let Some(tag) = new.tags().lookup(name)
        {
            mapped.insert_tag(tag);
        }
    }
    mapped
}

pub(super) fn rebind_stage(
    ent: &mut EntityInstance,
    old: &ContentRegistry,
    new: &ContentRegistry,
    before: &CompiledEntityDef,
    after: &CompiledEntityDef,
) {
    let previous = stage_tags(before, ent.life.stage);
    ent.life.charges = ent.life.charges.min(after.max_charges);
    if !before.stages.is_empty() || !after.stages.is_empty() {
        let old_stage = old
            .entity_by_id(before.def_id)
            .and_then(|def| def.lifecycle.as_ref())
            .and_then(|life| life.stages.get(usize::from(ent.life.stage)));
        let rebound = old_stage.and_then(|stage| {
            let life = new.entity_by_id(after.def_id)?.lifecycle.as_ref()?;
            life.stages
                .iter()
                .position(|candidate| candidate.id == stage.id)
        });
        if let Some(stage) = rebound.and_then(|i| after.stages.get(i)) {
            ent.life.stage = stage.stage_index;
        } else {
            ent.life.stage = 0;
            ent.life.stage_t = 0.0;
        }
    }
    let mut tags = stage_tags(after, ent.life.stage);
    if previous != ent.tags {
        for bit in 0..old.tags().len() {
            let active = ent.tags.contains(bit);
            if active == previous.contains(bit) {
                continue;
            }
            let Some(tag) = old
                .tags()
                .name(crate::world::TagId(bit as u16))
                .and_then(|name| new.tags().lookup(name))
            else {
                continue;
            };
            if active {
                tags.insert_tag(tag);
            } else {
                tags.remove_tag(tag);
            }
        }
    }
    ent.tags = tags;
}

pub(super) fn build_sys_tick_ctx<'a>(
    ctx: &'a ArenaStepContext<'a>,
    dt_sec: f32,
    world_seed: u64,
    cover: &'a CoverField,
) -> SystemTickCtx<'a> {
    SystemTickCtx {
        tick_index: ctx.tick_index,
        dt_sec,
        world_seed,
        day_of_year: ctx.day_of_year,
        scene: ctx.scene,
        climate: ctx.climate,
        registry: ctx.registry,
        active_monitors: ctx.active_monitors,
        connected_monitors: ctx.connected_monitors,
        active_bird_ids: ctx.active_bird_ids,
        windows: ctx.windows,
        visible_ledges: ctx.visible_ledges,
        cursor: ctx.cursor,
        cover,
        ambient_cadence: ctx.ambient_cadence,
    }
}

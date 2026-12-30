use super::*;

impl SimulationWorld {
    pub fn seed_drift_for_test(
        &mut self,
        monitor: MonitorInstanceId,
        surface: SurfaceKey,
        origin_x: f32,
        baseline_y: f32,
        width_px: f32,
        uniform_height_px: f32,
    ) {
        if let Some((id, _)) = self
            .content_registry
            .surface_media()
            .find(|(_, def)| def.render_style == crate::world::SurfaceRenderStyle::SmoothDrift)
        {
            self.world_arena.cover.seed(
                (monitor, surface, id),
                WorldPointPx {
                    x: origin_x,
                    y: baseline_y,
                },
                width_px,
                uniform_height_px,
            );
        }
    }

    pub(super) fn reconcile_display_topology(&mut self, obs: &DesktopObservation) {
        if obs.topology_epoch == self.last_topology_epoch {
            return;
        }
        let valid_ids: std::collections::HashSet<MonitorInstanceId> = obs
            .monitors
            .iter()
            .filter(|m| {
                self.last_monitor_identities
                    .get(&m.id)
                    .is_none_or(|(k, b)| k == &m.display_key && *b == m.bounds)
            })
            .map(|m| m.id)
            .collect();
        self.particles.retain(|mid, _| valid_ids.contains(mid));
        let valid_vec: Vec<MonitorInstanceId> = valid_ids.iter().copied().collect();
        self.world_arena.purge_disconnected_monitors(&valid_vec);
        self.last_monitor_identities = obs
            .monitors
            .iter()
            .map(|m| (m.id, (m.display_key.clone(), m.bounds)))
            .collect();
        self.last_topology_epoch = obs.topology_epoch;
    }

    pub(super) fn compute_tick_wind_vx(
        &self,
        scene: &EditablePreset,
        blizzard_active: bool,
    ) -> f32 {
        if blizzard_active {
            240.0 + 160.0 * ((self.sim_time_sec * 1.15).sin() * 0.5 + 0.5)
        } else if scene.weather_style == WeatherStyle::Thaw {
            72.0 + 36.0 * ((self.sim_time_sec * 0.65).sin() * 0.5 + 0.5)
        } else {
            6.0 + 5.0 * (self.sim_time_sec * 0.4).sin().abs()
        }
    }

    pub(super) fn apply_cursor_wind_wake(
        &mut self,
        layout: &DesktopLayout,
        obs: &DesktopObservation,
        scene: &EditablePreset,
        dt: f32,
    ) {
        if layout.active.is_empty() || !scene.layers.cursor_wind_wake {
            return;
        }
        let (Some(prev_c), Some(curr_c)) = (self.prev_cursor, obs.cursor) else {
            return;
        };
        let cvx = ((curr_c.pos.x - prev_c.pos.x) as f32 / dt.max(0.008)).clamp(-320.0, 320.0);
        let cvy = ((curr_c.pos.y - prev_c.pos.y) as f32 / dt.max(0.008)).clamp(-320.0, 320.0);
        if cvx.hypot(cvy) <= 25.0 {
            return;
        }
        for (monitor, _, dpi_scale) in layout.entries() {
            let r = 75.0 * dpi_scale;
            let r2 = r * r;
            let Some(list) = self.particles.get_mut(&monitor.id) else {
                continue;
            };
            for instance in list.instances.iter_mut() {
                if instance.melt_sec > 0.0
                    || !self
                        .content_registry
                        .particle_by_id(instance.def_id)
                        .is_some_and(|d| d.cursor_wake)
                {
                    continue;
                }
                let p = &mut instance.motion;
                let dx = p.pos.x - curr_c.pos.x as f32;
                let dy = p.pos.y - curr_c.pos.y as f32;
                let d2 = dx * dx + dy * dy;
                if d2 < r2 {
                    let falloff = 1.0 - (d2.sqrt() / r);
                    let max_vx = 220.0 * dpi_scale;
                    let max_up_vy = -115.0 * dpi_scale;
                    let max_dn_vy = 200.0 * dpi_scale;
                    p.vx = (p.vx + cvx * 0.14 * falloff).clamp(-max_vx, max_vx);
                    p.vy = (p.vy + cvy * 0.08 * falloff).clamp(max_up_vy, max_dn_vy);
                }
            }
        }
    }

    pub(super) fn step_monitor_weather_and_cover(
        &mut self,
        layout: &DesktopLayout,
        obs: &DesktopObservation,
        scene: &EditablePreset,
        wind_vx: f32,
        dt: f32,
    ) {
        for (monitor, ledges, dpi_scale) in layout.entries() {
            let ctx = CoverTick {
                monitor,
                ledges,
                scene,
                dt,
                climate: &self.last_climate_field,
                registry: &self.content_registry,
            };
            let Some(pool) = self.particles.get_mut(&monitor.id) else {
                continue;
            };
            let arena = &mut self.world_arena;
            arena.cover.sync_ground(&ctx, &arena.topology);
            arena.cover.sync_windows(
                &ctx,
                &arena.topology,
                &obs.windows_front_to_back,
                &self.prev_windows,
                pool,
                &mut arena.commands,
            );
            pool.spawn_weather(&WeatherTick {
                monitor,
                scene,
                season: self.last_climate_field.effective_season,
                gates: &arena.topology,
                clouds: arena.atmosphere.clouds(monitor.id),
                wind: wind_vx,
                dt,
                dpi: dpi_scale,
            });
            pool.advance(
                &ParticleStep {
                    bounds: monitor.bounds,
                    ledges,
                    wind_px_s: wind_vx * dpi_scale,
                    dpi: dpi_scale,
                    dt,
                    window_accumulation: scene.layers.window_accumulation,
                },
                |id, surface, x, mass| arena.cover.deposit(monitor.id, surface, id, x, mass),
            );
            arena.cover.enforce_visibility(monitor.id, ledges);
            arena.cover.brush(&ctx, self.prev_cursor, obs.cursor, pool);
        }
    }

    pub(super) fn ingest_arena_emitted_particles(
        &mut self,
        monitors: &[&MonitorState],
        mut emitted: crate::world::ArenaStepOutput,
    ) {
        for (mid, emission) in emitted.emitted_particles.drain(..) {
            let Some(mon) = monitors.iter().find(|m| m.id == mid) else {
                continue;
            };
            let Some(pool) = self.particles.get_mut(&mid) else {
                continue;
            };
            let dpi = (mon.dpi.x as f32 / 96.0).max(0.5);
            let pos = WorldPointPx {
                x: mon.bounds.left as f32 + emission.pos.x,
                y: mon.bounds.top as f32 + emission.pos.y,
            };
            if emission.shed {
                pool.emit_shed(
                    emission.def_id,
                    &ShedImpulse {
                        pos,
                        vx: emission.impulse[0],
                        vy: emission.impulse[1],
                        mass_px: 0.0,
                        ignore_window: None,
                        pass_through_taskbar: emission.pass_through_taskbar,
                    },
                );
            } else if let Some(p) = pool.spawn(emission.def_id, pos, dpi) {
                p.motion.vx += emission.impulse[0];
                p.motion.vy += emission.impulse[1];
                p.velocity = [p.motion.vx, p.motion.vy];
                p.motion.ignore_window = emission.ignore_window;
                p.motion.pass_through_taskbar = emission.pass_through_taskbar;
                if let Some(color) = emission.color {
                    p.colors = [color; 3];
                }
            }
        }
        self.emissions = emitted;
    }

    pub(super) fn step_living_arena(
        &mut self,
        layout: &DesktopLayout,
        active_mon_ptrs: &[&MonitorState],
        tick: FixedTick,
        input: &SimInput<'_>,
        blizzard_wind_vx: f32,
    ) {
        if active_mon_ptrs.is_empty() {
            return;
        }
        let obs = input.observation;
        let scene = input.active_scene;

        self.prepare_flock(input, blizzard_wind_vx);
        let effective_cadence = scene
            .composition
            .as_ref()
            .map_or(input.preferences.ambient_cadence, |c| c.ambient_cadence);
        let arena_out = self.world_arena.step_with_emissions(
            &crate::world::ArenaStepContext {
                tick_index: tick.tick_index,
                dt_sec: tick.dt_sec,
                world_seed: self.seed,
                day_of_year: self.clock_day_of_year,
                scene,
                climate: &self.last_climate_field,
                registry: &self.content_registry,
                active_monitors: active_mon_ptrs,
                connected_monitors: &layout.connected,
                windows: &obs.windows_front_to_back,
                visible_ledges: &layout.ledges,
                active_bird_ids: &self.active_bird_ids,
                cursor: obs.cursor,
                ambient_cadence: effective_cadence,
            },
            std::mem::take(&mut self.emissions),
            Some(&mut self.flock),
        );

        self.apply_delivery(self.flock.delivery, active_mon_ptrs);
        self.ingest_arena_emitted_particles(active_mon_ptrs, arena_out);
    }

    pub fn step(&mut self, tick: FixedTick, input: &SimInput<'_>) -> Vec<MonitorFrame> {
        let mut frames = Vec::new();
        self.step_into(tick, input, &mut frames);
        frames
    }

    pub(super) fn sync_scene_composition(
        &mut self,
        scene: &EditablePreset,
        prefs: &AppPreferences,
    ) {
        let exclusive = if scene.composition.is_some() {
            None
        } else {
            match prefs.exclusive_world_pack_id.as_deref() {
                Some(id) => self.content_registry.resolve_exclusive_pack(id),
                None => self.content_registry.preview_world,
            }
        };
        if self.last_composition.as_ref() != scene.composition.as_ref() {
            let weather_source_changed = self.last_composition.is_some()
                != scene.composition.is_some()
                || self.last_composition.as_ref().map(|c| &c.weather_source)
                    != scene.composition.as_ref().map(|c| &c.weather_source);
            self.last_composition.clone_from(&scene.composition);
            self.world_arena.topology.scope.set_composition(
                &self.content_registry,
                self.last_composition.as_ref(),
                &self.disabled_pack_ids,
                exclusive,
            );
            self.world_arena.topology.invalidate_toggle_gates();
            self.cached_roster_key = None;
            self.cached_composed_flock = None;
            if weather_source_changed {
                self.particles.clear();
            }
            if self.world_arena.topology.scope.composed {
                self.flock.roster.clear();
                self.active_bird_ids.clear();
            }
        }
        if scene.composition.is_none() {
            self.select_world(prefs);
        } else if self.world_arena.topology.scope.exclusive.is_some() {
            self.switch_world(None);
        }
    }
}

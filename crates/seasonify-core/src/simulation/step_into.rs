use super::*;

impl SimulationWorld {
    pub fn step_into(
        &mut self,
        tick: FixedTick,
        input: &SimInput<'_>,
        frames: &mut Vec<MonitorFrame>,
    ) {
        let dt = tick.dt_sec;
        let obs = input.observation;
        let prefs = input.preferences;
        let scene = input.active_scene;

        self.sync_scene_composition(scene, prefs);
        self.reconcile_display_topology(obs);

        let blizzard_active =
            scene.weather_style == WeatherStyle::Blizzard && scene.layers.blizzard_wind;
        let wind_vx = self.compute_tick_wind_vx(scene, blizzard_active);

        if !self.layout.current(obs, prefs) {
            Arc::make_mut(&mut self.layout).refresh(obs, prefs);
        }
        if !obs.monitors.is_empty()
            && let Some(snapshot) = self.pending_snapshot.take()
            && prefs.persist_world
        {
            self.restore_world_snapshot(&snapshot);
        }
        let layout = self.layout.clone();
        self.last_climate_field = self.climate.step(
            dt,
            scene,
            prefs,
            self.clock_day_of_year,
            self.clock_hour_of_day,
        );

        layout.with_monitors(|active_mon_ptrs| {
            self.step_active_monitors(&layout, active_mon_ptrs, tick, input, wind_vx);
        });
        self.emit_all_monitor_frames(frames, &layout, obs, scene);

        if !layout.active.is_empty() {
            self.ticks_simulated = self.ticks_simulated.saturating_add(1);
            self.sim_time_sec += dt;
        }

        self.prev_windows.clear();
        for w in &obs.windows_front_to_back {
            if w.is_participating() {
                self.prev_windows.insert(w.id, w.geometry.visible_frame);
            }
        }
        self.prev_cursor = obs.cursor;
    }

    fn step_active_monitors(
        &mut self,
        layout: &Arc<DesktopLayout>,
        active_mon_ptrs: &[&MonitorState],
        tick: FixedTick,
        input: &SimInput<'_>,
        wind_vx: f32,
    ) {
        let dt = tick.dt_sec;
        let obs = input.observation;
        let prefs = input.preferences;
        let scene = input.active_scene;
        let blizzard_active =
            scene.weather_style == WeatherStyle::Blizzard && scene.layers.blizzard_wind;
        self.world_arena
            .sync_particle_gates(&self.content_registry, scene);
        self.world_arena.atmosphere.advance_clouds(
            active_mon_ptrs,
            &self.content_registry,
            &self.world_arena.topology,
            scene,
            &self.last_climate_field,
            dt.min(0.05),
        );
        let frost_cfg = scene
            .composition
            .as_ref()
            .map_or_else(|| InactiveFrostConfig::from(prefs), |c| c.inactive_frost);
        self.world_arena.atmosphere.step_inactive_frost_with_config(
            active_mon_ptrs,
            &obs.windows_front_to_back,
            self.prev_cursor,
            obs.cursor,
            frost_cfg,
            dt.min(0.05),
        );
        for (monitor, _, dpi) in layout.entries() {
            let pool = self.particles.entry(monitor.id).or_insert_with(|| {
                ParticlePool::new(
                    self.seed ^ u64::from(monitor.id.0),
                    self.content_registry.clone(),
                    self.appearances.clone(),
                )
            });
            pool.set_density(scene.particle_density_pct);
            pool.begin_tick(self.world_arena.topology(), dpi);
        }
        self.apply_cursor_wind_wake(layout, obs, scene, dt);
        self.step_monitor_weather_and_cover(layout, obs, scene, wind_vx, dt);
        self.step_living_arena(
            layout,
            active_mon_ptrs,
            tick,
            input,
            if blizzard_active { wind_vx } else { 0.0 },
        );
    }
}

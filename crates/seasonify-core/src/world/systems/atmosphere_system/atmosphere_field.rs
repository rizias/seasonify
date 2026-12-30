use super::*;

#[derive(Debug, Clone, Default)]
pub struct AtmosphereField {
    pub(super) monitors: HashMap<MonitorInstanceId, AtmosphereState>,
    pub(super) active: LayerMask,
}

#[derive(Debug, Clone, Default)]
pub(super) struct AtmosphereState {
    pub(super) layers: Vec<LayerState>,
    pub(super) clouds: Vec<StormCloudVisual>,
    pub(super) rain_ended: bool,
    pub(super) inactive_frost: InactiveFrostState,
}

#[derive(Debug, Clone)]
pub(super) struct InactiveFrostState {
    pub(super) cells: [f32; FROST_GRID_CELLS],
    pub(super) edge_profile: [f32; FROST_GRID_CELLS],
    pub(super) cached_visual: Arc<FrostFieldVisual>,
    pub(super) monitor_idle_sec: f32,
    pub(super) outside_idle_sec: f32,
    pub(super) cursor_idle_sec: f32,
    pub(super) last_cursor_pos: Option<DesktopPointPx>,
    pub(super) opacity_pct: u8,
    pub(super) clear_rect_px: Option<[f32; 4]>,
    pub(super) clear_feather_px: f32,
    pub(super) clear_corner_radius_px: f32,
    pub(super) doodles: [FrostDoodleStamp; 4],
    pub(super) doodle_ages: [f32; 4],
    pub(super) doodle_timer_sec: f32,
    pub(super) doodle_seq: u32,
    pub(super) initialized: bool,
}

impl Default for InactiveFrostState {
    fn default() -> Self {
        Self {
            cells: [0.0; FROST_GRID_CELLS],
            edge_profile: [0.0; FROST_GRID_CELLS],
            cached_visual: Arc::new(FrostFieldVisual::default()),
            monitor_idle_sec: 0.0,
            outside_idle_sec: 0.0,
            cursor_idle_sec: 0.0,
            last_cursor_pos: None,
            opacity_pct: 65,
            clear_rect_px: None,
            clear_feather_px: 0.0,
            clear_corner_radius_px: 0.0,
            doodles: [FrostDoodleStamp::default(); 4],
            doodle_ages: [0.0; 4],
            doodle_timer_sec: 1.8,
            doodle_seq: 0,
            initialized: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) enum LayerState {
    #[default]
    Inactive,
    Cloud(CloudCell),
    Rainbow {
        remaining: f32,
        arc: RainbowArcVisual,
    },
    Wind(Wind),
    Waves(Vec<WaveArcVisual>),
    Single(AtmosphereVisual),
}

pub(super) struct Conditions<'a> {
    pub(super) gates: &'a TopologyState,
    pub(super) scene: &'a EditablePreset,
    pub(super) climate: &'a ClimateField,
}

impl Conditions<'_> {
    pub(super) fn enabled(&self, gate: Option<ToggleId>) -> bool {
        gate.is_none_or(|id| self.gates.is_toggle_enabled(id))
    }

    pub(super) fn time_matches(&self, filter: TimeOfDayFilter) -> bool {
        match filter {
            TimeOfDayFilter::Any => true,
            TimeOfDayFilter::Day => !self.climate.solar_is_night,
            TimeOfDayFilter::Night => self.climate.solar_is_night,
        }
    }

    pub(super) fn matches(&self, filter: ClimateFilter) -> bool {
        filter.matches(
            self.climate.effective_season,
            self.scene.weather_style,
            self.climate.is_sandbox,
        )
    }

    pub(super) fn active_layers(&self, registry: &ContentRegistry) -> LayerMask {
        let routes = &registry.atmosphere_routes;
        let scope = &self.gates.scope;
        let dry = (scope.exclusive.is_some() || scope.composed)
            && (self.scene.intensity_pct == 0
                || self.scene.precipitation == crate::PrecipitationMode::Off);
        let mut active = routes.all_layers;
        let mut triggered = LayerMask::default();
        for mapping in &routes.weather {
            if !registry.pack_weather_active(mapping.pack_index, scope) {
                continue;
            }
            active.exclude(mapping.layers);
            if self.enabled(mapping.gate)
                && mapping.accepts(self.scene.precipitation, dry)
                && self.matches(mapping.filter)
            {
                triggered.include(mapping.layers);
            }
        }
        active.include(triggered);
        active.retain(|idx| {
            let layer = &registry.atmosphere_layers()[idx];
            let compiled = &routes.layers[idx];
            registry.pack_atmosphere_active(layer.pack_index, scope)
                && layer.opacity > 0.0
                && self.enabled(compiled.gate)
                && compiled.filters.iter().all(|&f| self.matches(f))
                && self.time_matches(layer.when.time_of_day)
                && self.time_matches(layer.time_of_day)
        });
        active
    }
}

impl AtmosphereField {
    pub(crate) fn clear(&mut self) {
        self.monitors.clear();
    }

    pub(crate) fn retain_monitors(&mut self, monitors: &[MonitorInstanceId]) {
        self.monitors.retain(|id, _| monitors.contains(id));
    }

    pub(crate) fn clouds(&self, id: MonitorInstanceId) -> &[StormCloudVisual] {
        self.monitors.get(&id).map_or(&[], |state| &state.clouds)
    }

    #[cfg(test)]
    pub(crate) fn emit_frost_field(&self, id: MonitorInstanceId) -> Option<FrostFieldVisual> {
        self.monitors.get(&id)?.inactive_frost.to_visual()
    }

    pub(crate) fn emit_frost_field_into(
        &mut self,
        id: MonitorInstanceId,
        out: &mut Vec<AtmosphereVisual>,
    ) {
        let Some(state) = self.monitors.get_mut(&id) else {
            return;
        };
        if let Some(vis) = state.inactive_frost.to_visual() {
            *Arc::make_mut(&mut state.inactive_frost.cached_visual) = vis;
            out.push(AtmosphereVisual::FrostField(Arc::clone(
                &state.inactive_frost.cached_visual,
            )));
        }
    }

    #[cfg(test)]
    pub(crate) fn step_inactive_frost(
        &mut self,
        monitors: &[&MonitorState],
        windows: &[WindowSurface],
        prev_cursor: Option<CursorSample>,
        curr_cursor: Option<CursorSample>,
        prefs: &crate::config::AppPreferences,
        dt: f32,
    ) {
        self.step_inactive_frost_with_config(
            monitors,
            windows,
            prev_cursor,
            curr_cursor,
            crate::config::InactiveFrostConfig::from(prefs),
            dt,
        );
    }

    pub(crate) fn step_inactive_frost_with_config(
        &mut self,
        monitors: &[&MonitorState],
        windows: &[WindowSurface],
        prev_cursor: Option<CursorSample>,
        curr_cursor: Option<CursorSample>,
        cfg: crate::config::InactiveFrostConfig,
        dt: f32,
    ) {
        let dt = dt.clamp(0.0, 0.05);
        let fg_win = windows
            .iter()
            .find(|w| w.is_participating() && w.is_foreground);
        for mon in monitors {
            let state = self.monitors.entry(mon.id).or_default();
            state
                .inactive_frost
                .step(mon, fg_win, prev_cursor, curr_cursor, cfg, dt);
        }
    }

    pub(crate) fn advance_clouds(
        &mut self,
        monitors: &[&MonitorState],
        registry: &ContentRegistry,
        gates: &TopologyState,
        scene: &EditablePreset,
        climate: &ClimateField,
        dt: f32,
    ) {
        let conditions = Conditions {
            gates,
            scene,
            climate,
        };
        self.active = conditions.active_layers(registry);
        let layers = registry.atmosphere_layers();
        for mon in monitors {
            let state = self.monitors.entry(mon.id).or_default();
            state.layers.resize_with(layers.len(), LayerState::default);
            state.clouds.clear();
            state.rain_ended = false;
            for (idx, (layer, slot)) in layers.iter().zip(&mut state.layers).enumerate() {
                let Spec::CloudBand { coverage, .. } = &layer.spec else {
                    continue;
                };
                if *coverage <= 0.0 || !self.active.contains(idx) {
                    *slot = LayerState::Inactive;
                    continue;
                }
                if !matches!(slot, LayerState::Cloud(_)) {
                    *slot = LayerState::Cloud(CloudCell::new());
                }
                if let LayerState::Cloud(cell) = slot {
                    let compiled = &registry.atmosphere_routes.layers[idx];
                    state.rain_ended |=
                        cell.step(layer, &conditions, compiled, mon, dt, &mut state.clouds);
                }
            }
        }
    }

    pub(crate) fn emit(&self, id: MonitorInstanceId, out: &mut Vec<AtmosphereVisual>) {
        let Some(state) = self.monitors.get(&id) else {
            return;
        };
        out.extend(
            state
                .clouds
                .iter()
                .cloned()
                .map(AtmosphereVisual::StormCloud),
        );
        for layer in &state.layers {
            match layer {
                LayerState::Single(v) => out.push(v.clone()),
                LayerState::Rainbow { arc, .. } => out.push(AtmosphereVisual::Rainbow(arc.clone())),
                LayerState::Wind(wind) => wind.emit(out),
                LayerState::Waves(waves) => {
                    out.extend(waves.iter().cloned().map(AtmosphereVisual::WaveArc));
                }
                LayerState::Inactive | LayerState::Cloud(_) => {}
            }
        }
    }
}

pub fn atmosphere_system(
    ctx: &SystemTickCtx<'_>,
    field: &mut AtmosphereField,
    waves: &[VisualWaveEvent],
) {
    for mon in ctx.active_monitors {
        let Some(state) = field.monitors.get_mut(&mon.id) else {
            continue;
        };
        for (idx, (layer, slot)) in ctx
            .registry
            .atmosphere_layers()
            .iter()
            .zip(&mut state.layers)
            .enumerate()
        {
            if matches!(layer.spec, Spec::CloudBand { .. }) {
                continue;
            }
            if field.active.contains(idx) {
                let colors = ctx.registry.atmosphere_routes.layers[idx].colors(ctx.scene.theme);
                *slot = std::mem::take(slot).step(layer, colors, ctx, mon, state.rain_ended, waves);
            } else {
                *slot = LayerState::Inactive;
            }
        }
    }
}

use super::*;

pub(super) type Key = (MonitorInstanceId, SurfaceKey, MediumId);

#[derive(Debug, Default, Clone)]
pub struct CoverField {
    pub(super) strips: BTreeMap<Key, Strip>,
    pub(super) spare: Vec<CoverVisual>,
    pub(super) moisture: HashMap<MonitorInstanceId, f32>,
}

pub(crate) struct CoverTick<'a> {
    pub monitor: &'a MonitorState,
    pub scene: &'a EditablePreset,
    pub climate: &'a ClimateField,
    pub registry: &'a ContentRegistry,
    pub ledges: &'a [VisibleSupport],
    pub dt: f32,
}

impl CoverTick<'_> {
    pub(super) fn in_season(&self, def: &SurfaceMediumDef) -> bool {
        def.seasons.is_empty()
            || def.seasons.contains(&self.climate.effective_season)
            || self.climate.is_sandbox
    }

    pub(super) fn enabled(
        &self,
        def: &SurfaceMediumDef,
        gates: &TopologyState,
        window: bool,
    ) -> bool {
        if !self
            .registry
            .pack_surface_active(def.pack_index, &gates.scope)
            || (window && !self.scene.layers.window_accumulation)
        {
            return false;
        }
        let Some(gate) = def
            .gate
            .as_deref()
            .and_then(|name| self.registry.toggle_id_for(name))
        else {
            return true;
        };
        gates.is_toggle_enabled(gate)
            || (window
                && self
                    .registry
                    .toggles()
                    .get(usize::from(gate.0))
                    .and_then(|t| t.legacy_layer_field.as_deref())
                    == Some("taskbarAccumulation"))
    }

    pub(super) fn cap(&self, def: &SurfaceMediumDef) -> f32 {
        let scale = monitor_dpi_scale(self.monitor);
        let limit = def.max_height_dip * scale;
        if def.render_style == SurfaceRenderStyle::SmoothDrift {
            limit.min((f32::from(self.scene.drift_height_px) * scale).clamp(4.0, 32.0))
        } else {
            limit
        }
    }

    pub(super) fn visibility(&self, surface: SurfaceKey) -> Visibility<'_> {
        Visibility {
            surface,
            ledges: self.ledges,
            monitor: self.monitor.id,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Visibility<'a> {
    pub(super) monitor: MonitorInstanceId,
    pub(super) surface: SurfaceKey,
    pub(super) ledges: &'a [VisibleSupport],
}

impl Visibility<'_> {
    pub(super) fn contains(self, x: i32) -> bool {
        self.ledges.iter().any(|l| {
            l.monitor == self.monitor && l.surface == self.surface && x >= l.x_start && x < l.x_end
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct Strip {
    pub(super) origin_x: f32,
    pub(super) baseline_y: f32,
    pub(super) segment_px: f32,
    pub(super) columns: usize,
    pub(super) heights: Vec<f32>,
    pub(super) smoothed: Vec<f32>,
    pub(super) growth_profile: Vec<f32>,
    pub(super) cap: f32,
    pub(super) bank_cap: Option<f32>,
    pub(super) receiving: bool,
    pub(super) phase: f32,
}

impl Strip {
    pub(super) fn new(origin_x: f32, baseline_y: f32, width: f32, segment_px: f32) -> Self {
        let mut strip = Self::empty(origin_x, baseline_y, width, segment_px);
        strip.heights.resize(strip.columns, 0.0);
        strip
    }

    pub(super) fn empty(origin_x: f32, baseline_y: f32, width: f32, segment_px: f32) -> Self {
        Self {
            origin_x,
            baseline_y,
            segment_px,
            columns: ((width / segment_px).ceil() as usize).max(2),
            heights: Vec::new(),
            smoothed: Vec::new(),
            growth_profile: Vec::new(),
            cap: 0.0,
            bank_cap: None,
            receiving: false,
            phase: 0.0,
        }
    }

    pub(super) fn segments_in(&self, x: [f32; 2]) -> std::ops::Range<usize> {
        let col = |px: f32| ((px - self.origin_x) / self.segment_px).floor();
        let start = col(x[0]).max(0.0) as usize;
        let end = (col(x[1]) + 1.0).max(0.0) as usize;
        start.min(self.heights.len())..end.min(self.heights.len())
    }

    pub(super) fn peak(&self) -> f32 {
        self.heights.iter().copied().fold(0.0, f32::max)
    }

    pub(super) fn update(&mut self, ctx: &CoverTick<'_>, def: &SurfaceMediumDef, ground: bool) {
        let active = ctx.in_season(def);
        let rooted = def.growth_mode == GrowthMode::RootedGrowth;
        self.receiving = active && !rooted;
        let initial = self.cap == 0.0 && ground;
        self.cap = ctx.cap(def);
        let scale = monitor_dpi_scale(ctx.monitor);
        self.bank_cap = (ground && def.render_style == SurfaceRenderStyle::SmoothDrift)
            .then(|| (self.cap * 1.65).min(def.max_height_dip * scale));
        let max = self.bank_cap.unwrap_or(self.cap);
        let speed = match ctx.scene.weather_style {
            WeatherStyle::Blizzard if ctx.scene.layers.blizzard_wind => 4.2,
            WeatherStyle::Thaw => 1.6,
            _ => 2.1,
        };
        self.phase = (self.phase + ctx.dt * speed) % std::f32::consts::TAU;
        let melting = def
            .melt_below_temp_c
            .is_some_and(|threshold| ctx.climate.temperature_c >= threshold);
        let decay = if active { 0.0 } else { def.decay_rate_dip_s };
        let rate = if melting {
            decay.max(def.melt_rate_dip_s)
        } else {
            decay
        };
        let delta = rate * scale * ctx.dt;
        let base = def.initial_height_dip.min(def.max_height_dip);
        if !active || !(rooted || (initial && base > 0.0)) {
            for h in &mut self.heights {
                *h = (*h - delta).clamp(0.0, max);
            }
            return;
        }
        if rooted && self.growth_profile.len() != self.heights.len() {
            self.growth_profile = (0..self.heights.len())
                .map(|i| (i as f32 * 0.73).sin() * 0.5 + 0.5)
                .collect();
        }
        let low = if base > 0.0 {
            base
        } else {
            def.max_height_dip * 0.5
        };
        for (i, h) in self.heights.iter_mut().enumerate() {
            let shape = if rooted {
                self.growth_profile[i]
            } else {
                (i as f32 * 0.41).sin() * 0.5 + 0.5
            };
            let target = (low + shape * (def.max_height_dip - low)) * scale;
            if initial && base > 0.0 {
                *h = target;
            } else if rooted && !melting && *h < target {
                *h = (*h + def.growth_rate_dip_s * scale * ctx.dt).min(target);
            }
            *h = (*h - delta).clamp(0.0, max);
        }
    }

    pub(super) fn fully_visible(&self, visible: Visibility<'_>) -> bool {
        let first = (self.origin_x + 0.5 * self.segment_px) as i32;
        let last = (self.origin_x + (self.heights.len() as f32 - 0.5) * self.segment_px) as i32;
        visible.ledges.iter().any(|l| {
            l.monitor == visible.monitor
                && l.surface == visible.surface
                && l.x_start <= first
                && last < l.x_end
        })
    }

    pub(super) fn clear_hidden(&mut self, visible: Visibility<'_>) {
        if self.fully_visible(visible) {
            return;
        }
        for (i, h) in self.heights.iter_mut().enumerate() {
            if *h > 0.0
                && !visible.contains((self.origin_x + (i as f32 + 0.5) * self.segment_px) as i32)
            {
                *h = 0.0;
            }
        }
    }

    pub(super) fn smooth(&mut self, visible: Visibility<'_>) {
        if self.fully_visible(visible) {
            let n = self.heights.len();
            self.smoothed.resize(n, 0.0);
            self.smoothed[0] = self.heights[0];
            self.smoothed[n - 1] = self.heights[n - 1];
            for (dst, window) in self.smoothed[1..n - 1]
                .iter_mut()
                .zip(self.heights.windows(3))
            {
                *dst = window[1] * 0.84 + (window[0] + window[2]) * 0.08;
            }
            std::mem::swap(&mut self.heights, &mut self.smoothed);
            return;
        }
        let mut left = self.heights[0];
        let is_visible = |i: usize| {
            visible.contains((self.origin_x + (i as f32 + 0.5) * self.segment_px) as i32)
        };
        for i in 1..self.heights.len() - 1 {
            let center = self.heights[i];
            let right = self.heights[i + 1];
            if (center > 0.0 || left > 0.0 || right > 0.0)
                && is_visible(i)
                && is_visible(i - 1)
                && is_visible(i + 1)
            {
                self.heights[i] = center * 0.84 + (left + right) * 0.08;
            }
            left = center;
        }
    }
}

pub(super) fn ground_segment(mon: &MonitorState, def: &SurfaceMediumDef) -> f32 {
    let width = mon.bounds.width().max(1) as f32;
    let scale = monitor_dpi_scale(mon).max(0.75);
    match def.render_style {
        SurfaceRenderStyle::GrassBlades => width / (width / (6.0 * scale)).ceil().clamp(8.0, 320.0),
        SurfaceRenderStyle::ScatteredLeaves => {
            width / (width / (8.0 * scale)).ceil().clamp(8.0, 240.0)
        }
        _ => 4.0,
    }
    .max(1.0)
}

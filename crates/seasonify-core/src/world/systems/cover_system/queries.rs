use super::*;

impl CoverField {
    pub(crate) fn ground_strips(&self) -> impl Iterator<Item = (Key, &[f32])> {
        self.strips.iter().filter_map(|(&key, strip)| {
            (!matches!(key.1, SurfaceKey::Window { .. }) && !strip.heights.is_empty())
                .then_some((key, strip.heights.as_slice()))
        })
    }

    pub(crate) fn restore_ground(
        &mut self,
        mon: &MonitorState,
        id: MediumId,
        def: &SurfaceMediumDef,
        heights: &[f32],
        previous_scale: f32,
    ) {
        let (surface, y, _, _) = ground_baseline_for_monitor(mon);
        let mut strip = Strip::new(
            mon.bounds.left as f32,
            y as f32,
            mon.bounds.width().max(1) as f32,
            ground_segment(mon, def),
        );
        let scale = monitor_dpi_scale(mon);
        strip.cap = def.max_height_dip * scale;
        for (i, dst) in strip.heights.iter_mut().enumerate() {
            let src = i * heights.len() / strip.columns;
            *dst = (heights[src] * (scale / previous_scale)).min(strip.cap);
        }
        self.strips.insert((mon.id, surface, id), strip);
    }

    pub(crate) fn remap(
        &mut self,
        old: &ContentRegistry,
        new: &ContentRegistry,
        scope: &crate::world::registry::ActiveWorldScope,
    ) {
        self.strips = std::mem::take(&mut self.strips)
            .into_iter()
            .filter_map(|((mid, surface, id), strip)| {
                let previous = old.medium_by_id(id)?;
                let id = new.medium_id_for(&previous.id)?;
                let current = new.medium_by_id(id)?;
                (new.pack_surface_active(current.pack_index, scope)
                    && current.growth_mode == previous.growth_mode)
                    .then_some(((mid, surface, id), strip))
            })
            .collect();
    }

    pub(crate) fn retain_monitors(&mut self, connected: &[MonitorInstanceId]) {
        self.strips.retain(|(m, _, _), _| connected.contains(m));
        self.moisture.retain(|m, _| connected.contains(m));
    }

    pub(crate) fn seed(&mut self, key: Key, origin: WorldPointPx, width: f32, height: f32) {
        let mut strip = Strip::new(origin.x, origin.y, width, 4.0);
        strip.heights.fill(height);
        self.strips.insert(key, strip);
    }

    pub(crate) fn update_moisture(&mut self, monitor: MonitorInstanceId, gain: f32, dt: f32) {
        let wetness = self.moisture.entry(monitor).or_insert(0.35);
        *wetness = (*wetness + (gain - 0.05) * dt).clamp(0.05, 1.0);
    }

    pub(crate) fn sync_ground(&mut self, ctx: &CoverTick<'_>, gates: &TopologyState) {
        let mon = ctx.monitor;
        let (surface, y, _, _) = ground_baseline_for_monitor(mon);
        self.strips.retain(|(m, s, _), _| {
            *m != mon.id || matches!(s, SurfaceKey::Window { .. }) || *s == surface
        });
        let width = mon.bounds.width().max(1) as f32;
        for (id, def) in ctx.registry.surface_media() {
            let key = (mon.id, surface, id);
            if !ctx.enabled(def, gates, false) {
                self.strips.remove(&key);
                continue;
            }
            if !ctx.in_season(def) && self.strips.get(&key).is_none_or(|s| s.peak() == 0.0) {
                self.strips.remove(&key);
                continue;
            }
            let segment = ground_segment(mon, def);
            let strip = self
                .strips
                .entry(key)
                .or_insert_with(|| Strip::new(mon.bounds.left as f32, y as f32, width, segment));
            if strip.segment_px != segment {
                *strip = Strip::new(mon.bounds.left as f32, y as f32, width, segment);
            }
            strip.baseline_y = y as f32;
            strip.update(ctx, def, true);
            if def.render_style == SurfaceRenderStyle::SmoothDrift {
                strip.smooth(ctx.visibility(surface));
            }
        }
    }

    pub(crate) fn deposit(
        &mut self,
        monitor: MonitorInstanceId,
        surface: SurfaceKey,
        medium: MediumId,
        x: f32,
        mass: f32,
    ) {
        let Some(strip) = self
            .strips
            .get_mut(&(monitor, surface, medium))
            .filter(|s| s.receiving)
        else {
            return;
        };
        let rel = x - strip.origin_x;
        let width = strip.segment_px * strip.columns as f32;
        if !(0.0..width).contains(&rel) || mass <= 0.0 || strip.cap <= 0.0 {
            return;
        }
        strip.heights.resize(strip.columns, 0.0);
        let bank = strip
            .bank_cap
            .filter(|_| rel.min(width - rel) < width * 0.14);
        let cap = bank.unwrap_or(strip.cap);
        let amount = mass * if bank.is_some() { 1.4 } else { 1.0 };
        let col = (rel / strip.segment_px) as isize;
        for (offset, weight) in [(-2, 0.25), (-1, 0.65), (0, 1.0), (1, 0.65), (2, 0.25)] {
            if let Some(h) = strip.heights.get_mut((col + offset) as usize) {
                *h = (*h + amount * weight).min(cap.max(*h));
            }
        }
    }

    pub(crate) fn enforce_visibility(
        &mut self,
        monitor: MonitorInstanceId,
        ledges: &[VisibleSupport],
    ) {
        for (&(m, surface, _), strip) in &mut self.strips {
            if m == monitor {
                strip.clear_hidden(Visibility {
                    monitor,
                    surface,
                    ledges,
                });
            }
        }
    }

    pub(crate) fn recycle(&mut self, out: &mut Vec<CoverVisual>) {
        self.spare.append(out);
    }

    pub(crate) fn emit(&mut self, ctx: &ArenaEmitContext<'_>, out: &mut Vec<CoverVisual>) {
        let mut count = 0;
        let sway = match ctx.scene.weather_style {
            WeatherStyle::Blizzard if ctx.scene.layers.blizzard_wind => 5.5,
            WeatherStyle::Thaw => 2.2,
            _ => 3.0,
        };
        for (&(mid, surface, id), strip) in &self.strips {
            if mid != ctx.monitor.id || !strip.heights.iter().any(|&h| h > 0.05) {
                continue;
            }
            let Some(def) = ctx.registry.medium_by_id(id) else {
                continue;
            };
            let origin = WorldPointPx {
                x: strip.origin_x,
                y: strip.baseline_y,
            }
            .to_monitor_local(ctx.monitor.bounds);
            if count == out.len() {
                out.push(self.spare.pop().unwrap_or_else(|| {
                    CoverVisual::new(
                        def,
                        ctx.scene.theme,
                        surface,
                        origin,
                        strip.segment_px,
                        Vec::new(),
                    )
                }));
            }
            let visual = &mut out[count];
            let colors =
                &ctx.registry.compiled_media[usize::from(id.0)].colors[ctx.scene.theme as usize];
            visual.medium_id.clone_from(&def.id);
            visual.sprite = def
                .sprite
                .as_ref()
                .and_then(|_| ctx.registry.medium_atlas(&def.id))
                .map(|atlas| CoverSpriteVisual {
                    sheet: atlas.id,
                    atlas: Some(atlas.clone()),
                });
            visual.render_style = def.render_style;
            visual.surface = surface;
            visual.origin_x = origin.x;
            visual.baseline_y = origin.y;
            visual.segment_px = strip.segment_px;
            visual.heights.clone_from(&strip.heights);
            [
                visual.primary_rgba,
                visual.highlight_rgba,
                visual.shadow_rgba,
                visual.base_rgba,
            ] = *colors;
            visual.wind_phase = strip.phase;
            visual.sway_amp = def.sway_wind_factor * sway;
            count += 1;
        }
        self.spare.extend(out.drain(count..));
        out.sort_unstable_by_key(|strip| match strip.render_style {
            SurfaceRenderStyle::GrassBlades => 0,
            SurfaceRenderStyle::ShallowPuddle | SurfaceRenderStyle::SlimePool => 1,
            SurfaceRenderStyle::ScatteredLeaves => 2,
            SurfaceRenderStyle::SmoothDrift => 3,
        });
    }
}

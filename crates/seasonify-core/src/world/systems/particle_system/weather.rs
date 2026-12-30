use super::pool::{ParticlePool, WeatherBudget, WeatherSource};
use crate::config::{EditablePreset, PrecipitationMode};
use crate::geometry::{MonitorState, WorldPointPx};
use crate::packs::SeasonId;
use crate::world::systems::TopologyState;
use crate::world::{ParticleId, PrecipitationEntryDef, PrecipitationIntensitySource};

pub(crate) struct WeatherTick<'a> {
    pub monitor: &'a MonitorState,
    pub scene: &'a EditablePreset,
    pub season: SeasonId,
    pub gates: &'a TopologyState,
    pub clouds: &'a [crate::StormCloudVisual],
    pub wind: f32,
    pub dt: f32,
    pub dpi: f32,
}

impl WeatherBudget {
    fn request(
        &mut self,
        target: usize,
        arrivals: f32,
        preseed: bool,
        had_weather: bool,
    ) -> (usize, bool) {
        if self.target == 0 && target > self.previous_target {
            self.arrival_opacity = if had_weather { 0.0 } else { 1.0 };
        }
        self.target = self.target.saturating_add(target);
        let initial = preseed && !self.spawned && target > 0;
        self.spawned |= initial;
        self.credit += arrivals;
        let whole = self.credit.floor();
        self.credit -= whole;
        let count = if initial {
            target * 3 / 4
        } else {
            whole as usize
        };
        (count.min(self.target.saturating_sub(self.current)), initial)
    }
}

impl ParticlePool {
    pub fn spawn_weather(&mut self, ctx: &WeatherTick<'_>) {
        for b in &mut self.weather {
            b.previous_target = b.target;
            b.arrival_opacity = (b.arrival_opacity + ctx.dt * 2.0).min(1.0);
            b.target = 0;
        }
        let registry = self.registry.clone();
        let enabled = |gate: Option<&str>| {
            gate.and_then(|g| registry.toggle_id_for(g))
                .is_none_or(|id| ctx.gates.is_toggle_enabled(id))
        };
        for mapping in registry.weather_mappings() {
            let when = &mapping.when;
            if !registry.pack_weather_active(mapping.pack_index, &ctx.gates.scope)
                || ((ctx.gates.scope.exclusive.is_some() || ctx.gates.scope.composed)
                    && (ctx.scene.intensity_pct == 0
                        || ctx.scene.precipitation == PrecipitationMode::Off))
                || !enabled(mapping.gate.as_deref())
                || (!when.modes.is_empty() && !when.modes.contains(&ctx.scene.precipitation))
                || (!when.seasons.is_empty() && !when.seasons.contains(&ctx.season))
                || (!when.styles.is_empty()
                    && !when
                        .styles
                        .iter()
                        .any(|w| w.matches_runtime(ctx.scene.weather_style, ctx.season)))
            {
                continue;
            }
            for entry in &mapping.precipitation {
                let Some(id) = registry.particle_id_for(&entry.particle) else {
                    continue;
                };
                if enabled(entry.gate.as_deref()) && self.enabled(id) {
                    if entry.cloud_local
                        && (!ctx.gates.scope.composed
                            || ctx.scene.precipitation != PrecipitationMode::Off)
                    {
                        for cloud in ctx.clouds.iter().filter(|c| c.rain_intensity > 0.0) {
                            self.spawn_weather_entry(id, entry, ctx, Some(cloud));
                        }
                    } else if ctx.scene.precipitation != PrecipitationMode::Off {
                        self.spawn_weather_entry(id, entry, ctx, None);
                    }
                }
            }
        }
        self.had_weather |= self.weather.iter().any(|b| b.target > 0);
        if self.fading || self.weather.iter().any(|b| b.current > b.target) {
            self.update_intensity_opacity(ctx.dt);
        }
    }

    fn update_intensity_opacity(&mut self, dt: f32) {
        self.fading = false;
        for p in self.instances.iter_mut() {
            let Some(source) = p.weather_source else {
                continue;
            };
            let b = &mut self.weather[source.budget_index(p.def_id)];
            let excess = b.current.saturating_sub(b.target);
            if p.retiring && b.retiring > excess {
                p.retiring = false;
                b.retiring -= 1;
            } else if !p.retiring && b.retiring < excess {
                p.retiring = true;
                b.retiring += 1;
            }
            if p.retiring {
                p.opacity = (p.opacity - dt * 1.35).max(0.0);
            } else {
                p.opacity = (p.opacity + dt * 2.0).min(1.0);
            }
            self.fading |= p.retiring || p.opacity < 1.0;
        }
    }

    fn spawn_weather_entry(
        &mut self,
        id: ParticleId,
        entry: &PrecipitationEntryDef,
        ctx: &WeatherTick<'_>,
        cloud: Option<&crate::StormCloudVisual>,
    ) {
        let intensity = match entry.intensity_from {
            PrecipitationIntensitySource::Precipitation => {
                f32::from(ctx.scene.intensity_pct) / 100.0
            }
            PrecipitationIntensitySource::Wind => (ctx.wind.abs() / 320.0).min(1.0),
            PrecipitationIntensitySource::Constant => 1.0,
        };
        let intensity =
            intensity * cloud.map_or(1.0, |c| c.rain_intensity) * ctx.scene.particle_density();
        let width_kpx = ctx.monitor.bounds.width() as f32 * 0.001;
        let rate = entry.rate_per_sec_per_kpx * width_kpx * intensity;
        let avg_life = self
            .registry
            .particle_by_id(id)
            .map_or(1.0, |p| (p.lifetime_sec[0] + p.lifetime_sec[1]) * 0.5);
        let density = entry
            .density_per_kpx
            .unwrap_or(entry.rate_per_sec_per_kpx * avg_life);
        let target = (density * width_kpx * intensity).min(self.capacity as f32) as usize;
        let source = if entry.cloud_local {
            WeatherSource::Cloud
        } else {
            WeatherSource::Global
        };
        let index = source.budget_index(id);
        let budget = &mut self.weather[index];
        let (count, initial) =
            budget.request(target, rate * ctx.dt, !entry.cloud_local, self.had_weather);
        let arrival_opacity = budget.arrival_opacity;
        let remaining = self.capacity.saturating_sub(self.instances.len());
        for _ in 0..count.min(remaining) {
            let pos = self.weather_position(ctx, cloud, initial);
            let vx = entry
                .velocity_x_dip_s
                .map(|[a, b]| self.rng.range_f32(a, b) * ctx.dpi);
            let vy = entry
                .velocity_y_dip_s
                .map(|[a, b]| self.rng.range_f32(a, b) * ctx.dpi);
            if let Some(p) = self.spawn(id, pos, ctx.dpi) {
                p.weather_source = Some(source);
                p.opacity = arrival_opacity;
                if let Some(vx) = vx {
                    p.motion.vx = vx;
                    p.motion.target_vx = vx;
                }
                if let Some(vy) = vy {
                    p.motion.vy = vy;
                    p.motion.target_vy = vy;
                }
                self.weather[index].current += 1;
                self.fading |= arrival_opacity < 1.0;
            }
        }
    }

    fn weather_position(
        &mut self,
        ctx: &WeatherTick<'_>,
        cloud: Option<&crate::StormCloudVisual>,
        initial: bool,
    ) -> WorldPointPx {
        let r = ctx.monitor.bounds;
        if let Some(cloud) = cloud {
            let half = cloud.width_px * 0.42;
            let (x0, x1) = (cloud.center.x - half, cloud.center.x + half);
            let y = cloud.center.y + cloud.height_px / 3.0;
            return WorldPointPx {
                x: r.left as f32 + self.rng.range_f32(x0, x1),
                y: r.top as f32 + y,
            };
        }
        let left_pad = (140.0 + ctx.wind.abs() * 0.6) * ctx.dpi;
        let y = if initial {
            self.rng
                .range_f32(r.top as f32, (r.bottom - 20).max(r.top) as f32)
        } else {
            r.top as f32 - self.rng.range_f32(1.0, 14.0) * ctx.dpi
        };
        WorldPointPx {
            x: self.rng.range_f32(r.left as f32 - left_pad, r.right as f32),
            y,
        }
    }
}

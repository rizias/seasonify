use super::{AtmosphereLayerDef, AtmosphereVisual, Conditions, Spec, StormCloudVisual};
use crate::geometry::{LocalPointPx, MonitorState};
use crate::render::WindStreakVisual;
use crate::world::entity::SplitMix64;
use crate::world::registry::atmosphere::CompiledLayer;
use crate::world::systems::{SystemTickCtx, monitor_dpi_scale};

#[derive(Debug, Clone)]
pub(super) struct CloudCell {
    age: f32,
    x_fraction: f32,
    flash: f32,
    cooldown: f32,
}

impl CloudCell {
    pub(super) fn new() -> Self {
        Self {
            age: -2.0,
            x_fraction: -0.18,
            flash: 0.0,
            cooldown: 6.0,
        }
    }

    pub(super) fn step(
        &mut self,
        layer: &AtmosphereLayerDef,
        conditions: &Conditions<'_>,
        compiled: &CompiledLayer,
        mon: &MonitorState,
        dt: f32,
        clouds: &mut Vec<StormCloudVisual>,
    ) -> bool {
        let Spec::CloudBand {
            coverage,
            speed,
            height_dip,
            rain_intensity,
            lightning,
            ..
        } = &layer.spec
        else {
            return false;
        };
        self.age += dt;
        if self.age < 0.0 {
            return false;
        }
        if *speed == 0.0 {
            self.x_fraction = 0.5;
        } else {
            self.x_fraction += speed * dt;
        }
        if self.x_fraction > 1.18 {
            *self = Self {
                age: 0.0,
                ..Self::new()
            };
            return *rain_intensity > 0.0;
        }
        self.cooldown -= dt;
        let mut lightning_rgba = [0; 4];
        if let Some(lt) = lightning
            && (!lt.respect_holiday_policy || conditions.climate.holiday_active)
            && conditions.enabled(compiled.lightning)
        {
            self.flash = (self.flash - dt * 0.55).max(0.0);
            if self.cooldown <= 0.0 && (0.12..=0.88).contains(&self.x_fraction) {
                self.flash = lt.max_alpha.min(0.12);
                self.cooldown = lt.mean_interval_sec;
            }
            lightning_rgba = compiled.flash_color;
        } else {
            self.flash = 0.0;
        }
        let width = mon.bounds.width().max(1) as f32;
        let s = monitor_dpi_scale(mon);
        let height_px = height_dip * s;
        let colors = compiled.colors(conditions.scene.theme);
        clouds.push(StormCloudVisual {
            center: LocalPointPx {
                x: self.x_fraction * width,
                y: 17.0 * s + 0.5 * height_px,
            },
            width_px: width * coverage,
            height_px,
            rain_intensity: *rain_intensity,
            lightning_alpha: self.flash * layer.opacity,
            phase: self.age,
            colors: [colors[0], colors[1], colors[2]],
            lightning_rgba,
        });
        false
    }
}

#[derive(Debug, Clone)]
pub(super) struct Wind {
    rng: SplitMix64,
    streaks: Vec<Streak>,
}

#[derive(Debug, Clone)]
struct Streak {
    visual: WindStreakVisual,
    velocity: [f32; 2],
}

impl Wind {
    pub(super) fn new(seed: u64) -> Self {
        Self {
            rng: SplitMix64::from_raw_state(seed),
            streaks: Vec::with_capacity(10),
        }
    }

    pub(super) fn step(
        &mut self,
        ctx: &SystemTickCtx<'_>,
        mon: &MonitorState,
        density: f32,
        color: [u8; 4],
    ) {
        let s = monitor_dpi_scale(mon);
        let width = mon.bounds.width() as f32;
        let height = mon.bounds.height() as f32;
        for streak in &mut self.streaks {
            let [vx, vy] = streak.velocity;
            streak.visual.start.x += vx * ctx.dt_sec;
            streak.visual.start.y += vy * ctx.dt_sec;
            streak.visual.color_rgba = color;
        }
        self.streaks.retain(|streak| {
            let pos = streak.visual.start;
            pos.x <= width + 80.0 * s && pos.y <= height + 40.0 * s
        });
        let count = (density * 10.0).round() as usize;
        for _ in 0..count.saturating_sub(self.streaks.len()).min(2) {
            let vx = (ctx.climate.wind_vx_dip_s * 1.9 + self.rng.range_f32(120.0, 260.0)) * s;
            let vy = self.rng.range_f32(35.0, 85.0) * s;
            self.streaks.push(Streak {
                visual: WindStreakVisual {
                    start: LocalPointPx {
                        x: -self.rng.range_f32(60.0, 220.0) * s,
                        y: self.rng.range_f32(20.0, height - 40.0),
                    },
                    length: self.rng.range_f32(75.0, 175.0) * s,
                    angle_rad: vy.atan2(vx),
                    alpha: self.rng.range_f32(0.18, 0.38),
                    color_rgba: color,
                },
                velocity: [vx, vy],
            });
        }
    }

    pub(super) fn emit(&self, out: &mut Vec<AtmosphereVisual>) {
        out.extend(
            self.streaks
                .iter()
                .map(|s| AtmosphereVisual::WindStreaks(s.visual.clone())),
        );
    }
}

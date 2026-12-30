use super::*;

impl LayerState {
    pub(super) fn step(
        self,
        layer: &AtmosphereLayerDef,
        colors: &LayerColors,
        ctx: &SystemTickCtx<'_>,
        mon: &MonitorState,
        rain_ended: bool,
        waves: &[VisualWaveEvent],
    ) -> Self {
        let s = monitor_dpi_scale(mon);
        let dt = ctx.dt_sec;
        let visual = match &layer.spec {
            Spec::CloudBand { .. } => return self,
            Spec::FogBank {
                density,
                height_fraction,
                drift_dip_s,
                noise_scale,
                ..
            } => {
                let offset = match self {
                    Self::Single(AtmosphereVisual::Fog { drift_px, .. }) => drift_px,
                    _ => 0.0,
                };
                AtmosphereVisual::Fog {
                    height_px: mon.bounds.height() as f32 * height_fraction,
                    drift_px: offset + drift_dip_s * s * dt,
                    noise_scale: noise_scale / s,
                    density: *density,
                    colors: [colors[0], colors[1]],
                }
            }
            Spec::Tint { alpha, blend, .. } => AtmosphereVisual::Tint {
                color_rgba: opacity(colors[0], *alpha),
                blend: *blend,
            },
            Spec::Glow { radius_dip, .. } => AtmosphereVisual::NightGlow {
                center: LocalPointPx {
                    x: mon.bounds.width() as f32 * 0.78,
                    y: 0.0,
                },
                radius_px: radius_dip * s,
                color_rgba: colors[0],
            },
            Spec::Rainbow { duration_sec, .. } => {
                return self.rainbow(layer, ctx, mon, rain_ended, *duration_sec, colors);
            }
            Spec::WindStreaks { density, .. } => {
                let mut wind = match self {
                    Self::Wind(wind) => wind,
                    _ => Wind::new(ctx.world_seed ^ u64::from(mon.id.0)),
                };
                wind.step(ctx, mon, *density, colors[0]);
                return Self::Wind(wind);
            }
            Spec::CornerFrost { growth_rate, .. } => {
                let mut corners = match self {
                    Self::Single(AtmosphereVisual::CornerFrost(frost)) => frost.corners,
                    _ => [0.0; 4],
                };
                step_frost(&mut corners, ctx, mon, *growth_rate);
                AtmosphereVisual::CornerFrost(CornerFrostVisual {
                    corners,
                    color_rgba: colors[0],
                })
            }
            Spec::WaveArc { duration_sec } => {
                return self.step_waves(waves, mon.id, dt, *duration_sec, layer.opacity);
            }
        };
        Self::Single(visual)
    }

    pub(super) fn rainbow(
        self,
        layer: &AtmosphereLayerDef,
        ctx: &SystemTickCtx<'_>,
        mon: &MonitorState,
        rain_ended: bool,
        duration_sec: f32,
        colors: &LayerColors,
    ) -> Self {
        let dt = ctx.dt_sec;
        let s = monitor_dpi_scale(mon);
        let remaining = match self {
            _ if rain_ended => duration_sec - dt,
            Self::Rainbow { remaining, .. } => remaining - dt,
            _ => return Self::Inactive,
        };
        if remaining <= 0.0 {
            return Self::Inactive;
        }
        let t = remaining / duration_sec;
        let fade = (4.0 * t.min(1.0 - t)).min(1.0);
        Self::Rainbow {
            remaining,
            arc: RainbowArcVisual {
                center: LocalPointPx {
                    x: mon.bounds.width() as f32 * 0.72,
                    y: 124.0 * s,
                },
                radius_px: 112.0 * s,
                alpha: fade * layer.opacity.min(0.12),
                colors: *colors,
            },
        }
    }

    pub(super) fn step_waves(
        self,
        waves: &[VisualWaveEvent],
        monitor: MonitorInstanceId,
        dt: f32,
        duration_sec: f32,
        alpha: f32,
    ) -> Self {
        let mut active = match self {
            Self::Waves(active) => active,
            _ => Vec::with_capacity(12),
        };
        for wave in &mut active {
            wave.progress += dt / duration_sec;
        }
        active.retain(|wave| wave.progress < 1.0);
        for ev in waves
            .iter()
            .filter(|w| w.monitor == monitor)
            .take(12 - active.len())
        {
            active.push(WaveArcVisual {
                origin: LocalPointPx {
                    x: ev.pos[0],
                    y: ev.pos[1],
                },
                facing_right: ev.facing_right,
                progress: 0.0,
                rings: ev.rings,
                color_rgba: opacity(ev.color_rgba, alpha),
            });
        }
        Self::Waves(active)
    }
}

fn step_frost(corners: &mut [f32; 4], ctx: &SystemTickCtx<'_>, mon: &MonitorState, rate: f32) {
    let (target, growth) = if ctx.scene.weather_style == WeatherStyle::Blizzard {
        (1.0, rate * 2.2)
    } else {
        (0.62, rate)
    };
    let b = mon.bounds;
    for (i, amt) in corners.iter_mut().enumerate() {
        let x = if i % 2 == 0 { b.left } else { b.right };
        let y = if i < 2 { b.top } else { b.bottom };
        let near = ctx.cursor.is_some_and(|c| {
            (c.pos.x as f32 - x as f32).hypot(c.pos.y as f32 - y as f32)
                <= 165.0 * monitor_dpi_scale(mon)
        });
        *amt = if near {
            (*amt - 0.95 * ctx.dt_sec).max(0.0)
        } else if *amt < target {
            (*amt + growth * ctx.dt_sec).min(target)
        } else {
            (*amt - 0.65 * ctx.dt_sec).max(target)
        };
    }
}

pub(super) fn opacity(mut color: [u8; 4], multiplier: f32) -> [u8; 4] {
    color[3] = (f32::from(color[3]) * multiplier).round() as u8;
    color
}

pub(super) fn frost_hash(x: u32) -> f32 {
    let mut v = x.wrapping_mul(0x9E37_79B9);
    v ^= v >> 16;
    v = v.wrapping_mul(0x85EB_CA6B);
    v ^= v >> 13;
    (v & 0xFFFF) as f32 / 65535.0
}

pub(super) fn rect_contains(rect: DesktopRectPx, x: i32, y: i32, margin: i32) -> bool {
    x >= rect.left - margin
        && x < rect.right + margin
        && y >= rect.top - margin
        && y < rect.bottom + margin
}

pub(super) fn intersect_local_rect(win: DesktopRectPx, mon: DesktopRectPx) -> Option<[f32; 4]> {
    let ix0 = win.left.max(mon.left);
    let iy0 = win.top.max(mon.top);
    let ix1 = win.right.min(mon.right);
    let iy1 = win.bottom.min(mon.bottom);
    if ix1 <= ix0 || iy1 <= iy0 {
        return None;
    }
    Some([
        (ix0 - mon.left) as f32,
        (iy0 - mon.top) as f32,
        (ix1 - mon.left) as f32,
        (iy1 - mon.top) as f32,
    ])
}

pub(super) fn rect_belongs_to_monitor(rect: DesktopRectPx, mon: DesktopRectPx) -> bool {
    let ix0 = rect.left.max(mon.left);
    let iy0 = rect.top.max(mon.top);
    let ix1 = rect.right.min(mon.right);
    let iy1 = rect.bottom.min(mon.bottom);
    if ix1 <= ix0 || iy1 <= iy0 {
        return false;
    }
    let inter_area = i64::from(ix1 - ix0) * i64::from(iy1 - iy0);
    let win_area = rect.width().max(1) * rect.height().max(1);
    if inter_area * 100 >= win_area * 35 {
        return true;
    }
    let cx = rect.left + rect.width() as i32 / 2;
    let cy = rect.top + rect.height() as i32 / 2;
    rect_contains(mon, cx, cy, 0)
}

pub(super) fn point_to_segment_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-4 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = a[0] + dx * t;
    let proj_y = a[1] + dy * t;
    (p[0] - proj_x).hypot(p[1] - proj_y)
}

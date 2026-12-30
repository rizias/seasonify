use super::{CoverField, Key};
use crate::geometry::{
    LocalPointPx, MonitorInstanceId, MonitorState, SurfaceKey, WindowInstanceId, WorldPointPx,
};
use crate::occlusion::ground_baseline_for_monitor;
use crate::world::entity::CoverChange;
use crate::world::systems::particle_system::ParticleEmission;
use crate::world::systems::{CoverModEvent, SystemSideEffects, monitor_dpi_scale};
use crate::world::{ArenaStepContext, ContentRegistry, MediumId, ParticleId, SurfaceRef};

fn key(mon: &MonitorState, surface: SurfaceRef, medium: MediumId) -> Option<Key> {
    let surface = match surface {
        SurfaceRef::WindowTop(id) => SurfaceKey::Window { id },
        SurfaceRef::TaskbarTop(m) | SurfaceRef::ScreenBottom(m) if mon.id == m => {
            ground_baseline_for_monitor(mon).0
        }
        _ => return None,
    };
    Some((mon.id, surface, medium))
}

impl CoverField {
    pub(crate) fn covered_offsets(
        &self,
        mon: &MonitorState,
        surface: SurfaceRef,
        medium: MediumId,
        min_depth_dip: f32,
    ) -> impl Iterator<Item = f32> + '_ {
        let threshold = min_depth_dip * monitor_dpi_scale(mon);
        key(mon, surface, medium)
            .and_then(|k| self.strips.get(&k))
            .into_iter()
            .flat_map(move |strip| {
                strip
                    .heights
                    .iter()
                    .enumerate()
                    .filter_map(move |(i, &depth)| {
                        (depth >= threshold && depth > 0.0)
                            .then_some((i as f32 + 0.5) * strip.segment_px)
                    })
            })
    }

    pub fn heights(
        &self,
        mon: &MonitorState,
        surface: SurfaceRef,
        medium: MediumId,
        span: [f32; 2],
    ) -> &[f32] {
        let Some(strip) = key(mon, surface, medium).and_then(|k| self.strips.get(&k)) else {
            return &[];
        };
        let indices = strip.segments_in(span.map(|x| x + strip.origin_x));
        strip.heights.get(indices).unwrap_or_default()
    }

    pub fn depth_dip(
        &self,
        mon: &MonitorState,
        surface: SurfaceRef,
        medium: MediumId,
        span: [f32; 2],
    ) -> f32 {
        self.heights(mon, surface, medium, span)
            .iter()
            .copied()
            .fold(0.0, f32::max)
            / monitor_dpi_scale(mon)
    }

    pub(crate) fn moisture_dip(&self, mon: MonitorInstanceId) -> f32 {
        self.moisture.get(&mon).copied().unwrap_or_default() * 10.0
    }

    pub fn modify(
        &mut self,
        mon: &MonitorState,
        event: CoverModEvent,
    ) -> Option<(f32, LocalPointPx)> {
        let strip = self
            .strips
            .get_mut(&key(mon, event.surface, event.medium_id)?)?;
        let scale = monitor_dpi_scale(mon);
        let x = strip.origin_x + event.center_x;
        let radius = event.radius_dip * scale;
        if strip.heights.is_empty()
            && strip.cap > 0.0
            && event.change.apply(0.0, scale) > 0.0
            && event.center_x + radius >= 0.0
            && event.center_x - radius < strip.columns as f32 * strip.segment_px
        {
            strip.heights.resize(strip.columns, 0.0);
        }
        let span = strip.segments_in([x - radius, x + radius]);
        let mut removed = 0.0;
        for height in &mut strip.heights[span] {
            let after = event
                .change
                .apply(*height, scale)
                .clamp(0.0, strip.cap.max(*height));
            removed += *height - after;
            *height = after;
        }
        let pos = WorldPointPx {
            x,
            y: strip.baseline_y,
        }
        .to_monitor_local(mon.bounds);
        Some((removed, pos))
    }

    pub(crate) fn forage(
        &mut self,
        registry: &ContentRegistry,
        mon: &MonitorState,
        window: WindowInstanceId,
        x: f32,
    ) -> Option<ParticleId> {
        let surface = if window.token == 0 {
            SurfaceRef::TaskbarTop(mon.id)
        } else {
            SurfaceRef::WindowTop(window)
        };
        let (id, offset) = registry.surface_media().find_map(|(id, _)| {
            let strip = self.strips.get(&key(mon, surface, id)?)?;
            let span = strip.segments_in([x - 3.0, x + 3.0]);
            strip.heights[span]
                .iter()
                .any(|h| *h > 0.0)
                .then_some((id, x - strip.origin_x))
        })?;
        self.modify(
            mon,
            CoverModEvent {
                surface,
                medium_id: id,
                center_x: offset,
                change: CoverChange::Add(-0.15),
                radius_dip: 3.0,
            },
        )?;
        brush_particle(registry, id)
    }
}

fn brush_particle(registry: &ContentRegistry, id: MediumId) -> Option<ParticleId> {
    registry.particle_id_for(
        registry
            .medium_by_id(id)?
            .on_cursor_brush
            .as_ref()?
            .emit_particle
            .as_deref()?,
    )
}

pub fn cover_system(
    ctx: &ArenaStepContext<'_>,
    cover: &mut CoverField,
    effects: &mut SystemSideEffects,
) {
    for event in effects.cover_mods.drain(..) {
        let Some(mon) = resolve_monitor(ctx, event) else {
            continue;
        };
        let Some((removed, pos)) = cover.modify(mon, event) else {
            continue;
        };
        let CoverChange::ClearTo {
            spray: Some(def_id),
            ..
        } = event.change
        else {
            continue;
        };
        if removed <= 0.45 {
            continue;
        }
        let scale = monitor_dpi_scale(mon);
        let count = if removed > 4.0 { 3 } else { 2 };
        let seed_bits = ctx.world_seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ u64::from(mon.id.0).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ u64::from(pos.x.to_bits()).wrapping_shl(32)
            ^ u64::from(pos.y.to_bits())
            ^ u64::from(removed.to_bits()).wrapping_mul(0x94D0_49BB_1331_11EB);
        let mut rng = crate::world::SplitMix64::from_raw_state(seed_bits);
        for k in 0..count {
            let vx = rng.range_f32(235.0, 355.0) * scale;
            let vy = if k == 0 {
                -rng.range_f32(95.0, 155.0) * scale
            } else {
                -rng.range_f32(25.0, 72.0) * scale
            };
            effects.particles.emit_particle(
                mon.id,
                ParticleEmission {
                    ignore_window: None,
                    def_id,
                    pos: LocalPointPx {
                        x: pos.x + 3.0 * scale,
                        y: pos.y - 9.0 * scale,
                    },
                    impulse: [vx, vy],
                    color: None,
                    shed: true,
                    pass_through_taskbar: matches!(
                        event.surface,
                        SurfaceRef::TaskbarTop(_) | SurfaceRef::ScreenBottom(_)
                    ),
                },
            );
        }
    }
}

fn resolve_monitor<'a>(
    ctx: &'a ArenaStepContext<'_>,
    event: CoverModEvent,
) -> Option<&'a MonitorState> {
    if let Some(mid) = event.surface.monitor() {
        return ctx.active_monitors.iter().copied().find(|m| m.id == mid);
    }
    let SurfaceRef::WindowTop(wid) = event.surface else {
        return None;
    };
    let rect = ctx
        .windows
        .iter()
        .find(|w| w.id == wid)?
        .geometry
        .visible_frame;
    let x = (rect.left as f32 + event.center_x).round() as i32;
    ctx.active_monitors.iter().copied().find(|m| {
        x >= m.bounds.left
            && x < m.bounds.right
            && rect.top >= m.bounds.top
            && rect.top < m.bounds.bottom
    })
}

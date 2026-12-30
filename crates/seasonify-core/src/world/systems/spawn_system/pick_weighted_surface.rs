use super::*;

pub(super) fn pick_weighted_surface(
    sites: &SpawnSurfaces,
    def: &EntityDef,
    rng: &mut crate::world::entity::SplitMix64,
) -> Option<SpawnSurfaceKind> {
    if def.spawn.surfaces.is_empty() {
        if sites.covered.is_some() {
            return sites
                .supports(SpawnSurfaceKind::TaskbarTop)
                .then_some(SpawnSurfaceKind::TaskbarTop);
        }
        return Some(
            if matches!(
                def.locomotion,
                LocomotionSpec::FreeFlyer { .. }
                    | LocomotionSpec::Percher { .. }
                    | LocomotionSpec::Projectile { .. }
            ) {
                SpawnSurfaceKind::Air
            } else {
                SpawnSurfaceKind::TaskbarTop
            },
        );
    }
    let mut total = 0.0_f32;
    for (&kind, &w) in &def.spawn.surfaces {
        if w > 0.0 && sites.supports(kind) {
            total += w;
        }
    }
    if total <= 0.0 {
        return None;
    }
    let mut pick = rng.range_f32(0.0, total);
    for (&kind, &w) in &def.spawn.surfaces {
        if w > 0.0 && sites.supports(kind) {
            pick -= w;
            if pick <= 0.0 {
                return Some(kind);
            }
        }
    }
    None
}

pub(super) fn sample_surface_fraction(
    seed_key: u64,
    ordinal: usize,
    rng: &mut crate::world::entity::SplitMix64,
) -> f32 {
    let lane = (seed_key as usize % 3) as f32 * 0.06;
    let base = if ordinal == 0 {
        0.16 + lane
    } else {
        0.14 + (((ordinal * 37 + (seed_key % 5) as usize * 11) % 100) as f32 / 100.0) * 0.72
    };
    let jitter = rng.range_f32(-0.05, 0.05);
    (base + jitter).clamp(0.08, 0.92)
}

pub(super) fn pick_air_altitude(
    compiled: &CompiledEntityDef,
    mon: &MonitorState,
    ground_y: f32,
    dpi_scale: f32,
    rng: &mut crate::world::entity::SplitMix64,
) -> f32 {
    if let LocomotionSpec::FreeFlyer {
        altitude_band_dip,
        altitude_from,
        ..
    } = &compiled.locomotion
    {
        let alt = rng.range_f32(altitude_band_dip[0], altitude_band_dip[1]) * dpi_scale;
        return match altitude_from {
            crate::world::types::AltitudeOrigin::ScreenTop => {
                alt.clamp(8.0, (ground_y - 8.0).max(8.0))
            }
            crate::world::types::AltitudeOrigin::ScreenBottom => {
                (mon.bounds.height() as f32 - alt).clamp(8.0, ground_y.max(8.0))
            }
            crate::world::types::AltitudeOrigin::Surface => (ground_y - alt).max(12.0),
        };
    }
    (ground_y - 72.0 * dpi_scale).max(16.0)
}

pub(super) fn resolve_window_anchor(
    mon: &MonitorState,
    (wid, rect): (WindowInstanceId, DesktopRectPx),
    frac: f32,
    top_edge: bool,
) -> (Anchor, f32, f32, bool) {
    let off_x = (rect.width().max(32) as f32) * frac;
    let x_local = (rect.left - mon.bounds.left) as f32 + off_x;
    let y_local = if top_edge {
        (rect.top - mon.bounds.top) as f32
    } else {
        (rect.bottom - mon.bounds.top) as f32
    };
    let surf = if top_edge {
        SurfaceRef::WindowTop(wid)
    } else {
        SurfaceRef::WindowBottom(wid)
    };
    (
        Anchor::Surface {
            surface: surf,
            offset_x: off_x,
        },
        x_local,
        y_local,
        true,
    )
}

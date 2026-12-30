use super::*;

pub(super) fn draw_arc_shape<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    shape: &BoneShape,
    bufs: &mut ScratchBuffers,
) {
    let BoneShape::Arc {
        cx,
        cy,
        rx,
        ry,
        radius,
        start_deg,
        sweep_deg,
        end_deg,
        width,
        color_slot,
        alpha,
    } = shape
    else {
        return;
    };
    let a = sanitize_alpha(*alpha) * xf.alpha;
    let (erx, ery) = match radius {
        Some(r) => (*r, *r),
        None => (*rx, *ry),
    };
    let sweep = match (sweep_deg, end_deg) {
        (Some(s), _) => *s,
        (None, Some(e)) => *e - *start_deg,
        (None, None) => 0.0,
    };
    if a <= 0.001 || erx <= 0.0 || ery <= 0.0 || sweep.abs() <= 0.01 {
        return;
    }
    let steps = ((sweep.abs() / 12.0).ceil() as usize).clamp(6, 32);
    bufs.screen.clear();
    for i in 0..=steps {
        let frac = i as f32 / steps as f32;
        let rad = (*start_deg + sweep * frac).to_radians();
        let (sn, cs) = rad.sin_cos();
        bufs.screen.push(transform_bone_point(
            ctx,
            xf,
            *cx + erx * cs,
            *cy + ery * sn,
        ));
    }
    let col = resolve_color(ctx, color_slot, a);
    target.stroke_polyline(&bufs.screen, (*width * ctx.scale).max(0.75), col);
}

pub(super) fn build_local_ellipse_poly(
    out: &mut Vec<[f32; 2]>,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    verts: usize,
) {
    out.clear();
    for k in 0..verts {
        let a = (k as f32 / verts as f32) * std::f32::consts::TAU;
        let (sn, cs) = a.sin_cos();
        out.push([cx + rx * cs, cy + ry * sn]);
    }
}

pub(super) fn build_local_rounded_rect_poly(
    out: &mut Vec<[f32; 2]>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) {
    out.clear();
    let corner_r = radius.clamp(0.0, (width * 0.5).min(height * 0.5));
    if corner_r <= 0.1 {
        out.extend_from_slice(&[
            [x, y],
            [x + width, y],
            [x + width, y + height],
            [x, y + height],
        ]);
        return;
    }
    let corners = [
        (
            x + width - corner_r,
            y + corner_r,
            -std::f32::consts::FRAC_PI_2,
        ),
        (x + width - corner_r, y + height - corner_r, 0.0),
        (
            x + corner_r,
            y + height - corner_r,
            std::f32::consts::FRAC_PI_2,
        ),
        (x + corner_r, y + corner_r, std::f32::consts::PI),
    ];
    for (ccx, ccy, a0) in corners {
        for step in 0..=3 {
            let ang = a0 + (step as f32 / 3.0) * std::f32::consts::FRAC_PI_2;
            let (sn, cs) = ang.sin_cos();
            out.push([ccx + corner_r * cs, ccy + corner_r * sn]);
        }
    }
}

pub(super) fn fill_local_polygon_gradient<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    (from, to, stops, alpha): ([f32; 2], [f32; 2], &[GradientStop], f32),
    bufs: &mut ScratchBuffers,
) {
    const SLABS: usize = 12;
    if bufs.local_poly.len() < 3 || stops.is_empty() {
        return;
    }
    let (g0, g1) = resolve_gradient_axis(&bufs.local_poly, from, to);
    let dx = g1[0] - g0[0];
    let dy = g1[1] - g0[1];
    let len_sq = (dx * dx + dy * dy).max(1e-4);

    let mut u_min = f32::INFINITY;
    let mut u_max = f32::NEG_INFINITY;
    for p in &bufs.local_poly {
        let u = ((p[0] - g0[0]) * dx + (p[1] - g0[1]) * dy) / len_sq;
        u_min = u_min.min(u);
        u_max = u_max.max(u);
    }
    if !u_min.is_finite() || !u_max.is_finite() || (u_max - u_min) <= 1e-4 {
        let col = sample_gradient_stops(ctx, stops, 0.5, alpha);
        bufs.screen.clear();
        for p in &bufs.local_poly {
            bufs.screen.push(transform_bone_point(ctx, xf, p[0], p[1]));
        }
        target.fill_polygon(&bufs.screen, col);
        return;
    }

    let span = u_max - u_min;
    let overlap = span * (0.04 / SLABS as f32);
    for k in 0..SLABS {
        let lo = u_min + span * (k as f32 / SLABS as f32);
        let hi = u_min
            + span * ((k + 1) as f32 / SLABS as f32)
            + if k + 1 < SLABS { overlap } else { 0.0 };
        clip_polygon_half_plane(
            &bufs.local_poly,
            &mut bufs.clip_a,
            g0,
            [dx, dy],
            len_sq,
            lo,
            true,
        );
        clip_polygon_half_plane(
            &bufs.clip_a,
            &mut bufs.clip_b,
            g0,
            [dx, dy],
            len_sq,
            hi,
            false,
        );
        if bufs.clip_b.len() >= 3 {
            let col = sample_gradient_stops(ctx, stops, ((lo + hi) * 0.5).clamp(0.0, 1.0), alpha);
            bufs.screen.clear();
            for p in &bufs.clip_b {
                bufs.screen.push(transform_bone_point(ctx, xf, p[0], p[1]));
            }
            target.fill_polygon(&bufs.screen, col);
        }
    }
}

fn resolve_gradient_axis(poly: &[[f32; 2]], from: [f32; 2], to: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    if dx * dx + dy * dy > 1e-4 {
        return (from, to);
    }
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in poly {
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    ([0.0, min_y], [0.0, (max_y).max(min_y + 1.0)])
}

fn clip_polygon_half_plane(
    src: &[[f32; 2]],
    dst: &mut Vec<[f32; 2]>,
    origin: [f32; 2],
    dir: [f32; 2],
    len_sq: f32,
    bound: f32,
    keep_greater: bool,
) {
    dst.clear();
    if src.len() < 3 {
        return;
    }
    let eval_u = |p: [f32; 2]| ((p[0] - origin[0]) * dir[0] + (p[1] - origin[1]) * dir[1]) / len_sq;
    let inside = |u: f32| if keep_greater { u >= bound } else { u <= bound };

    let mut prev = src[src.len() - 1];
    let mut prev_u = eval_u(prev);
    let mut prev_in = inside(prev_u);

    for &curr in src {
        let curr_u = eval_u(curr);
        let curr_in = inside(curr_u);
        if curr_in != prev_in {
            let denom = curr_u - prev_u;
            let t = if denom.abs() > 1e-6 {
                ((bound - prev_u) / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            dst.push([
                prev[0] + (curr[0] - prev[0]) * t,
                prev[1] + (curr[1] - prev[1]) * t,
            ]);
        }
        if curr_in {
            dst.push(curr);
        }
        prev = curr;
        prev_u = curr_u;
        prev_in = curr_in;
    }
}

fn sample_gradient_stops(
    ctx: &RigDrawContext<'_>,
    stops: &[GradientStop],
    t: f32,
    alpha: f32,
) -> ColorRgba {
    if stops.len() == 1 {
        return resolve_color(ctx, &stops[0].color_slot, alpha);
    }
    let mut lo_idx = 0usize;
    let mut hi_idx = stops.len() - 1;
    for (i, st) in stops.iter().enumerate() {
        if st.offset <= t {
            lo_idx = i;
        }
        if st.offset >= t {
            hi_idx = i;
            break;
        }
    }
    let c0 = resolve_color(ctx, &stops[lo_idx].color_slot, alpha);
    if lo_idx == hi_idx {
        return c0;
    }
    let c1 = resolve_color(ctx, &stops[hi_idx].color_slot, alpha);
    let span = (stops[hi_idx].offset - stops[lo_idx].offset).max(1e-4);
    let f = ((t - stops[lo_idx].offset) / span).clamp(0.0, 1.0);
    ColorRgba::new(
        c0.r + (c1.r - c0.r) * f,
        c0.g + (c1.g - c0.g) * f,
        c0.b + (c1.b - c0.b) * f,
        c0.a + (c1.a - c0.a) * f,
    )
}

pub fn draw_sprite_frame_with_context<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &SpriteFrameDrawContext<'_>,
) -> bool {
    if ctx.frame_w_px == 0 || ctx.frame_h_px == 0 || !ctx.scale.is_finite() || ctx.scale <= 0.01 {
        return false;
    }
    let fw = f32::from(ctx.frame_w_px);
    let fh = f32::from(ctx.frame_h_px);
    let sx = f32::from(ctx.col) * fw;
    let sy = f32::from(ctx.row) * fh;
    if sx + fw > ctx.atlas.width_px as f32 + 0.01 || sy + fh > ctx.atlas.height_px as f32 + 0.01 {
        return false;
    }
    let eff_scale = if ctx.nearest_neighbor && ctx.scale >= 1.0 {
        ctx.scale.round()
    } else {
        ctx.scale
    };
    let sx_mul = if ctx.squash[0].is_finite() && ctx.squash[0] > 0.05 {
        ctx.squash[0]
    } else {
        1.0
    };
    let sy_mul = if ctx.squash[1].is_finite() && ctx.squash[1] > 0.05 {
        ctx.squash[1]
    } else {
        1.0
    };
    let dw = fw * eff_scale * sx_mul;
    let dh = fh * eff_scale * sy_mul;
    let mut dst_x = ctx.anchor.x - dw * 0.5;
    let mut dst_y = ctx.anchor.y - dh;
    if ctx.nearest_neighbor {
        dst_x = dst_x.round();
        dst_y = dst_y.round();
    }
    target.draw_sprite(
        ctx.atlas,
        SpriteDrawParams {
            tint: None,
            src_px: [sx, sy, fw, fh],
            dst_px: [dst_x, dst_y, dw, dh],
            rotation_rad: ctx.rotation_rad,
            flip_x: ctx.flip_x,
            alpha: ctx.alpha,
            nearest_neighbor: ctx.nearest_neighbor,
        },
    )
}

pub(crate) fn theme_palette_keys(theme: RenderThemeId) -> (&'static str, &'static str) {
    match theme {
        RenderThemeId::CompactCozy => ("cozy", "compactCozy"),
        RenderThemeId::NeutralFluent => ("fluent", "neutralFluent"),
        RenderThemeId::PixelArt => ("pixelArt", "pixel"),
    }
}

fn lookup_theme_slot<'a>(
    map: &'a ThemePaletteMap,
    theme: RenderThemeId,
    slot: &str,
) -> Option<&'a str> {
    let (k1, k2) = theme_palette_keys(theme);
    map.get(k1)
        .or_else(|| map.get(k2))
        .and_then(|pal| pal.get(slot))
        .map(String::as_str)
}

pub(super) fn resolve_color(ctx: &RigDrawContext<'_>, slot: &str, alpha: f32) -> ColorRgba {
    let base = ctx
        .entity_palette_by_theme
        .and_then(|m| lookup_theme_slot(m, ctx.theme, slot))
        .and_then(parse_hex_rgb)
        .map(|[r, g, b]| ColorRgba::from_u8(r, g, b, 255))
        .or_else(|| ctx.palette_overrides.get(slot).copied())
        .unwrap_or_else(|| {
            let hex = lookup_theme_slot(&ctx.rig.palette_by_theme, ctx.theme, slot)
                .or_else(|| ctx.rig.default_palette.get(slot).map(String::as_str))
                .unwrap_or(slot);
            let [r, g, b] = parse_hex_rgb(hex).unwrap_or([210, 218, 228]);
            ColorRgba::from_u8(r, g, b, 255)
        });
    base.with_alpha((base.a * alpha).clamp(0.0, 1.0))
}

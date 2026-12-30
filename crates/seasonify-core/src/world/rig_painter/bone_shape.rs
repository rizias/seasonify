use super::*;

pub(super) fn draw_bone_shape<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    shape: &BoneShape,
    bufs: &mut ScratchBuffers,
) {
    match shape {
        BoneShape::Light { layers } => draw_light(target, ctx, xf, layers),
        BoneShape::Ellipse {
            cx,
            cy,
            rx,
            ry,
            color_slot,
            fill,
            alpha,
        } => draw_ellipse_shape(
            target,
            ctx,
            xf,
            [*cx, *cy, *rx, *ry, sanitize_alpha(*alpha) * xf.alpha],
            color_slot,
            fill.as_ref(),
            bufs,
        ),
        BoneShape::RoundedRect {
            x,
            y,
            w,
            h,
            radius,
            color_slot,
            fill,
            alpha,
        } => draw_rounded_rect_shape(
            target,
            ctx,
            xf,
            [*x, *y, *w, *h, *radius, sanitize_alpha(*alpha) * xf.alpha],
            color_slot,
            fill.as_ref(),
            bufs,
        ),
        BoneShape::Polygon {
            pts,
            point_bones,
            color_slot,
            fill,
            alpha,
        } => draw_polygon_shape(
            target,
            ctx,
            xf,
            (pts, point_bones),
            color_slot,
            (fill.as_ref(), sanitize_alpha(*alpha) * xf.alpha),
            bufs,
        ),
        BoneShape::Polyline {
            pts,
            point_bones,
            width,
            color_slot,
            alpha,
        } => {
            let a = sanitize_alpha(*alpha) * xf.alpha;
            if pts.len() >= 2 && a > 0.001 {
                let col = resolve_color(ctx, color_slot, a);
                transform_vertices(ctx, xf, pts, point_bones, bufs);
                target.stroke_polyline(&bufs.screen, (*width * ctx.scale).max(0.75), col);
            }
        }
        BoneShape::Path { .. } => draw_path_shape(target, ctx, xf, shape, bufs),
        BoneShape::Arc { .. } => draw_arc_shape(target, ctx, xf, shape, bufs),
    }
}

fn transform_vertices(
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    pts: &[[f32; 2]],
    bindings: &[Option<String>],
    bufs: &mut ScratchBuffers,
) {
    bufs.screen.clear();
    for (idx, p) in pts.iter().enumerate() {
        let point_xf = vertex_transform(ctx.rig, xf, &bufs.world, bindings, idx);
        bufs.screen
            .push(transform_bone_point(ctx, point_xf, p[0], p[1]));
    }
}

fn vertex_transform(
    rig: &RigDef,
    fallback: WorldBoneTransform,
    world: &[WorldBoneTransform; MAX_RIG_BONES],
    bindings: &[Option<String>],
    index: usize,
) -> WorldBoneTransform {
    bindings
        .get(index)
        .and_then(Option::as_ref)
        .and_then(|name| rig.bone_index(name))
        .map_or(fallback, |i| world[usize::from(i)])
}

fn draw_light<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    layers: &[LightLayer],
) {
    let intensity = xf.alpha;
    let blend = |[min, max]: [f32; 2]| min + (max - min) * intensity;
    for layer in layers {
        if layer.hidden_in == Some(ctx.theme) || intensity < layer.min_intensity {
            continue;
        }
        let radius = blend(layer.radius) * ctx.scale;
        let color = resolve_color(ctx, &layer.color_slot, blend(layer.opacity));
        let (x, y) = transform_bone_point(ctx, xf, layer.offset[0], layer.offset[1]);
        target.fill_ellipse(x, y, radius * xf.sx, radius * xf.sy, color);
    }
}

fn draw_ellipse_shape<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    geom: [f32; 5],
    color_slot: &str,
    fill: Option<&ShapeFill>,
    bufs: &mut ScratchBuffers,
) {
    let [cx, cy, rx, ry, alpha] = geom;
    if alpha <= 0.001 || rx <= 0.0 || ry <= 0.0 {
        return;
    }
    if let Some(ShapeFill::LinearGradient { from, to, stops }) = fill {
        build_local_ellipse_poly(&mut bufs.local_poly, cx, cy, rx, ry, 18);
        fill_local_polygon_gradient(target, ctx, xf, (*from, *to, stops, alpha), bufs);
        return;
    }
    let slot = match fill {
        Some(ShapeFill::Solid { color_slot: s }) => s.as_str(),
        _ => color_slot,
    };
    let col = resolve_color(ctx, slot, alpha);
    let erx = (rx * xf.sx).abs();
    let ery = (ry * xf.sy).abs();
    if xf.rot.abs() >= 0.02 && (erx - ery).abs() > 0.05 {
        const VERTS: usize = 16;
        bufs.screen.clear();
        for k in 0..VERTS {
            let a = (k as f32 / VERTS as f32) * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            bufs.screen
                .push(transform_bone_point(ctx, xf, cx + rx * cs, cy + ry * sn));
        }
        target.fill_polygon(&bufs.screen, col);
    } else {
        let (wx, wy) = transform_bone_point(ctx, xf, cx, cy);
        target.fill_ellipse(
            wx,
            wy,
            (erx * ctx.scale).max(0.5),
            (ery * ctx.scale).max(0.5),
            col,
        );
    }
}

fn draw_rounded_rect_shape<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    geom: [f32; 6],
    color_slot: &str,
    fill: Option<&ShapeFill>,
    bufs: &mut ScratchBuffers,
) {
    let [x, y, width, height, radius, alpha] = geom;
    if alpha <= 0.001 || width <= 0.0 || height <= 0.0 {
        return;
    }
    if let Some(ShapeFill::LinearGradient { from, to, stops }) = fill {
        build_local_rounded_rect_poly(&mut bufs.local_poly, x, y, width, height, radius);
        fill_local_polygon_gradient(target, ctx, xf, (*from, *to, stops, alpha), bufs);
        return;
    }
    let slot = match fill {
        Some(ShapeFill::Solid {
            color_slot: slot_name,
        }) => slot_name.as_str(),
        _ => color_slot,
    };
    let col = resolve_color(ctx, slot, alpha);
    if xf.rot.abs() < 0.02 {
        let (p0x, p0y) = transform_bone_point(ctx, xf, x, y);
        let (p1x, p1y) = transform_bone_point(ctx, xf, x + width, y + height);
        target.fill_rounded_rect(
            p0x.min(p1x),
            p0y.min(p1y),
            (p1x - p0x).abs().max(0.5),
            (p1y - p0y).abs().max(0.5),
            (radius * ctx.scale).max(0.0),
            col,
        );
    } else {
        build_local_rounded_rect_poly(&mut bufs.local_poly, x, y, width, height, radius);
        bufs.screen.clear();
        for pt in &bufs.local_poly {
            bufs.screen
                .push(transform_bone_point(ctx, xf, pt[0], pt[1]));
        }
        target.fill_polygon(&bufs.screen, col);
    }
}

fn draw_polygon_shape<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    (pts, bindings): (&[[f32; 2]], &[Option<String>]),
    color_slot: &str,
    (fill, alpha): (Option<&ShapeFill>, f32),
    bufs: &mut ScratchBuffers,
) {
    if pts.len() < 3 || alpha <= 0.001 {
        return;
    }
    if let Some(ShapeFill::LinearGradient { from, to, stops }) = fill {
        bufs.local_poly.clear();
        if bindings.is_empty() {
            bufs.local_poly.extend_from_slice(pts);
            fill_local_polygon_gradient(target, ctx, xf, (*from, *to, stops, alpha), bufs);
            return;
        }
        for (i, &p) in pts.iter().enumerate() {
            let bone = vertex_transform(ctx.rig, xf, &bufs.world, bindings, i);
            bufs.local_poly.push(rig_point(bone, p));
        }
        let gradient = (
            rig_point(xf, *from),
            rig_point(xf, *to),
            stops.as_slice(),
            alpha,
        );
        fill_local_polygon_gradient(target, ctx, WorldBoneTransform::default(), gradient, bufs);
        return;
    }
    let slot = match fill {
        Some(ShapeFill::Solid { color_slot: s }) => s.as_str(),
        _ => color_slot,
    };
    let col = resolve_color(ctx, slot, alpha);
    transform_vertices(ctx, xf, pts, bindings, bufs);
    target.fill_polygon(&bufs.screen, col);
}

fn draw_path_shape<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    shape: &BoneShape,
    bufs: &mut ScratchBuffers,
) {
    let BoneShape::Path {
        start,
        segments,
        closed,
        color_slot,
        fill,
        stroke_color_slot,
        stroke_width,
        alpha,
    } = shape
    else {
        return;
    };
    let a = sanitize_alpha(*alpha) * xf.alpha;
    if a <= 0.001 || segments.is_empty() {
        return;
    }
    flatten_path_segments(&mut bufs.local_poly, *start, segments);

    if let Some(ShapeFill::LinearGradient { from, to, stops }) = fill {
        if bufs.local_poly.len() >= 3 {
            fill_local_polygon_gradient(target, ctx, xf, (*from, *to, stops, a), bufs);
        }
    } else if let Some(slot) = match fill {
        Some(ShapeFill::Solid { color_slot: s }) => Some(s.as_str()),
        None => color_slot.as_deref(),
        _ => None,
    } && bufs.local_poly.len() >= 3
        && (*closed || fill.is_some() || *stroke_width <= 0.0)
    {
        let col = resolve_color(ctx, slot, a);
        bufs.screen.clear();
        for p in &bufs.local_poly {
            bufs.screen.push(transform_bone_point(ctx, xf, p[0], p[1]));
        }
        target.fill_polygon(&bufs.screen, col);
    }

    let stroke_slot = stroke_color_slot.as_deref().or_else(|| {
        (!*closed && fill.is_none())
            .then_some(color_slot.as_deref())
            .flatten()
    });
    if *stroke_width > 0.0
        && let Some(ss) = stroke_slot
        && bufs.local_poly.len() >= 2
    {
        let scol = resolve_color(ctx, ss, a);
        bufs.screen.clear();
        for p in &bufs.local_poly {
            bufs.screen.push(transform_bone_point(ctx, xf, p[0], p[1]));
        }
        if *closed && let Some(&first) = bufs.screen.first() {
            bufs.screen.push(first);
        }
        target.stroke_polyline(&bufs.screen, (*stroke_width * ctx.scale).max(0.75), scol);
    }
}

fn flatten_path_segments(out: &mut Vec<[f32; 2]>, start: [f32; 2], segments: &[PathSegment]) {
    out.clear();
    out.push(start);
    let mut cur = start;
    for seg in segments {
        match *seg {
            PathSegment::LineTo { to } => {
                out.push(to);
                cur = to;
            }
            PathSegment::CubicTo { c1, c2, to } => {
                const STEPS: usize = 10;
                for step in 1..=STEPS {
                    let t = step as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let w0 = u * u * u;
                    let w1 = 3.0 * u * u * t;
                    let w2 = 3.0 * u * t * t;
                    let w3 = t * t * t;
                    out.push([
                        w0 * cur[0] + w1 * c1[0] + w2 * c2[0] + w3 * to[0],
                        w0 * cur[1] + w1 * c1[1] + w2 * c2[1] + w3 * to[1],
                    ]);
                }
                cur = to;
            }
        }
    }
}

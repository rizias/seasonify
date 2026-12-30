use super::*;

pub(super) fn validate_shape_fill(fill: &ShapeFill, path: &str) -> Result<(), String> {
    match fill {
        ShapeFill::Solid { color_slot } => {
            if color_slot.trim().is_empty()
                || (color_slot.starts_with('#') && parse_hex_rgb(color_slot).is_none())
            {
                return Err(format!("{path}.colorSlot: invalid color slot"));
            }
        }
        ShapeFill::LinearGradient { from, to, stops } => {
            if !from[0].is_finite()
                || !from[1].is_finite()
                || !to[0].is_finite()
                || !to[1].is_finite()
            {
                return Err(format!("{path}: non-finite gradient endpoints"));
            }
            if stops.len() < 2 || stops.len() > 16 {
                return Err(format!("{path}.stops: must have 2..=16 gradient stops"));
            }
            for (idx, st) in stops.iter().enumerate() {
                if !st.offset.is_finite() || !(0.0..=1.0).contains(&st.offset) {
                    return Err(format!(
                        "{path}.stops[{idx}].offset: must be finite in 0.0..=1.0"
                    ));
                }
                if st.color_slot.trim().is_empty()
                    || (st.color_slot.starts_with('#') && parse_hex_rgb(&st.color_slot).is_none())
                {
                    return Err(format!("{path}.stops[{idx}].colorSlot: invalid color"));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn validate_bone_shape(
    rig: &RigDef,
    shape: &BoneShape,
    path: &str,
) -> Result<(), String> {
    match shape {
        BoneShape::Light { layers } => validate_light_layers(layers, path)?,
        BoneShape::Ellipse {
            cx,
            cy,
            rx,
            ry,
            color_slot,
            fill,
            alpha,
        } => {
            check_alpha_and_slot_hex(*alpha, color_slot, fill.as_ref(), path)?;
            if !valid_ellipse([*cx, *cy], [*rx, *ry]) {
                return Err(format!("{path}: invalid ellipse geometry"));
            }
        }
        BoneShape::RoundedRect { .. } => validate_rounded_rect_shape(shape, path)?,
        BoneShape::Polygon {
            pts,
            point_bones,
            color_slot,
            fill,
            alpha,
        } => {
            check_alpha_and_slot_hex(*alpha, color_slot, fill.as_ref(), path)?;
            validate_vertex_slice(path, pts, 3)?;
            validate_point_bones(rig, path, pts, point_bones)?;
        }
        BoneShape::Polyline {
            pts,
            width,
            color_slot,
            alpha,
            point_bones,
        } => {
            check_alpha_and_slot_hex(*alpha, color_slot, None, path)?;
            validate_polyline_geometry(rig, path, *width, pts, point_bones)?;
        }
        BoneShape::Path {
            start,
            segments,
            color_slot,
            fill,
            stroke_color_slot,
            stroke_width,
            alpha,
            ..
        } => validate_path_shape(
            path,
            *start,
            segments,
            color_slot.as_deref(),
            fill.as_ref(),
            stroke_color_slot.as_deref(),
            (*stroke_width, *alpha),
        )?,
        BoneShape::Arc { .. } => validate_arc_bone_shape(shape, path)?,
    }
    Ok(())
}

fn validate_rounded_rect_shape(shape: &BoneShape, path: &str) -> Result<(), String> {
    let BoneShape::RoundedRect {
        x,
        y,
        w,
        h,
        radius,
        color_slot,
        fill,
        alpha,
    } = shape
    else {
        return Ok(());
    };
    check_alpha_and_slot_hex(*alpha, color_slot, fill.as_ref(), path)?;
    if ![*x, *y, *w, *h, *radius].iter().all(|v| v.is_finite())
        || *w <= 0.0
        || *h <= 0.0
        || !(0.0..=MAX_RADIUS_DIP).contains(radius)
    {
        return Err(format!("{path}: invalid roundedRect geometry"));
    }
    Ok(())
}

fn validate_arc_bone_shape(shape: &BoneShape, path: &str) -> Result<(), String> {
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
        return Ok(());
    };
    validate_arc_shape(
        path,
        [*cx, *cy, *rx, *ry, *start_deg, *width, *alpha],
        *radius,
        *sweep_deg,
        *end_deg,
        color_slot,
    )
}

fn valid_ellipse(center: [f32; 2], radii: [f32; 2]) -> bool {
    center.into_iter().all(f32::is_finite)
        && radii.into_iter().all(|r| r > 0.0 && r <= MAX_RADIUS_DIP)
}

fn validate_light_layers(layers: &[LightLayer], path: &str) -> Result<(), String> {
    if layers.is_empty() || layers.len() > 8 {
        return Err(format!("{path}.layers: expected 1..=8 light layers"));
    }
    for layer in layers {
        if !layer.offset.into_iter().all(f32::is_finite)
            || !layer
                .radius
                .into_iter()
                .all(|r| (0.0..=MAX_RADIUS_DIP).contains(&r))
            || !layer.opacity.into_iter().all(|a| (0.0..=1.0).contains(&a))
            || !(0.0..=1.0).contains(&layer.min_intensity)
        {
            return Err(format!(
                "{path}.layers: invalid light radius, offset, or opacity"
            ));
        }
        check_alpha_and_slot_hex(1.0, &layer.color_slot, None, path)?;
    }
    Ok(())
}

fn validate_polyline_geometry(
    rig: &RigDef,
    path: &str,
    width: f32,
    pts: &[[f32; 2]],
    point_bones: &[Option<String>],
) -> Result<(), String> {
    if !width.is_finite() || width <= 0.0 || width > MAX_RADIUS_DIP {
        return Err(format!("{path}.width: invalid polyline width"));
    }
    validate_point_bones(rig, path, pts, point_bones)?;
    validate_vertex_slice(path, pts, 2)
}

fn validate_point_bones(
    rig: &RigDef,
    path: &str,
    pts: &[[f32; 2]],
    point_bones: &[Option<String>],
) -> Result<(), String> {
    if !point_bones.is_empty()
        && (point_bones.len() != pts.len()
            || point_bones
                .iter()
                .flatten()
                .any(|name| rig.bone_index(name).is_none()))
    {
        return Err(format!(
            "{path}.pointBones: expected one known bone or null per point"
        ));
    }
    Ok(())
}

fn validate_path_shape(
    path: &str,
    start: [f32; 2],
    segments: &[PathSegment],
    color_slot: Option<&str>,
    fill: Option<&ShapeFill>,
    stroke_slot: Option<&str>,
    (stroke_width, alpha): (f32, f32),
) -> Result<(), String> {
    check_alpha_and_slot_hex(alpha, color_slot.unwrap_or(""), fill, path)?;
    if let Some(ss) = stroke_slot
        && ss.starts_with('#')
        && parse_hex_rgb(ss).is_none()
    {
        return Err(format!("{path}.strokeColorSlot: invalid hex '{ss}'"));
    }
    if !start[0].is_finite() || !start[1].is_finite() {
        return Err(format!("{path}.start: non-finite coordinates"));
    }
    if !stroke_width.is_finite() || !(0.0..=MAX_RADIUS_DIP).contains(&stroke_width) {
        return Err(format!("{path}.strokeWidth: invalid stroke width"));
    }
    if segments.is_empty() || segments.len() > MAX_POLYGON_VERTS {
        return Err(format!(
            "{path}.segments: must have 1..={MAX_POLYGON_VERTS} segments"
        ));
    }
    for (idx, seg) in segments.iter().enumerate() {
        let ok = match seg {
            PathSegment::LineTo { to } => to[0].is_finite() && to[1].is_finite(),
            PathSegment::CubicTo { c1, c2, to } => [c1[0], c1[1], c2[0], c2[1], to[0], to[1]]
                .iter()
                .all(|v| v.is_finite()),
        };
        if !ok {
            return Err(format!("{path}.segments[{idx}]: non-finite point"));
        }
    }
    Ok(())
}

fn validate_arc_shape(
    path: &str,
    nums: [f32; 7],
    radius: Option<f32>,
    sweep_deg: Option<f32>,
    end_deg: Option<f32>,
    color_slot: &str,
) -> Result<(), String> {
    let [cx, cy, rx, ry, start_deg, width, alpha] = nums;
    check_alpha_and_slot_hex(alpha, color_slot, None, path)?;
    if ![cx, cy, rx, ry, start_deg, width]
        .iter()
        .all(|v| v.is_finite())
        || width <= 0.0
        || width > MAX_RADIUS_DIP
    {
        return Err(format!("{path}: invalid arc parameters"));
    }
    let (eff_rx, eff_ry) = match radius {
        Some(r) => (r, r),
        None => (rx, ry),
    };
    if !eff_rx.is_finite()
        || !eff_ry.is_finite()
        || eff_rx <= 0.0
        || eff_ry <= 0.0
        || eff_rx > MAX_RADIUS_DIP
        || eff_ry > MAX_RADIUS_DIP
    {
        return Err(format!(
            "{path}.radius: must be finite in (0, {MAX_RADIUS_DIP}]"
        ));
    }
    let angle_ok = match (sweep_deg, end_deg) {
        (Some(s), _) => s.is_finite() && s.abs() > 0.0,
        (None, Some(e)) => e.is_finite() && (e - start_deg).abs() > 0.0,
        (None, None) => false,
    };
    if !angle_ok {
        return Err(format!("{path}.sweepDeg: must specify finite non-zero arc"));
    }
    Ok(())
}

fn validate_vertex_slice(path: &str, pts: &[[f32; 2]], min_verts: usize) -> Result<(), String> {
    if pts.len() < min_verts || pts.len() > MAX_POLYGON_VERTS {
        return Err(format!(
            "{path}.pts: count {} must be in {min_verts}..={MAX_POLYGON_VERTS}",
            pts.len()
        ));
    }
    if pts.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
        return Err(format!("{path}.pts: non-finite vertex"));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoopMode {
    #[default]
    Loop,
    Once,
    PingPong,
}

const fn default_scale_xy() -> [f32; 2] {
    [1.0, 1.0]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoneKeyframe {
    pub time_sec: f32,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default = "default_scale_xy")]
    pub scale: [f32; 2],
    #[serde(default = "default_one_f32")]
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoneTrack {
    pub bone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wave: Option<TrackWave>,
    pub keyframes: Vec<BoneKeyframe>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackWave {
    #[serde(default)]
    pub kind: WaveKind,
    pub rate_rad_s: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope_rate_rad_s: Option<f32>,
    #[serde(default = "default_one_f32")]
    pub travel_ratio: f32,
    #[serde(default)]
    pub phase_rad: f32,
    #[serde(default = "default_one_f32")]
    pub exponent: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WaveKind {
    #[default]
    Sine,
    AbsoluteSine,
    PositiveSine,
    Sawtooth,
    WheelTurn,
}

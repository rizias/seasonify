use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) struct WorldBoneTransform {
    pub(super) tx: f32,
    pub(super) ty: f32,
    pub(super) rot: f32,
    pub(super) sx: f32,
    pub(super) sy: f32,
    pub(super) alpha: f32,
}

impl Default for WorldBoneTransform {
    fn default() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            rot: 0.0,
            sx: 1.0,
            sy: 1.0,
            alpha: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RigDrawContext<'a> {
    pub rig: &'a RigDef,
    pub palette_overrides: &'a BTreeMap<String, ColorRgba>,
    pub entity_palette_by_theme: Option<&'a ThemePaletteMap>,
    pub theme: RenderThemeId,
    pub pose: &'a EvaluatedPose,
    pub origin: LocalPointPx,
    pub scale: f32,
    pub flip_x: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SpriteFrameDrawContext<'a> {
    pub atlas: &'a DecodedAtlas,
    pub frame_w_px: u16,
    pub frame_h_px: u16,
    pub col: u16,
    pub row: u16,
    pub anchor: LocalPointPx,
    pub scale: f32,
    pub squash: [f32; 2],
    pub flip_x: bool,
    pub rotation_rad: f32,
    pub alpha: f32,
    pub nearest_neighbor: bool,
}

pub fn draw_rig<T: DrawTarget + ?Sized>(
    target: &mut T,
    rig: &RigDef,
    palette_overrides: &BTreeMap<String, ColorRgba>,
    pose: &EvaluatedPose,
    origin: LocalPointPx,
    scale: f32,
    flip_x: bool,
) {
    draw_rig_with_context(
        target,
        &RigDrawContext {
            rig,
            palette_overrides,
            entity_palette_by_theme: None,
            theme: RenderThemeId::CompactCozy,
            pose,
            origin,
            scale,
            flip_x,
        },
    );
}

pub fn draw_rig_with_context<T: DrawTarget + ?Sized>(target: &mut T, ctx: &RigDrawContext<'_>) {
    draw_equipped_rig(target, ctx, None, 1.0);
}

pub(crate) fn draw_equipped_rig<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    attachment: Option<&str>,
    alpha: f32,
) {
    draw_transformed_rig(target, ctx, attachment, 0.0, alpha);
}

pub(crate) fn draw_particle_rig<T: DrawTarget>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    angle: f32,
    alpha: f32,
) {
    draw_transformed_rig(target, ctx, None, angle, alpha);
}

fn draw_transformed_rig<T: DrawTarget + ?Sized>(
    target: &mut T,
    ctx: &RigDrawContext<'_>,
    attachment: Option<&str>,
    angle: f32,
    alpha: f32,
) {
    let ctx = &RigDrawContext {
        scale: ctx.scale * ctx.rig.unit_scale,
        ..*ctx
    };
    if ctx.rig.bones.is_empty()
        || !ctx.scale.is_finite()
        || ctx.scale <= 0.01
        || !ctx.origin.x.is_finite()
        || !ctx.origin.y.is_finite()
    {
        return;
    }
    let (mut world, bone_count) = resolve_world_bone_transforms(ctx.rig, ctx.pose);
    if angle != 0.0 || alpha != 1.0 {
        let (sin, cos) = angle.sin_cos();
        for bone in &mut world[..bone_count] {
            (bone.tx, bone.ty) = (bone.tx * cos - bone.ty * sin, bone.tx * sin + bone.ty * cos);
            bone.rot += angle;
            bone.alpha *= alpha;
        }
    }
    thread_local! {
        static SCRATCH: std::cell::Cell<ScratchBuffers> = std::cell::Cell::default();
    }
    let mut scratch = SCRATCH.take();
    scratch.world = world;

    for (i, bone) in ctx.rig.bones.iter().take(bone_count).enumerate() {
        if bone.visible_in.is_some_and(|theme| theme != ctx.theme)
            || bone.hidden_in == Some(ctx.theme)
            || bone
                .attachment
                .as_deref()
                .is_some_and(|name| Some(name) != attachment)
        {
            continue;
        }
        let xf = scratch.world[i];
        for shape in &bone.shapes {
            draw_bone_shape(target, ctx, xf, shape, &mut scratch);
        }
    }
    SCRATCH.set(scratch);
}

pub(crate) fn rig_bounds(ctx: &RigDrawContext<'_>) -> Option<[f32; 4]> {
    let mut target = BoundsTarget::default();
    draw_rig_with_context(&mut target, ctx);
    target.bounds
}

#[derive(Default)]
struct BoundsTarget {
    pub(super) bounds: Option<[f32; 4]>,
}

impl BoundsTarget {
    pub(super) fn include(&mut self, extent: [f32; 4], color: ColorRgba) {
        if color.a <= 0.0 {
            return;
        }
        let b = self.bounds.get_or_insert(extent);
        b[0] = b[0].min(extent[0]);
        b[1] = b[1].min(extent[1]);
        b[2] = b[2].max(extent[2]);
        b[3] = b[3].max(extent[3]);
    }
}

impl DrawTarget for BoundsTarget {
    fn width_px(&self) -> u32 {
        u32::MAX
    }
    fn height_px(&self) -> u32 {
        u32::MAX
    }
    fn clear_transparent(&mut self) {
        self.bounds = None;
    }

    fn fill_circle(&mut self, x: f32, y: f32, r: f32, c: ColorRgba) {
        self.fill_ellipse(x, y, r, r, c);
    }

    fn fill_ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: ColorRgba) {
        self.include([x - rx, y - ry, x + rx, y + ry], c);
    }

    fn fill_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        _: f32,
        color: ColorRgba,
    ) {
        self.include([x, y, x + width, y + height], color);
    }

    fn fill_polygon(&mut self, points: &[(f32, f32)], c: ColorRgba) {
        self.stroke_polyline(points, 0.0, c);
    }

    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, c: ColorRgba) {
        let r = width * 0.5;
        for &(x, y) in points {
            self.include([x - r, y - r, x + r, y + r], c);
        }
    }
}

#[derive(Default)]
pub(super) struct ScratchBuffers {
    pub(super) world: [WorldBoneTransform; MAX_RIG_BONES],
    pub(super) screen: Vec<(f32, f32)>,
    pub(super) local_poly: Vec<[f32; 2]>,
    pub(super) clip_a: Vec<[f32; 2]>,
    pub(super) clip_b: Vec<[f32; 2]>,
}

fn resolve_world_bone_transforms(
    rig: &RigDef,
    pose: &EvaluatedPose,
) -> ([WorldBoneTransform; MAX_RIG_BONES], usize) {
    let bone_count = rig.bones.len().min(MAX_RIG_BONES);
    let mut world = [WorldBoneTransform::default(); MAX_RIG_BONES];
    let mut computed = [false; MAX_RIG_BONES];

    for _pass in 0..bone_count {
        let mut any_pending = false;
        for i in 0..bone_count {
            if computed[i] {
                continue;
            }
            let bone = &rig.bones[i];
            let Some(parent_xf) =
                lookup_parent_transform(rig, bone.parent.as_deref(), bone_count, &computed, &world)
            else {
                any_pending = true;
                continue;
            };
            let eval = pose.bones.iter().find(|b| usize::from(b.bone_index) == i);
            world[i] = combine_bone_transform(parent_xf, bone.pivot, eval);
            computed[i] = true;
        }
        if !any_pending {
            break;
        }
    }
    (world, bone_count)
}

fn lookup_parent_transform(
    rig: &RigDef,
    parent_name: Option<&str>,
    bone_count: usize,
    computed: &[bool; MAX_RIG_BONES],
    world: &[WorldBoneTransform; MAX_RIG_BONES],
) -> Option<WorldBoneTransform> {
    let Some(pname) = parent_name else {
        return Some(WorldBoneTransform::default());
    };
    let Some(pidx) = rig.bone_index(pname).map(usize::from) else {
        return Some(WorldBoneTransform::default());
    };
    if pidx >= bone_count {
        return Some(WorldBoneTransform::default());
    }
    if !computed[pidx] {
        return None;
    }
    Some(world[pidx])
}

fn combine_bone_transform(
    parent_xf: WorldBoneTransform,
    pivot: [f32; 2],
    eval: Option<&EvaluatedBone>,
) -> WorldBoneTransform {
    let (off_x, off_y, rot, sx, sy) = sanitize_evaluated_bone(eval);
    let (sin_p, cos_p) = parent_xf.rot.sin_cos();
    let lx = (pivot[0] + off_x) * parent_xf.sx;
    let ly = (pivot[1] + off_y) * parent_xf.sy;
    WorldBoneTransform {
        tx: parent_xf.tx + lx * cos_p - ly * sin_p,
        ty: parent_xf.ty + lx * sin_p + ly * cos_p,
        rot: parent_xf.rot + rot,
        sx: parent_xf.sx * sx,
        sy: parent_xf.sy * sy,
        alpha: parent_xf.alpha * eval.map_or(1.0, |b| sanitize_alpha(b.alpha)),
    }
}

fn sanitize_evaluated_bone(eval: Option<&EvaluatedBone>) -> (f32, f32, f32, f32, f32) {
    let Some(e) = eval else {
        return (0.0, 0.0, 0.0, 1.0, 1.0);
    };
    let ox = if e.offset[0].is_finite() {
        e.offset[0]
    } else {
        0.0
    };
    let oy = if e.offset[1].is_finite() {
        e.offset[1]
    } else {
        0.0
    };
    let rot = if e.rotation_rad.is_finite() {
        e.rotation_rad
    } else {
        0.0
    };
    let sx = if e.scale[0].is_finite() {
        e.scale[0].clamp(0.1, 4.0)
    } else {
        1.0
    };
    let sy = if e.scale[1].is_finite() {
        e.scale[1].clamp(0.1, 4.0)
    } else {
        1.0
    };
    (ox, oy, rot, sx, sy)
}

pub(super) fn transform_bone_point(
    ctx: &RigDrawContext<'_>,
    xf: WorldBoneTransform,
    px: f32,
    py: f32,
) -> (f32, f32) {
    let dir = if ctx.flip_x { -1.0_f32 } else { 1.0_f32 };
    let [rx, ry] = rig_point(xf, [px, py]);
    (
        ctx.origin.x + rx * ctx.scale * dir,
        ctx.origin.y + ry * ctx.scale,
    )
}

pub(super) fn rig_point(xf: WorldBoneTransform, [px, py]: [f32; 2]) -> [f32; 2] {
    let (sin_r, cos_r) = xf.rot.sin_cos();
    let sx = px * xf.sx;
    let sy = py * xf.sy;
    [
        xf.tx + sx * cos_r - sy * sin_r,
        xf.ty + sx * sin_r + sy * cos_r,
    ]
}

pub(super) fn sanitize_alpha(alpha: f32) -> f32 {
    if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

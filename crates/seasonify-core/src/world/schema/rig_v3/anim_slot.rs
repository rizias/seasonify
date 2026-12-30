use super::*;

pub const MAX_RIG_BONES: usize = 32;

pub const MAX_RIG_SHAPES: usize = 256;

pub const MAX_RIG_DEPTH: usize = 4;

pub const MAX_POLYGON_VERTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnimSlot {
    Idle,
    Move,
    FastMove,
    Airborne,
    Crouch,
    Land,
    Interact,
    Climb,
    Sleep,
    Emerge,
    Burrow,
    React,
    Sway,
    Charges,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientStop {
    pub offset: f32,
    #[serde(alias = "color")]
    pub color_slot: String,
}

const fn default_grad_to() -> [f32; 2] {
    [0.0, 16.0]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ShapeFill {
    Solid {
        color_slot: String,
    },
    LinearGradient {
        #[serde(default)]
        from: [f32; 2],
        #[serde(default = "default_grad_to")]
        to: [f32; 2],
        stops: Vec<GradientStop>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PathSegment {
    #[serde(alias = "line")]
    LineTo { to: [f32; 2] },
    #[serde(alias = "cubic", alias = "cubicBezier")]
    CubicTo {
        c1: [f32; 2],
        c2: [f32; 2],
        to: [f32; 2],
    },
}

const fn default_arc_width() -> f32 {
    2.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "shape",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BoneShape {
    Light {
        layers: Vec<LightLayer>,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        #[serde(default)]
        color_slot: String,
        #[serde(default)]
        fill: Option<ShapeFill>,
        #[serde(default = "default_one_f32")]
        alpha: f32,
    },
    RoundedRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        color_slot: String,
        #[serde(default)]
        fill: Option<ShapeFill>,
        #[serde(default = "default_one_f32")]
        alpha: f32,
    },
    Polygon {
        pts: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        point_bones: Vec<Option<String>>,
        #[serde(default)]
        color_slot: String,
        #[serde(default)]
        fill: Option<ShapeFill>,
        #[serde(default = "default_one_f32")]
        alpha: f32,
    },
    Polyline {
        pts: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        point_bones: Vec<Option<String>>,
        width: f32,
        color_slot: String,
        #[serde(default = "default_one_f32")]
        alpha: f32,
    },
    Path {
        start: [f32; 2],
        segments: Vec<PathSegment>,
        #[serde(default = "default_true")]
        closed: bool,
        #[serde(default)]
        color_slot: Option<String>,
        #[serde(default)]
        fill: Option<ShapeFill>,
        #[serde(default)]
        stroke_color_slot: Option<String>,
        #[serde(default)]
        stroke_width: f32,
        #[serde(default = "default_one_f32")]
        alpha: f32,
    },
    Arc {
        cx: f32,
        cy: f32,
        #[serde(default)]
        rx: f32,
        #[serde(default)]
        ry: f32,
        #[serde(default)]
        radius: Option<f32>,
        start_deg: f32,
        #[serde(default)]
        sweep_deg: Option<f32>,
        #[serde(default)]
        end_deg: Option<f32>,
        #[serde(default = "default_arc_width")]
        width: f32,
        color_slot: String,
        #[serde(default = "default_one_f32")]
        alpha: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightLayer {
    #[serde(default)]
    pub offset: [f32; 2],
    pub radius: [f32; 2],
    pub opacity: [f32; 2],
    pub color_slot: String,
    #[serde(default)]
    pub min_intensity: f32,
    #[serde(default)]
    pub hidden_in: Option<crate::render::RenderThemeId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RigBoneDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_in: Option<crate::render::RenderThemeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden_in: Option<crate::render::RenderThemeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<String>,
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub pivot: [f32; 2],
    #[serde(default)]
    pub shapes: Vec<BoneShape>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RigDef {
    #[serde(default = "default_one_f32")]
    pub unit_scale: f32,
    pub id: String,
    pub bones: Vec<RigBoneDef>,
    #[serde(default)]
    pub default_palette: BTreeMap<String, String>,
    #[serde(default)]
    pub palette_by_theme: ThemePaletteMap,
}

impl RigDef {
    pub(crate) fn matches_clip(&self, clip: &AnimationClip) -> bool {
        clip.bone_tracks
            .iter()
            .any(|track| self.bone_index(&track.bone).is_some())
    }

    pub fn bone_index(&self, name: &str) -> Option<u8> {
        self.bones
            .iter()
            .position(|b| b.name == name)
            .and_then(|i| u8::try_from(i).ok())
    }

    pub fn validate(&self) -> Result<(), String> {
        self.validate_at("rig")
    }

    pub fn validate_at(&self, path: &str) -> Result<(), String> {
        if self.id.trim().is_empty() || self.id.len() > 64 {
            return Err(format!("{path}.id: must be 1..=64 chars"));
        }
        if !self.unit_scale.is_finite() || !(0.01..=16.0).contains(&self.unit_scale) {
            return Err(format!("{path}.unitScale: must be in 0.01..=16"));
        }
        if self.bones.is_empty() || self.bones.len() > MAX_RIG_BONES {
            return Err(format!(
                "{path}.bones: count {} must be in 1..={MAX_RIG_BONES}",
                self.bones.len()
            ));
        }
        let bone_map = self.collect_and_check_bones(path)?;
        self.validate_bone_hierarchy(&bone_map, path)?;
        self.validate_all_shapes(path)?;
        validate_palette_map(&self.default_palette, &format!("{path}.defaultPalette"))?;
        for (theme_name, pal) in &self.palette_by_theme {
            validate_palette_map(pal, &format!("{path}.paletteByTheme.{theme_name}"))?;
        }
        Ok(())
    }

    pub(super) fn collect_and_check_bones(
        &self,
        path: &str,
    ) -> Result<HashMap<&str, usize>, String> {
        let mut bone_map = HashMap::with_capacity(self.bones.len());
        for (idx, b) in self.bones.iter().enumerate() {
            if b.name.trim().is_empty() || b.name.len() > 32 {
                return Err(format!(
                    "{path}.bones[{idx}].name: invalid bone name '{}'",
                    b.name
                ));
            }
            if !b.pivot[0].is_finite() || !b.pivot[1].is_finite() {
                return Err(format!("{path}.bones[{idx}].pivot: non-finite coordinate"));
            }
            if bone_map.insert(b.name.as_str(), idx).is_some() {
                return Err(format!(
                    "{path}.bones[{idx}].name: duplicate bone '{}'",
                    b.name
                ));
            }
        }
        Ok(bone_map)
    }

    pub(super) fn validate_bone_hierarchy(
        &self,
        bone_map: &HashMap<&str, usize>,
        path: &str,
    ) -> Result<(), String> {
        for (idx, b) in self.bones.iter().enumerate() {
            let mut cur_parent = b.parent.as_deref();
            let mut steps = 0usize;
            while let Some(pname) = cur_parent {
                let Some(&pidx) = bone_map.get(pname) else {
                    return Err(format!(
                        "{path}.bones[{idx}].parent: missing parent bone '{pname}'"
                    ));
                };
                steps += 1;
                if steps > self.bones.len() {
                    return Err(format!(
                        "{path}.bones[{idx}].parent: cycle detected in bone hierarchy"
                    ));
                }
                cur_parent = self.bones[pidx].parent.as_deref();
            }
        }
        Ok(())
    }

    pub(super) fn validate_all_shapes(&self, path: &str) -> Result<(), String> {
        let mut total_shapes = 0usize;
        for (b_idx, b) in self.bones.iter().enumerate() {
            total_shapes += b.shapes.len();
            if total_shapes > MAX_RIG_SHAPES {
                return Err(format!(
                    "{path}.bones[{b_idx}].shapes: total shapes {total_shapes} exceeds max {MAX_RIG_SHAPES}"
                ));
            }
            for (s_idx, shape) in b.shapes.iter().enumerate() {
                let spath = format!("{path}.bones[{b_idx}].shapes[{s_idx}]");
                validate_bone_shape(self, shape, &spath)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_palette_map(
    pal: &BTreeMap<String, String>,
    path: &str,
) -> Result<(), String> {
    for (slot, hex) in pal {
        if slot.len() > 64 {
            return Err(format!("{path}: palette key exceeds 64 bytes"));
        }
        if parse_hex_rgb(hex).is_none() {
            return Err(format!("{path}.{slot}: invalid #RRGGBB color '{hex}'"));
        }
    }
    Ok(())
}

pub(super) fn check_alpha_and_slot_hex(
    alpha: f32,
    slot: &str,
    fill: Option<&ShapeFill>,
    path: &str,
) -> Result<(), String> {
    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
        return Err(format!("{path}.alpha: must be finite in 0.0..=1.0"));
    }
    if slot.starts_with('#') && parse_hex_rgb(slot).is_none() {
        return Err(format!("{path}.colorSlot: invalid hex '{slot}'"));
    }
    if let Some(f) = fill {
        validate_shape_fill(f, &format!("{path}.fill"))?;
    }
    Ok(())
}

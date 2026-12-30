use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EntityVisualKind {
    Rig {
        rig: Arc<RigDef>,
        #[serde(with = "rig_palette")]
        palette: Arc<BTreeMap<String, ColorRgba>>,
        #[serde(skip)]
        pose: EvaluatedPose,
    },
    Sprite {
        sheet: SpriteSheetId,
        #[serde(skip)]
        atlas: Option<DecodedAtlas>,
        frame_w_px: u16,
        frame_h_px: u16,
        col: u16,
        row: u16,
        pixel_art: bool,
        #[serde(skip)]
        squash: [f32; 2],
        #[serde(skip)]
        attachment_rig: Option<Arc<RigDef>>,
        #[serde(skip)]
        attachment_offset_dip: [f32; 2],
        #[serde(skip)]
        worn_head: Option<WornHeadVisual>,
    },
}

impl PartialEq for EntityVisualKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Rig { rig, palette, pose },
                Self::Rig {
                    rig: other_rig,
                    palette: other_palette,
                    pose: other_pose,
                },
            ) => rig == other_rig && palette == other_palette && pose == other_pose,
            (
                Self::Sprite {
                    sheet,
                    atlas,
                    frame_w_px,
                    frame_h_px,
                    col,
                    row,
                    pixel_art,
                    squash,
                    attachment_offset_dip,
                    worn_head,
                    ..
                },
                Self::Sprite {
                    sheet: other_sheet,
                    atlas: other_atlas,
                    frame_w_px: other_w,
                    frame_h_px: other_h,
                    col: other_col,
                    row: other_row,
                    pixel_art: other_px,
                    squash: other_sq,
                    attachment_offset_dip: other_ao,
                    worn_head: other_wh,
                    ..
                },
            ) => {
                (
                    sheet,
                    frame_w_px,
                    frame_h_px,
                    col,
                    row,
                    pixel_art,
                    squash,
                    attachment_offset_dip,
                    worn_head,
                ) == (
                    other_sheet,
                    other_w,
                    other_h,
                    other_col,
                    other_row,
                    other_px,
                    other_sq,
                    other_ao,
                    other_wh,
                ) && atlas.as_ref().map(|atlas_def| atlas_def.id)
                    == other_atlas.as_ref().map(|atlas_def| atlas_def.id)
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum PoseLabel {
    Static(&'static str),
    Shared(Arc<str>),
}

impl<'de> Deserialize<'de> for PoseLabel {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Arc::<str>::deserialize(deserializer).map(Self::Shared)
    }
}

impl From<&'static str> for PoseLabel {
    fn from(value: &'static str) -> Self {
        Self::Static(value)
    }
}

impl std::ops::Deref for PoseLabel {
    type Target = str;
    fn deref(&self) -> &str {
        match self {
            Self::Static(s) => s,
            Self::Shared(s) => s,
        }
    }
}

impl PartialEq for PoseLabel {
    fn eq(&self, rhs: &Self) -> bool {
        **self == **rhs
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityVisualState {
    pub airborne: bool,
    pub motion_slot: Option<crate::world::AnimSlot>,
    pub pose_tag: Option<PoseLabel>,
    pub emerge_frac: Option<f32>,
    pub charges: Option<u8>,
    pub part_count: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityVisual {
    pub id: EntityInstanceId,
    pub def: EntityDefId,
    pub stage: u8,
    pub tags: TagMask,
    pub entity_id: Arc<str>,
    pub category: EntityCategory,
    pub state: EntityVisualState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<Arc<str>>,
    pub pos: LocalPointPx,
    pub facing_right: bool,
    pub scale: f32,
    pub rotation_rad: f32,
    pub z_layer: i8,
    pub alpha: f32,
    pub visual: EntityVisualKind,
}

impl EntityVisual {
    pub(crate) fn preview(
        registry: &ContentRegistry,
        name: &str,
        pos: LocalPointPx,
        scale: f32,
        visual: EntityVisualKind,
    ) -> Option<Self> {
        let def = registry.compiled_for(name)?;
        Some(Self {
            id: EntityInstanceId {
                slot: 0,
                generation: 0,
            },
            def: def.def_id,
            tags: def.tag_mask,
            stage: 0,
            entity_id: def.appearance.catalog_id.clone(),
            category: def.category,
            state: EntityVisualState::default(),
            attachment: None,
            pos,
            facing_right: true,
            scale,
            rotation_rad: 0.0,
            z_layer: def.z_layer,
            alpha: 1.0,
            visual,
        })
    }
}

pub(crate) type CoverColors = [[u8; 4]; 4];

impl CoverVisual {
    pub fn points(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.heights.iter().enumerate().map(|(i, h)| {
            (
                self.origin_x + (i as f32 + 0.5) * self.segment_px,
                self.baseline_y - h,
            )
        })
    }

    pub(crate) fn new(
        def: &crate::world::SurfaceMediumDef,
        theme: RenderThemeId,
        surface: SurfaceKey,
        origin: LocalPointPx,
        segment_px: f32,
        heights: Vec<f32>,
    ) -> Self {
        let [primary_rgba, highlight_rgba, shadow_rgba, base_rgba] = Self::colors(def, theme);
        Self {
            medium_id: def.id.clone(),
            sprite: None,
            render_style: def.render_style,
            surface,
            origin_x: origin.x,
            baseline_y: origin.y,
            segment_px,
            heights,
            wind_phase: 0.0,
            sway_amp: 0.0,
            primary_rgba,
            highlight_rgba,
            shadow_rgba,
            base_rgba,
        }
    }

    pub(crate) fn colors(
        def: &crate::world::SurfaceMediumDef,
        theme: RenderThemeId,
    ) -> CoverColors {
        let (key, alias) = crate::world::rig_painter::theme_palette_keys(theme);
        let palette = def
            .palette_by_theme
            .get(key)
            .or_else(|| def.palette_by_theme.get(alias));
        let color = |slot: &str, fallback: &str| {
            palette
                .and_then(|p| p.get(slot))
                .and_then(|hex| pack_color(hex))
                .or_else(|| pack_color(fallback))
                .unwrap_or_default()
        };
        [
            color("primary", &def.primary_color),
            color("highlight", &def.highlight_color),
            color("shadow", &def.shadow_color),
            color("base", &def.shadow_color),
        ]
    }
}

pub(super) fn color_bytes(color: ColorRgba) -> [u8; 4] {
    [color.r, color.g, color.b, color.a].map(|c| (c * 255.0).round() as u8)
}

impl Serialize for ColorRgba {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        color_bytes(*self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ColorRgba {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let [r, g, b, a] = <[u8; 4]>::deserialize(deserializer)?;
        Ok(Self::from_u8(r, g, b, a))
    }
}

pub(crate) fn pack_color(hex: &str) -> Option<[u8; 4]> {
    let (rgb, alpha) = if hex.len() == 9 {
        (hex.get(..7)?, u8::from_str_radix(hex.get(7..)?, 16).ok()?)
    } else {
        (hex, 255)
    };
    let [r, g, b] = crate::packs::parse_hex_rgb(rgb)?;
    Some([r, g, b, alpha])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TintTransform {
    pub(crate) gain: [f32; 3],
    pub(crate) bias: [f32; 3],
}

impl TintTransform {
    pub(crate) fn rgb(self, color: [f32; 3], alpha: f32) -> [f32; 3] {
        std::array::from_fn(|i| color[i] * self.gain[i] + self.bias[i] * alpha)
    }

    pub fn premultiplied_bgra(self, [b, g, r, a]: [f32; 4]) -> [f32; 4] {
        let [r, g, b] = self.rgb([r, g, b], a);
        [b, g, r, a]
    }
}

pub const FROST_GRID_COLS: usize = 64;

pub const FROST_GRID_ROWS: usize = 36;

pub const FROST_GRID_CELLS: usize = FROST_GRID_COLS * FROST_GRID_ROWS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrostCells(pub [u8; FROST_GRID_CELLS]);

impl Default for FrostCells {
    fn default() -> Self {
        Self([0; FROST_GRID_CELLS])
    }
}

impl Serialize for FrostCells {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.as_slice().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FrostCells {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FrostCellsVisitor;
        impl<'de> serde::de::Visitor<'de> for FrostCellsVisitor {
            type Value = FrostCells;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "an array of {FROST_GRID_CELLS} byte density values")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut arr = [0u8; FROST_GRID_CELLS];
                for (idx, dst) in arr.iter_mut().enumerate() {
                    *dst = seq
                        .next_element()?
                        .ok_or_else(|| serde::de::Error::invalid_length(idx, &self))?;
                }
                if seq.next_element::<u8>()?.is_some() {
                    return Err(serde::de::Error::invalid_length(
                        FROST_GRID_CELLS + 1,
                        &self,
                    ));
                }
                Ok(FrostCells(arr))
            }
        }
        deserializer.deserialize_seq(FrostCellsVisitor)
    }
}

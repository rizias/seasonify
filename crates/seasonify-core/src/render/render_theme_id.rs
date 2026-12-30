use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RenderThemeId {
    CompactCozy,
    NeutralFluent,
    PixelArt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectivePrecipitation {
    Off,
    Snow,
    Rain,
    Leaves,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleAppearance {
    pub id: String,
    pub shape: ParticleShapeSpec,
    pub rig: Option<Arc<RigDef>>,
    #[serde(skip)]
    pub atlas: Option<DecodedAtlas>,
    pub(super) palettes: [Vec<[u8; 4]>; 3],
}

impl PartialEq for ParticleAppearance {
    fn eq(&self, rhs: &Self) -> bool {
        self.id == rhs.id
            && self.shape == rhs.shape
            && self.palettes == rhs.palettes
            && self.rig == rhs.rig
            && self.atlas.as_ref().map(|a| a.id) == rhs.atlas.as_ref().map(|a| a.id)
    }
}

impl ParticleAppearance {
    pub fn resolve(def: &ParticleDef, registry: &ContentRegistry) -> Arc<Self> {
        let rig = match &def.shape {
            ParticleShapeSpec::Rig { rig_id } => registry.shared_rig_named(rig_id).cloned(),
            _ => None,
        };
        let palettes = [
            RenderThemeId::CompactCozy,
            RenderThemeId::NeutralFluent,
            RenderThemeId::PixelArt,
        ]
        .map(|theme| {
            let (primary, alternate) = crate::world::rig_painter::theme_palette_keys(theme);
            def.palette_by_theme
                .get(primary)
                .or_else(|| def.palette_by_theme.get(alternate))
                .filter(|colors| !colors.is_empty())
                .unwrap_or(&def.colors)
                .iter()
                .filter_map(|hex| crate::packs::parse_hex_rgb(hex))
                .map(|[r, g, b]| [r, g, b, 255])
                .collect()
        });
        Arc::new(Self {
            id: def.id.clone(),
            shape: def.shape.clone(),
            rig,
            atlas: registry.particle_atlas(&def.id).cloned(),
            palettes,
        })
    }

    pub(crate) fn colors(&self, sample: usize) -> [[u8; 4]; 3] {
        [
            RenderThemeId::CompactCozy,
            RenderThemeId::NeutralFluent,
            RenderThemeId::PixelArt,
        ]
        .map(|theme| self.color(theme, sample))
    }

    pub fn color(&self, theme: RenderThemeId, sample: usize) -> [u8; 4] {
        let palette = &self.palettes[theme as usize];
        palette
            .get(sample % palette.len().max(1))
            .copied()
            .unwrap_or([255; 4])
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleVisual<Id = ParticleId> {
    pub def_id: Id,
    pub appearance: Arc<ParticleAppearance>,
    pub color_rgba: [u8; 4],
    pub velocity: [f32; 2],
    pub pos: LocalPointPx,
    pub radius: f32,
    pub rotation_rad: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorVisual {
    pub decor_id: crate::world::DecorId,
    pub kind: crate::world::DecorKind,
    pub points: Vec<LocalPointPx>,
    pub width_px: f32,
    pub colors: Arc<[ColorRgba]>,
    pub ornaments: Vec<ParticleVisual<crate::world::DecorId>>,
    pub phase: f32,
    pub glow: f32,
    pub sway_x_px: f32,
    pub sway_y_px: f32,
    pub is_stub: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct DecorAppearance {
    pub colors: [Arc<[ColorRgba]>; 3],
    pub ornaments: Vec<Arc<ParticleAppearance>>,
}

impl DecorAppearance {
    pub fn resolve(
        def: &crate::world::DecorDef,
        registry: &ContentRegistry,
        dir: Option<&std::path::Path>,
    ) -> Self {
        let themes = [
            RenderThemeId::CompactCozy,
            RenderThemeId::NeutralFluent,
            RenderThemeId::PixelArt,
        ];
        let palette = |theme, prefix: &str, colors: &[String]| {
            let (primary, alternate) = crate::world::rig_painter::theme_palette_keys(theme);
            let overrides = def
                .palette_by_theme
                .get(primary)
                .or_else(|| def.palette_by_theme.get(alternate));
            let mut values: Vec<_> = colors
                .iter()
                .enumerate()
                .filter_map(|(i, hex)| {
                    let value = overrides
                        .and_then(|m| m.get(&format!("{prefix}{i}")))
                        .unwrap_or(hex);
                    pack_color(value)
                })
                .collect();
            if values.is_empty() {
                values.push([255; 4]);
            }
            values
        };
        let colors = themes.map(|theme| {
            let values = match (&def.strand, &def.hanger) {
                (Some(spec), _) => palette(theme, "rope", &spec.rope.colors),
                (_, Some(spec)) => palette(theme, "color", &spec.colors),
                _ => Vec::new(),
            };
            values
                .into_iter()
                .map(|[r, g, b, a]| ColorRgba::from_u8(r, g, b, a))
                .collect()
        });
        let ornaments = def
            .strand
            .iter()
            .flat_map(|s| &s.ornaments)
            .map(|orn| {
                let rig = match &orn.shape {
                    ParticleShapeSpec::Rig { rig_id } => registry.shared_rig_named(rig_id).cloned(),
                    _ => None,
                };
                let atlas = match &orn.shape {
                    ParticleShapeSpec::Sprite { sheet, .. } => dir
                        .and_then(|dir| registry.pack_sprite(dir, sheet))
                        .cloned(),
                    _ => None,
                };
                Arc::new(ParticleAppearance {
                    id: def.id.clone(),
                    shape: orn.shape.clone(),
                    rig,
                    atlas,
                    palettes: themes.map(|theme| palette(theme, "bulb", &orn.colors)),
                })
            })
            .collect();
        Self { colors, ornaments }
    }
}

impl DecorVisual {
    pub fn length_px(&self) -> f32 {
        self.points
            .windows(2)
            .map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y))
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AtmosphereVisual {
    Fog {
        height_px: f32,
        drift_px: f32,
        noise_scale: f32,
        density: f32,
        colors: [[u8; 4]; 2],
    },
    Tint {
        color_rgba: [u8; 4],
        blend: crate::world::TintBlendMode,
    },
    StormCloud(StormCloudVisual),
    Rainbow(RainbowArcVisual),
    WindStreaks(WindStreakVisual),
    CornerFrost(CornerFrostVisual),
    NightGlow {
        center: LocalPointPx,
        radius_px: f32,
        color_rgba: [u8; 4],
    },
    WaveArc(WaveArcVisual),
    FrostField(Arc<FrostFieldVisual>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StormCloudVisual {
    pub colors: [[u8; 4]; 3],
    pub lightning_rgba: [u8; 4],
    pub center: LocalPointPx,
    pub width_px: f32,
    pub height_px: f32,
    pub rain_intensity: f32,
    pub lightning_alpha: f32,
    pub phase: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RainbowArcVisual {
    pub colors: [[u8; 4]; 5],
    pub center: LocalPointPx,
    pub radius_px: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveArcVisual {
    pub rings: u8,
    pub origin: LocalPointPx,
    pub facing_right: bool,
    pub progress: f32,
    pub color_rgba: [u8; 4],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CornerFrostVisual {
    pub color_rgba: [u8; 4],
    pub corners: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindStreakVisual {
    pub color_rgba: [u8; 4],
    pub start: LocalPointPx,
    pub length: f32,
    pub angle_rad: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverSpriteVisual {
    pub sheet: SpriteSheetId,
    #[serde(skip)]
    pub atlas: Option<DecodedAtlas>,
}

impl PartialEq for CoverSpriteVisual {
    fn eq(&self, other: &Self) -> bool {
        self.sheet == other.sheet
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverVisual {
    pub medium_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<CoverSpriteVisual>,
    pub surface: SurfaceKey,
    pub origin_x: f32,
    pub baseline_y: f32,
    pub segment_px: f32,
    pub heights: Vec<f32>,
    pub render_style: SurfaceRenderStyle,
    pub wind_phase: f32,
    pub sway_amp: f32,
    pub primary_rgba: [u8; 4],
    pub highlight_rgba: [u8; 4],
    pub shadow_rgba: [u8; 4],
    pub base_rgba: [u8; 4],
}

#[derive(Debug, Clone)]
pub struct WornHeadVisual {
    pub atlas: Option<DecodedAtlas>,
    pub frame_w_px: u16,
    pub frame_h_px: u16,
    pub head_uv: [f32; 2],
    pub scale: f32,
    pub rot_rad: f32,
}

impl PartialEq for WornHeadVisual {
    fn eq(&self, other: &Self) -> bool {
        (
            self.frame_w_px,
            self.frame_h_px,
            self.head_uv,
            self.scale,
            self.rot_rad,
        ) == (
            other.frame_w_px,
            other.frame_h_px,
            other.head_uv,
            other.scale,
            other.rot_rad,
        ) && self.atlas.as_ref().map(|a| a.id) == other.atlas.as_ref().map(|a| a.id)
    }
}

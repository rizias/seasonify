use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrostDoodleStamp {
    pub kind: u8,
    pub center_px: [f32; 2],
    pub radius_px: f32,
    pub rotation_rad: f32,
    pub progress: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrostFieldVisual {
    pub cols: u16,
    pub rows: u16,
    pub opacity_scale: f32,
    pub color_rgba: [u8; 4],
    pub cells: FrostCells,
    #[serde(default)]
    pub clear_rect_px: Option<[f32; 4]>,
    #[serde(default)]
    pub clear_feather_px: f32,
    #[serde(default)]
    pub clear_corner_radius_px: f32,
    #[serde(default)]
    pub doodles: [FrostDoodleStamp; 4],
}

impl Default for FrostFieldVisual {
    fn default() -> Self {
        Self {
            cols: FROST_GRID_COLS as u16,
            rows: FROST_GRID_ROWS as u16,
            opacity_scale: 0.0,
            color_rgba: [215, 236, 255, 255],
            cells: FrostCells::default(),
            clear_rect_px: None,
            clear_feather_px: 0.0,
            clear_corner_radius_px: 0.0,
            doodles: [FrostDoodleStamp::default(); 4],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorFrame {
    pub target: MonitorInstanceId,
    pub topology_epoch: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: Dpi,
    pub theme: RenderThemeId,
    pub clear_surface: bool,
    #[serde(default)]
    pub cover: Vec<CoverVisual>,
    pub particles: Vec<ParticleVisual>,
    pub decor: Vec<DecorVisual>,
    #[serde(default)]
    pub entities: Vec<EntityVisual>,
    #[serde(default)]
    pub atmosphere: Vec<AtmosphereVisual>,
}

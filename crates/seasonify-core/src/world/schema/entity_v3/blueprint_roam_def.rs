use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintRoamDef {
    pub interval_sec: f32,
    pub duration_sec: f32,
    pub speed_dip_s: f32,
    pub radius_dip: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintDef {
    pub id: String,
    pub parts: Vec<BlueprintPartDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_drag_speed_dip_s: Option<f32>,
    #[serde(default)]
    pub roam: Option<BlueprintRoamDef>,
    #[serde(default = "default_true")]
    pub cascade: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodicEmission {
    pub initial_delay_sec: f32,
    pub interval_sec: f32,
}

impl PeriodicEmission {
    pub(crate) fn count_in_tick(&self, age_sec: f64, dt: f32) -> u32 {
        let count = |t: f64| {
            if t <= 0.0 || t < f64::from(self.initial_delay_sec) {
                0.0
            } else {
                1.0 + ((t - f64::from(self.initial_delay_sec)) / f64::from(self.interval_sec))
                    .floor()
            }
        };
        (count(age_sec) - count(age_sec - f64::from(dt))) as u32
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmitterDef {
    pub particle: String,
    #[serde(default)]
    pub periodic: Option<PeriodicEmission>,
    #[serde(default)]
    pub rate_per_sec: f32,
    #[serde(default)]
    pub burst: u8,
    #[serde(default, alias = "socket")]
    pub from_socket: Option<String>,
    #[serde(default, alias = "bone")]
    pub from_bone: Option<String>,
    #[serde(default)]
    pub when: TriggerPredicate,
}

const fn default_one_f32() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadAnchorDef {
    pub u: f32,
    pub v: f32,
    #[serde(default = "default_one_f32")]
    pub scale: f32,
    #[serde(default)]
    pub rot_deg: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadAnchorMap {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<HeadAnchorDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_row: BTreeMap<String, Option<HeadAnchorDef>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_cell: BTreeMap<String, Option<HeadAnchorDef>>,
}

impl HeadAnchorMap {
    pub fn resolve(&self, row: u16, col: u16) -> Option<HeadAnchorDef> {
        if !self.by_cell.is_empty() {
            let key = format!("{row},{col}");
            if let Some(val) = self.by_cell.get(&key) {
                return *val;
            }
        }
        if !self.by_row.is_empty() {
            let rkey = row.to_string();
            if let Some(val) = self.by_row.get(&rkey) {
                return *val;
            }
        }
        self.default
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum VisualAssetRef {
    ProceduralRig {
        rig_id: String,
        #[serde(default)]
        palette: BTreeMap<String, String>,
        #[serde(default)]
        palette_by_theme: ThemePaletteMap,
    },
    SpriteSheet {
        sheet_path: String,
        frame_w_px: u16,
        frame_h_px: u16,
        #[serde(default)]
        pivot_px: [f32; 2],
        #[serde(default)]
        pixel_art: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attachment_rig_id: Option<String>,
        #[serde(default)]
        attachment_offset_dip: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head_anchors: Option<HeadAnchorMap>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenomeRanges {
    #[serde(default = "default_size_jitter")]
    pub size_jitter: [f32; 2],
    #[serde(default = "default_tempo_range")]
    pub tempo_range: [f32; 2],
    #[serde(default = "default_appetite_range")]
    pub appetite_range: [f32; 2],
    #[serde(default = "default_boldness_range")]
    pub boldness_range: [f32; 2],
}

const fn default_size_jitter() -> [f32; 2] {
    [0.86, 1.16]
}

const fn default_tempo_range() -> [f32; 2] {
    [0.78, 1.26]
}

const fn default_appetite_range() -> [f32; 2] {
    [0.25, 1.0]
}

const fn default_boldness_range() -> [f32; 2] {
    [0.2, 1.0]
}

impl Default for GenomeRanges {
    fn default() -> Self {
        Self {
            size_jitter: default_size_jitter(),
            tempo_range: default_tempo_range(),
            appetite_range: default_appetite_range(),
            boldness_range: default_boldness_range(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityDefFlags {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub internal: bool,
    #[serde(default)]
    pub evictable: bool,
    #[serde(default)]
    pub persistent: bool,
}

const fn default_scale_range() -> [f32; 2] {
    [1.0, 1.0]
}

const fn default_size_dip() -> [f32; 2] {
    [32.0, 24.0]
}

const fn default_locomotion() -> LocomotionSpec {
    LocomotionSpec::Crawler {
        crawl_speed_dip_s: 36.0,
        can_burrow: false,
        initial_emerge_frac: None,
        allowed_surfaces: SurfaceAnchorRule::TaskbarGround,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityDef {
    pub id: String,
    #[serde(default)]
    pub pack_id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub gate: Option<String>,
    pub category: EntityCategory,
    pub names: BTreeMap<String, String>,
    #[serde(default)]
    pub region_labels: BTreeMap<String, String>,
    #[serde(default)]
    pub regions: Vec<String>,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_size_dip")]
    pub size_dip: [f32; 2],
    #[serde(default = "default_scale_range")]
    pub scale_range: [f32; 2],
    #[serde(default)]
    pub genome_ranges: GenomeRanges,
    #[serde(default)]
    pub z_layer: i8,
    #[serde(default)]
    pub flags: EntityDefFlags,
    #[serde(default)]
    pub spawn: SpawnRule,
    #[serde(default = "default_locomotion")]
    pub locomotion: LocomotionSpec,
    #[serde(default)]
    pub sockets: Vec<AnchorSocketDef>,
    #[serde(default)]
    pub behaviors: Vec<BehaviorRuleDef>,
    #[serde(default)]
    pub lifecycle: Option<LifecycleDef>,
    #[serde(default)]
    pub health: Option<HealthDef>,
    #[serde(default)]
    pub blueprint: Option<String>,
    #[serde(default)]
    pub emitters: Vec<EmitterDef>,
    pub visual: VisualAssetRef,
    #[serde(default)]
    pub anim_map: BTreeMap<AnimSlot, String>,
}

impl EntityDef {
    pub(crate) fn is_rooted_ground_cover(&self) -> bool {
        self.category == EntityCategory::Flora
            && self.tags.iter().any(|tag| tag == "surface:rooted")
    }

    pub(crate) fn in_catalog(&self) -> bool {
        !self.flags.internal
    }
}

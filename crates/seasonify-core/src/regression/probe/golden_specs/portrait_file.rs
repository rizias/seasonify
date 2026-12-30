use super::*;

pub(in crate::regression) const BUILTIN_PORTRAIT_SPECIES: [&str; 33] = [
    "insect.monarch-butterfly",
    "insect.summer-firefly",
    "insect.meadow-grasshopper",
    "critter.earthworm",
    "critter.meadow-frog",
    "critter.meadow-hare",
    "critter.mischief-goose",
    "pet.ginger-cat",
    "pet.corgi-dog",
    "flora.dandelion",
    "flora.berry-bush",
    "flora.sakura-tree",
    "flora.seasonal-tree",
    "flora.spruce-tree",
    "flora.swaying-grass",
    "holiday.cornice-lights",
    "vehicle.retro-tram",
    "vehicle.leaf-sweeper",
    "vehicle.garden-lawnmower",
    "vehicle.leaf-blower",
    "vehicle.winter-snowplow",
    "forest.woodpecker",
    "forest.pygmy-owl",
    "global.barn-swallow",
    "eurasia.bullfinch",
    "eurasia.titmouse",
    "eurasia.waxwing",
    "europe.robin",
    "global.sparrow",
    "jp.shima-enaga",
    "na.blue-jay",
    "na.cardinal",
    "prop.snowman",
];

pub(in crate::regression) const GOLDEN_THEMES: [(&str, RenderThemeId); 3] = [
    ("cozy", RenderThemeId::CompactCozy),
    ("fluent", RenderThemeId::NeutralFluent),
    ("pixelart", RenderThemeId::PixelArt),
];

pub(in crate::regression) const GOLDEN_SEASONS: [(&str, SeasonId); 4] = [
    ("winter", SeasonId::Winter),
    ("spring", SeasonId::Spring),
    ("summer", SeasonId::Summer),
    ("autumn", SeasonId::Autumn),
];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::regression) struct PortraitFileSpec {
    pub species_id: String,
    pub canvas_size_px: [u32; 2],
    pub dpi: u32,
    pub anchor_px: [f32; 2],
    pub scale: f32,
    pub facing_right: bool,
    pub phases: [PortraitPhaseParams; 4],
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::regression) struct PortraitPhaseParams {
    pub phase: u8,
    pub label: String,
    #[serde(default)]
    pub pose: Option<String>,
    #[serde(default)]
    pub anim_phase: f32,
    #[serde(default)]
    pub drum_phase: Option<f32>,
    #[serde(default)]
    pub wing_phase: Option<f32>,
    #[serde(default)]
    pub glow_phase: f32,
    #[serde(default)]
    pub leg_phase: f32,
    #[serde(default)]
    pub hop_phase: f32,
    #[serde(default)]
    pub walk_phase: f32,
    #[serde(default)]
    pub tail_phase: f32,
    #[serde(default, rename = "tailWag")]
    pub(super) _tail_wag: f32,
    #[serde(default)]
    pub wiggle_phase: f32,
    #[serde(default)]
    pub emerge_frac: f32,
    #[serde(default)]
    pub crouch: f32,
    #[serde(default, rename = "neckLow")]
    pub(super) _neck_low: f32,
    #[serde(default, rename = "tailWaggle")]
    pub(super) _tail_waggle: f32,
    #[serde(default)]
    pub honk_phase: f32,
    #[serde(default)]
    pub wheel_angle: Option<f32>,
    #[serde(default)]
    pub brush_angle: Option<f32>,
    #[serde(default)]
    pub beacon_phase: f32,
    #[serde(default)]
    pub blade_phase: f32,
    #[serde(default)]
    pub nozzle_phase: f32,
    #[serde(default = "unit_scale")]
    pub growth: f32,
    #[serde(default)]
    pub sway_rad: f32,
    #[serde(default)]
    pub sway_x_px: f32,
    #[serde(default)]
    pub sway_amp: f32,
    #[serde(default)]
    pub wind_phase: f32,
    #[serde(default)]
    pub wave_phase: f32,
    #[serde(default)]
    pub roll_angle: f32,
    #[serde(default)]
    pub stage: u8,
    #[serde(default)]
    pub berries: u8,
    #[serde(default)]
    pub stacked_balls: u8,
    #[serde(default)]
    pub airborne: bool,
    #[serde(default)]
    pub sleeping: bool,
    #[serde(default)]
    pub happy: bool,
    #[serde(default)]
    pub charging: bool,
    #[serde(default)]
    pub sheltered: bool,
    #[serde(default)]
    pub winter_coat: bool,
    #[serde(default)]
    pub snow_dusted: bool,
    #[serde(default)]
    pub left_arm: bool,
    #[serde(default)]
    pub right_arm: bool,
    #[serde(default)]
    pub carrot: bool,
    #[serde(default)]
    pub has_hat: bool,
}

const fn unit_scale() -> f32 {
    1.0
}

pub(in crate::regression) fn load_all_portrait_specs() -> Vec<PortraitFileSpec> {
    let mut specs = Vec::with_capacity(BUILTIN_PORTRAIT_SPECIES.len());
    for &id in &BUILTIN_PORTRAIT_SPECIES {
        specs.push(load_portrait_spec(id));
    }
    specs
}

pub(in crate::regression) fn load_portrait_spec(species_id: &str) -> PortraitFileSpec {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("regression")
        .join("portraits")
        .join(format!("{species_id}.json"));
    let raw = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => panic!("failed reading portrait JSON '{}': {err}", path.display()),
    };
    let spec: PortraitFileSpec = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(err) => panic!("failed parsing portrait JSON '{}': {err}", path.display()),
    };
    assert_eq!(spec.species_id, species_id, "portrait speciesId mismatch");
    assert_eq!(
        spec.canvas_size_px,
        [128, 128],
        "portrait '{species_id}' canvas must be 128x128"
    );
    for (idx, phase) in spec.phases.iter().enumerate() {
        assert_eq!(
            usize::from(phase.phase),
            idx,
            "portrait '{species_id}' phase index mismatch"
        );
        assert!(
            !phase.label.trim().is_empty(),
            "portrait '{species_id}' phase {idx} must have non-empty label"
        );
    }
    spec
}

pub(in crate::regression) fn build_portrait_frame(
    reg: &ContentRegistry,
    spec: &PortraitFileSpec,
    phase_idx: usize,
    theme: RenderThemeId,
) -> MonitorFrame {
    let phase = &spec.phases[phase_idx];
    let mut frame = empty_canvas_frame(
        spec.canvas_size_px[0],
        spec.canvas_size_px[1],
        spec.dpi,
        theme,
    );
    let pos = LocalPointPx {
        x: spec.anchor_px[0],
        y: spec.anchor_px[1],
    };
    if populate_special_portrait(reg, spec, phase, pos, &mut frame) {
        return frame;
    }
    let id = &spec.species_id;
    let ent = reg
        .get_entity(id)
        .unwrap_or_else(|| panic!("missing portrait entity {id}"));
    let visual = portrait_rig(reg, ent, phase, spec.scale, theme)
        .unwrap_or_else(|| panic!("missing portrait rig for {id}"));
    let sprite_scale = match ent.visual {
        crate::world::VisualAssetRef::SpriteSheet { .. } => ent.scale_range[0],
        crate::world::VisualAssetRef::ProceduralRig { .. } => 1.0,
    };
    let mut item = EntityVisual::preview(
        reg,
        id,
        pos,
        spec.scale * phase.growth * sprite_scale,
        visual,
    )
    .unwrap_or_else(|| panic!("missing compiled portrait {id}"));
    item.stage = phase.stage.max(u8::from(phase.snow_dusted));
    item.facing_right = spec.facing_right;
    item.z_layer = 10;
    frame.entities.push(item);
    frame
}

fn portrait_rig(
    registry: &ContentRegistry,
    entity: &EntityDef,
    phase: &PortraitPhaseParams,
    scale: f32,
    theme: RenderThemeId,
) -> Option<EntityVisualKind> {
    if let Some(name) = phase.pose.as_deref() {
        let slot = portrait_pose_slot(name);
        return registry.preview_rig_pose(
            entity,
            slot,
            phase.anim_phase / std::f32::consts::TAU,
            0,
            1.0,
            theme,
        );
    }
    if matches!(entity.locomotion, LocomotionSpec::Wheeled { .. }) {
        let travel = phase
            .wheel_angle
            .or_else(|| phase.brush_angle.map(|a| a / 1.8));
        let elapsed = phase.anim_phase / 11.0
            + phase.glow_phase
            + phase.blade_phase
            + phase.nozzle_phase
            + phase.beacon_phase;
        return registry.preview_wheeled_rig(entity, elapsed, travel, theme);
    }
    if matches!(entity.locomotion, LocomotionSpec::StaticAnchored { .. }) {
        return registry.preview_anchored_rig(
            entity,
            phase.stage.max(u8::from(phase.snow_dusted)),
            phase.berries,
            phase.sway_rad.sin() + phase.sway_x_px / scale,
            phase.anim_phase,
            theme,
        );
    }
    if matches!(entity.locomotion, LocomotionSpec::FreeFlyer { .. }) {
        let angle = phase.wing_phase.map_or(phase.glow_phase, |sec| sec * 8.0);
        return registry.preview_rig(entity, angle / std::f32::consts::TAU, theme);
    }
    if let Some(elapsed) = phase.drum_phase {
        let slot = if elapsed == 0.0 {
            AnimSlot::Climb
        } else {
            AnimSlot::Interact
        };
        let (_, clip) = registry.clip_by_name(entity.anim_map.get(&slot)?)?;
        let progress = elapsed / clip.duration_sec;
        return registry.preview_rig_pose(entity, slot, progress, 0, 1.0, theme);
    }
    if matches!(entity.locomotion, LocomotionSpec::Walker { .. }) {
        let (slot, progress) = walker_portrait_pose(phase);
        return registry.preview_rig_pose(entity, slot, progress, 0, 1.0, theme);
    }
    let cycle = (phase.leg_phase + phase.hop_phase) / std::f32::consts::TAU;
    let (slot, progress) = if matches!(entity.locomotion, LocomotionSpec::Crawler { .. }) {
        (
            AnimSlot::Move,
            (phase.wiggle_phase * 4.2 / std::f32::consts::TAU).rem_euclid(1.0),
        )
    } else if phase.airborne {
        (AnimSlot::Airborne, cycle)
    } else if phase.sheltered {
        (AnimSlot::Sleep, cycle)
    } else if phase.crouch > 0.0 {
        (AnimSlot::Crouch, phase.crouch)
    } else {
        (AnimSlot::Idle, cycle)
    };
    registry.preview_rig_pose(
        entity,
        slot,
        progress,
        u8::from(phase.winter_coat),
        phase.emerge_frac,
        theme,
    )
}

fn portrait_pose_slot(name: &str) -> AnimSlot {
    match name {
        "perched" => AnimSlot::Idle,
        "walking" => AnimSlot::Move,
        "flying" => AnimSlot::Airborne,
        "pecking" => AnimSlot::Interact,
        "digging" => AnimSlot::Burrow,
        "sleeping" => AnimSlot::Sleep,
        "chirping" => AnimSlot::React,
        other => panic!("unknown portrait pose '{other}'"),
    }
}

fn walker_portrait_pose(phase: &PortraitPhaseParams) -> (AnimSlot, f32) {
    if phase.sleeping {
        return (
            AnimSlot::Sleep,
            phase.tail_phase * 1.4 / std::f32::consts::TAU,
        );
    }
    let slot = if phase.honk_phase > 0.0 {
        AnimSlot::Interact
    } else if phase.charging || phase.happy {
        AnimSlot::React
    } else {
        AnimSlot::Move
    };
    (slot, phase.walk_phase / std::f32::consts::TAU)
}

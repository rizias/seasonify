use super::*;

impl EntityAppearance {
    pub(crate) fn new(def: &EntityDef) -> Self {
        let empty = SharedPalette::default();
        Self {
            catalog_id: def.id.as_str().into(),
            base: std::array::from_fn(|_| empty.clone()),
            stages: Vec::new(),
        }
    }

    pub(crate) fn rig_palettes(rig: &RigDef) -> ThemePalettes {
        let mut base = SharedPalette::default();
        apply_colors(&mut base, &rig.default_palette);
        let mut palettes = std::array::from_fn(|_| base.clone());
        apply_themes(&mut palettes, &rig.palette_by_theme);
        palettes
    }

    pub(crate) fn bind(&mut self, def: &EntityDef, rig: &ThemePalettes) {
        let VisualAssetRef::ProceduralRig {
            palette,
            palette_by_theme,
            ..
        } = &def.visual
        else {
            return;
        };
        self.base = with_overrides(rig, palette);
        apply_themes(&mut self.base, palette_by_theme);
        self.stages = def
            .lifecycle
            .iter()
            .flat_map(|lc| lc.stages.iter().enumerate())
            .filter(|(_, s)| !s.palette.is_empty())
            .map(|(i, stage)| (i as u8, with_overrides(&self.base, &stage.palette)))
            .collect();
    }

    pub(crate) fn resolve(&self, stage: u8, theme: RenderThemeId) -> &SharedPalette {
        let palettes = self
            .stages
            .iter()
            .find(|(i, _)| *i == stage)
            .map_or(&self.base, |(_, palettes)| palettes);
        &palettes[theme as usize]
    }
}

fn with_overrides(base: &ThemePalettes, layer: &BTreeMap<String, String>) -> ThemePalettes {
    let mut out = base.clone();
    if !layer.is_empty() {
        for i in 0..out.len() {
            if let Some(j) = (0..i).find(|&j| Arc::ptr_eq(&base[j], &base[i])) {
                out[i] = out[j].clone();
            } else {
                apply_colors(&mut out[i], layer);
            }
        }
    }
    out
}

fn apply_colors(out: &mut SharedPalette, layer: &BTreeMap<String, String>) {
    for (slot, hex) in layer {
        let color = crate::packs::hex_to_rgba(hex, 255);
        if out.get(slot) != Some(&color) {
            Arc::make_mut(out).insert(slot.clone(), color);
        }
    }
}

fn apply_themes(out: &mut ThemePalettes, themes: &ThemePaletteMap) {
    for (palette, keys) in out.iter_mut().zip(THEME_KEYS) {
        for &key in keys {
            if let Some(layer) = themes.get(key) {
                apply_colors(palette, layer);
            }
        }
    }
}

const THEME_KEYS: [&[&str]; 3] = [
    &["cozy", "compactCozy", "compact-cozy"],
    &["fluent", "neutralFluent", "neutral-fluent"],
    &["pixelArt", "pixel-art"],
];

pub fn resolve_stage_palette(
    rig: &RigDef,
    def: &EntityDef,
    stage: u8,
    theme: RenderThemeId,
) -> BTreeMap<String, String> {
    let VisualAssetRef::ProceduralRig {
        palette,
        palette_by_theme,
        ..
    } = &def.visual
    else {
        return rig.default_palette.clone();
    };
    let mut resolved = resolve_theme_palette(rig, palette, palette_by_theme, theme);
    if let Some(stage) = def
        .lifecycle
        .as_ref()
        .and_then(|lc| lc.stages.get(usize::from(stage)))
    {
        resolved.extend(stage.palette.clone());
    }
    resolved
}

pub fn resolve_theme_palette(
    rig: &RigDef,
    entity_palette: &BTreeMap<String, String>,
    entity_by_theme: &ThemePaletteMap,
    theme: RenderThemeId,
) -> BTreeMap<String, String> {
    let mut out = rig.default_palette.clone();
    for (base, by_theme) in [
        (None, &rig.palette_by_theme),
        (Some(entity_palette), entity_by_theme),
    ] {
        if let Some(layer) = base {
            out.extend(layer.clone());
        }
        for &key in THEME_KEYS[theme as usize] {
            if let Some(layer) = by_theme.get(key) {
                out.extend(layer.clone());
            }
        }
    }
    out
}

pub(crate) fn pose_buf_to_evaluated(pose: &PoseBuf, bone_count: usize) -> EvaluatedPose {
    evaluate_into(pose, bone_count, Vec::new())
}

pub(super) fn evaluate_into(
    pose: &PoseBuf,
    bone_count: usize,
    mut bones: Vec<EvaluatedBone>,
) -> EvaluatedPose {
    let mut sampled = pose.sampled;
    bones.clear();
    if bones.capacity() < sampled.count_ones() as usize {
        bones.reserve(crate::world::entity::MAX_RIG_BONES);
    }
    while sampled != 0 {
        let idx = sampled.trailing_zeros() as usize;
        if idx >= bone_count {
            break;
        }
        sampled &= sampled - 1;
        let b = &pose.bones[idx];
        if *b != CompactBonePose::IDENTITY || pose.bone_alpha[idx] != 255 {
            bones.push(EvaluatedBone {
                bone_index: idx as u8,
                offset: b.offset_dip,
                rotation_rad: b.rotation_deg.to_radians(),
                scale: b.scale(),
                alpha: f32::from(pose.bone_alpha[idx]) / 255.0,
            });
        }
    }
    EvaluatedPose {
        sprite_col: pose.sprite_col,
        sprite_row: pose.sprite_row,
        bones,
    }
}

pub(super) fn compute_sprite_pivot_pos(
    base_pos: LocalPointPx,
    frame_w_px: u16,
    frame_h_px: u16,
    pivot_px: [f32; 2],
    draw_scale: f32,
    facing_right: bool,
) -> LocalPointPx {
    if pivot_px[0].abs() < 1e-3 && pivot_px[1].abs() < 1e-3 {
        return base_pos;
    }
    let half_w = f32::from(frame_w_px) * 0.5;
    let full_h = f32::from(frame_h_px);
    let dx_px = pivot_px[0] - half_w;
    let dy_px = full_h - pivot_px[1];
    let signed_dx = if facing_right { -dx_px } else { dx_px };
    LocalPointPx {
        x: base_pos.x + signed_dx * draw_scale,
        y: base_pos.y + dy_px * draw_scale,
    }
}

#[cfg(test)]
pub(crate) fn fixture_entity(
    registry: &ContentRegistry,
    id: &str,
    pos: LocalPointPx,
    scale: f32,
    state: AssemblyPose,
    theme: RenderThemeId,
) -> EntityVisual {
    let Some(def) = registry.get_entity(id) else {
        panic!("missing fixture entity {id}")
    };
    let visual = if let Some((_, bp)) = def
        .blueprint
        .as_deref()
        .and_then(|b| registry.blueprint_by_name(b))
    {
        assembly_visual(registry, def, bp, state, theme, Vec::new())
    } else {
        registry.preview_rig(def, 0.0, theme).map(|mut visual| {
            if let EntityVisualKind::Rig { rig, pose, .. } = &mut visual {
                rotate_root_bones(pose, rig, state.rotation);
            }
            visual
        })
    }
    .unwrap_or_else(|| panic!("missing fixture rig {id}"));
    let mut entity = EntityVisual::preview(registry, id, pos, scale, visual)
        .unwrap_or_else(|| panic!("missing compiled fixture {id}"));
    entity.stage = state.stage;
    entity.rotation_rad = state.rotation;
    entity
}

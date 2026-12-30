use super::*;

pub(super) fn validate_pack_v3_on_disk(
    path: &Path,
    raw: &str,
    mut registry: ContentRegistry,
    base: &KnownContentIndex,
) -> Result<PackValidationReport, String> {
    let embedded = super::super::loader::embedded_source(raw);
    let (pack, format_tag) = if embedded {
        parse_and_validate_pack_v3(raw, base)?
    } else {
        parse_external_pack_json(raw, base)?
    };
    let pack_dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let (sprites, atlases_checked) = load_pack_sprites(&pack, pack_dir)?;

    let pack_id = pack.pack_id.clone();
    let version = pack.version.clone();
    let entities_count = pack.entities.len();
    let rigs_count = pack.rigs.len();
    let clips_count = pack.animations.len();

    if embedded {
        let link_base = (pack.kind != crate::world::PackKind::World).then_some(&registry);
        validate_pack_links(&pack, link_base, Some((&sprites, pack_dir)))?;
    } else {
        registry.register_cached_pack(&mut super::super::CachedPack { pack, sprites }, pack_dir)?;
    }
    let estimated_catalog_wire_bytes = registry.estimated_catalog_wire_bytes();
    Ok(PackValidationReport {
        format: format_tag,
        pack_id,
        version,
        entities_count,
        rigs_count,
        clips_count,
        atlases_checked,
        estimated_catalog_wire_bytes,
    })
}

pub(crate) fn load_pack_sprites(
    pack: &PackFileV3,
    pack_dir: &Path,
) -> Result<(SpriteAtlasStore, usize), String> {
    let mut atlases = SpriteAtlasStore::new();
    let mut checked = 0usize;
    for (idx, medium) in pack.surface_media.iter().enumerate() {
        if let Some(sheet) = &medium.sprite {
            atlases
                .load_png_from_pack_dir(pack_dir, sheet)
                .map_err(|e| format!("surfaceMedia[{idx}].sprite: {e}"))?;
            checked += 1;
        }
    }
    for (idx, def) in pack.particles.iter().enumerate() {
        if atlases
            .load_particle_sprite(pack_dir, &def.shape)
            .map_err(|e| format!("particles[{idx}].shape: {e}"))?
            .is_some()
        {
            checked += 1;
        }
    }

    for (i, decor) in pack.decor.iter().enumerate() {
        for (j, orn) in decor.strand.iter().flat_map(|s| &s.ornaments).enumerate() {
            if atlases
                .load_particle_sprite(pack_dir, &orn.shape)
                .map_err(|e| format!("decor[{i}].strand.ornaments[{j}].shape: {e}"))?
                .is_some()
            {
                checked += 1;
            }
        }
    }
    for (idx, ent) in pack.entities.iter().enumerate() {
        if let VisualAssetRef::SpriteSheet {
            sheet_path,
            frame_w_px,
            frame_h_px,
            ..
        } = &ent.visual
        {
            atlases
                .load_png_from_pack_dir_checked(pack_dir, sheet_path, *frame_w_px, *frame_h_px)
                .map_err(|e| format!("entities[{idx}].visual.sheetPath: {e}"))?;
            checked += 1;
        }
    }
    Ok((atlases, checked))
}

pub(super) fn verify_entity_clips(
    ent: &EntityDef,
    path: &str,
    grid: Option<(u32, u32)>,
    clip_map: &ClipIndex<'_>,
    rigs: &HashMap<&str, &RigDef>,
) -> Result<(), String> {
    let slots = ent
        .anim_map
        .iter()
        .map(|(slot, id)| (format!("animMap.{slot:?}"), id.as_str()));
    let stages = ent
        .lifecycle
        .iter()
        .flat_map(|lc| &lc.stages)
        .enumerate()
        .filter_map(|(i, stage)| {
            stage
                .clip
                .as_deref()
                .map(|id| (format!("lifecycle.stages[{i}].clip"), id))
        });
    let actions = ent.behaviors.iter().enumerate().flat_map(|(i, rule)| {
        action_clips(&rule.action)
            .map(move |(field, id)| (format!("behaviors[{i}].action.{field}"), id))
    });
    for (slot, clip_id) in slots.chain(stages).chain(actions) {
        let Some((_, clip)) = clip_map.get(clip_id) else {
            return Err(format!(
                "{path}.{slot}: unknown clip '{}'",
                preview(clip_id)
            ));
        };
        if let VisualAssetRef::ProceduralRig { rig_id, .. } = &ent.visual {
            if clip.bone_tracks.is_empty() {
                return Err(format!(
                    "{path}.{slot}: proceduralRig entity references sprite-only clip '{}'",
                    clip.id
                ));
            }
            if !rigs
                .get(rig_id.as_str())
                .is_some_and(|rig| rig.matches_clip(clip))
            {
                return Err(format!(
                    "{path}.{slot}: clip '{}' has no matching bone in rig '{rig_id}'",
                    clip.id
                ));
            }
            continue;
        }
        if clip.sprite_frames.is_empty() {
            return Err(format!(
                "{path}.{slot}: spriteSheet entity references bone-only clip '{}'",
                clip.id
            ));
        }
        let Some((max_cols, max_rows)) = grid else {
            continue;
        };
        for (f_idx, frame) in clip.sprite_frames.iter().enumerate() {
            if u32::from(frame.col) >= max_cols || u32::from(frame.row) >= max_rows {
                return Err(format!(
                    "{path}.{slot}.spriteFrames[{f_idx}]: frame ({}, {}) exceeds sprite sheet grid {}x{}",
                    frame.col, frame.row, max_cols, max_rows
                ));
            }
        }
    }
    Ok(())
}

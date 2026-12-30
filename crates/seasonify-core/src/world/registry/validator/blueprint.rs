use super::*;

pub(super) fn validate_blueprint_at(bp: &BlueprintDef, path: &str) -> Result<(), String> {
    check_ident(&bp.id, &format!("{path}.id"))?;
    if let Some(limit) = bp.max_drag_speed_dip_s {
        check_speed(limit, &format!("{path}.maxDragSpeedDipS"))?;
    }
    if let Some(roam) = &bp.roam {
        check_positive_duration(roam.interval_sec, &format!("{path}.roam.intervalSec"))?;
        check_positive_duration(roam.duration_sec, &format!("{path}.roam.durationSec"))?;
        if roam.duration_sec > roam.interval_sec {
            return Err(format!("{path}.roam.durationSec: exceeds intervalSec"));
        }
        check_speed(roam.speed_dip_s, &format!("{path}.roam.speedDipS"))?;
        check_positive_radius(roam.radius_dip, &format!("{path}.roam.radiusDip"))?;
    }
    if bp.parts.is_empty() || bp.parts.len() > MAX_BLUEPRINT_PARTS_V3 {
        return Err(format!(
            "{path}.parts: count {} must be in 1..={MAX_BLUEPRINT_PARTS_V3}",
            bp.parts.len()
        ));
    }
    let mut index_by_id = HashMap::with_capacity(bp.parts.len());
    for (idx, part) in bp.parts.iter().enumerate() {
        let ppath = format!("{path}.parts[{idx}]");
        check_ident(&part.id, &format!("{ppath}.id"))?;
        if index_by_id.insert(part.id.as_str(), idx).is_some() {
            return Err(format!(
                "{ppath}.id: duplicate blueprint part '{}'",
                part.id
            ));
        }
        check_speed(part.strength, &format!("{ppath}.strength"))?;
        check_unit_interval(
            part.velocity_inheritance,
            &format!("{ppath}.velocityInheritance"),
        )?;
        if let Some(limit) = part.slide_speed_limit_dip_s {
            check_speed(limit, &format!("{ppath}.slideSpeedLimitDipS"))?;
        }
        check_signed_radius(
            part.socket.offset_dip[0],
            &format!("{ppath}.socket.offsetDip[0]"),
        )?;
        check_signed_radius(
            part.socket.offset_dip[1],
            &format!("{ppath}.socket.offsetDip[1]"),
        )?;
        for (t_idx, tag) in part.accepts_tags.iter().enumerate() {
            check_tag_str(tag, &format!("{ppath}.acceptsTags[{t_idx}]"))?;
        }
    }
    for idx in 0..bp.parts.len() {
        verify_blueprint_part_chain(
            bp,
            &index_by_id,
            idx,
            &format!("{path}.parts[{idx}].parent"),
        )?;
    }
    Ok(())
}

fn verify_blueprint_part_chain(
    bp: &BlueprintDef,
    index_by_id: &HashMap<&str, usize>,
    start_idx: usize,
    path: &str,
) -> Result<(), String> {
    let mut cur = bp.parts[start_idx].parent.as_deref();
    let mut depth = 0usize;
    let mut visited = HashSet::new();
    visited.insert(start_idx);
    while let Some(pname) = cur {
        let Some(&pidx) = index_by_id.get(pname) else {
            return Err(format!("{path}: unknown parent part '{}'", preview(pname)));
        };
        if !visited.insert(pidx) {
            return Err(format!(
                "{path}: cycle detected in blueprint part hierarchy"
            ));
        }
        depth += 1;
        if depth > MAX_BLUEPRINT_DEPTH {
            return Err(format!(
                "{path}: nesting depth {depth} exceeds max {MAX_BLUEPRINT_DEPTH}"
            ));
        }
        cur = bp.parts[pidx].parent.as_deref();
    }
    Ok(())
}

pub(super) fn validate_pack_animations<'a>(
    pack: &'a PackFileV3,
    avail: &KnownContentIndex,
) -> Result<HashMap<&'a str, &'a AnimationClip>, String> {
    let mut local_clips = HashMap::with_capacity(pack.animations.len());
    for (idx, clip) in pack.animations.iter().enumerate() {
        let cpath = format!("animations[{idx}]");
        check_count(&format!("{cpath}.events"), clip.events.len(), MAX_EFFECTS)?;
        clip.validate_at(&cpath)?;
        for (e_idx, cue) in clip.events.iter().enumerate() {
            validate_effect_at(
                &cue.effect,
                &format!("{cpath}.events[{e_idx}].effect"),
                avail,
                None,
            )?;
        }
        local_clips.insert(clip.id.as_str(), clip);
    }
    Ok(local_clips)
}

pub(super) fn validate_entity_at(
    ent: &EntityDef,
    path: &str,
    avail: &KnownContentIndex,
    local_clips: &HashMap<&str, &AnimationClip>,
) -> Result<(), String> {
    check_ident(&ent.id, &format!("{path}.id"))?;
    check_count(
        &format!("{path}.behaviors"),
        ent.behaviors.len(),
        MAX_ENTITY_BEHAVIORS,
    )?;
    check_count(&format!("{path}.emitters"), ent.emitters.len(), 16)?;
    for (a_idx, alias) in ent.aliases.iter().enumerate() {
        check_ident(alias, &format!("{path}.aliases[{a_idx}]"))?;
    }
    check_opt_ref(
        ent.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    check_opt_ref(
        ent.blueprint.as_deref(),
        &avail.blueprints,
        &format!("{path}.blueprint"),
        "blueprint",
    )?;
    validate_names(&ent.names, &format!("{path}.names"))?;
    validate_translations(&ent.region_labels, &format!("{path}.regionLabels"), 96)?;
    if ent.regions.len() > 64 || ent.regions.iter().any(|r| !is_valid_region_code_or_star(r)) {
        return Err(format!("{path}.regions: invalid region list"));
    }
    if ent.seasons.len() > 4 {
        return Err(format!("{path}.seasons: exceeds 4 entries"));
    }
    validate_entity_geometry_and_sockets(ent, path)?;
    validate_spawn_positions(ent, path)?;
    validate_spawn_at(&ent.spawn, &format!("{path}.spawn"), avail)?;
    validate_locomotion_at(&ent.locomotion, &format!("{path}.locomotion"), avail)?;
    let is_sprite = validate_visual_at(&ent.visual, &format!("{path}.visual"), avail)?;
    validate_entity_lifecycle_and_health(ent, path, avail)?;
    validate_entity_behaviors_and_emitters(ent, path, is_sprite, avail, local_clips)
}

fn validate_entity_geometry_and_sockets(ent: &EntityDef, path: &str) -> Result<(), String> {
    for (idx, tag) in ent.tags.iter().enumerate() {
        check_tag_str(tag, &format!("{path}.tags[{idx}]"))?;
    }
    check_positive_radius(ent.size_dip[0], &format!("{path}.sizeDip[0]"))?;
    check_positive_radius(ent.size_dip[1], &format!("{path}.sizeDip[1]"))?;
    check_ordered_pair(ent.scale_range, 0.05, 16.0, &format!("{path}.scaleRange"))?;
    check_ordered_pair(
        ent.genome_ranges.size_jitter,
        0.1,
        8.0,
        &format!("{path}.genomeRanges.sizeJitter"),
    )?;
    check_ordered_pair(
        ent.genome_ranges.tempo_range,
        0.1,
        8.0,
        &format!("{path}.genomeRanges.tempoRange"),
    )?;
    check_ordered_pair(
        ent.genome_ranges.appetite_range,
        0.0,
        4.0,
        &format!("{path}.genomeRanges.appetiteRange"),
    )?;
    check_ordered_pair(
        ent.genome_ranges.boldness_range,
        0.0,
        4.0,
        &format!("{path}.genomeRanges.boldnessRange"),
    )?;
    validate_sockets_slice(&ent.sockets, &format!("{path}.sockets"))
}

fn validate_sockets_slice(sockets: &[AnchorSocketDef], path: &str) -> Result<(), String> {
    check_count(path, sockets.len(), MAX_ENTITY_SOCKETS)?;
    let mut seen = HashSet::new();
    for (idx, s) in sockets.iter().enumerate() {
        let spath = format!("{path}[{idx}]");
        check_ident(&s.id, &format!("{spath}.id"))?;
        if !seen.insert(s.id.as_str()) {
            return Err(format!("{spath}.id: duplicate socket '{}'", s.id));
        }
        check_signed_radius(s.offset_dip[0], &format!("{spath}.offsetDip[0]"))?;
        check_signed_radius(s.offset_dip[1], &format!("{spath}.offsetDip[1]"))?;
        if s.capacity == 0 || s.capacity > 64 {
            return Err(format!("{spath}.capacity: must be in 1..=64"));
        }
        for (t_idx, tag) in s.accepts_tags.iter().enumerate() {
            check_tag_str(tag, &format!("{spath}.acceptsTags[{t_idx}]"))?;
        }
    }
    Ok(())
}

fn validate_spawn_positions(ent: &EntityDef, path: &str) -> Result<(), String> {
    if let Some(layout) = ent.spawn.window_layout {
        check_radius(
            layout.min_visible_span_dip,
            &format!("{path}.spawn.windowLayout.minVisibleSpanDip"),
        )?;
        check_radius(
            layout.min_width_dip,
            &format!("{path}.spawn.windowLayout.minWidthDip"),
        )?;
        check_radius(
            layout.min_headroom_dip,
            &format!("{path}.spawn.windowLayout.minHeadroomDip"),
        )?;
        check_signed_radius(
            layout.offset_y_dip,
            &format!("{path}.spawn.windowLayout.offsetYDip"),
        )?;
    }
    check_radius(
        ent.spawn.min_spacing_dip,
        &format!("{path}.spawn.minSpacingDip"),
    )?;
    for (i, start) in ent.spawn.positions.iter().enumerate() {
        let path = format!("{path}.spawn.positions[{i}]");
        check_signed_radius(start.offset_x_dip, &format!("{path}.offsetXDip"))?;
        if let Some(name) = &start.initial_stage
            && !ent
                .lifecycle
                .as_ref()
                .is_some_and(|lc| lc.stages.iter().any(|st| st.id == *name))
        {
            return Err(format!(
                "{path}.initialStage: unknown stage '{}'",
                preview(name)
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_spawn_at(
    spawn: &SpawnRule,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_duration(spawn.respawn_delay_sec, &format!("{path}.respawnDelaySec"))?;
    if spawn.category_cap_divisor == 0 {
        return Err(format!("{path}.categoryCapDivisor must be positive"));
    }
    if spawn
        .max_per_monitor
        .is_some_and(|max| max < spawn.min_per_monitor)
    {
        return Err(format!("{path}.maxPerMonitor must be >= minPerMonitor"));
    }
    if spawn.min_per_monitor > spawn.count {
        return Err(format!("{path}.minPerMonitor exceeds count"));
    }
    if spawn
        .positions
        .iter()
        .any(|p| !(0.0..=1.0).contains(&p.x_fraction))
    {
        return Err(format!("{path}.positions: xFraction must be in [0, 1]"));
    }
    for (surf, &weight) in &spawn.surfaces {
        if !weight.is_finite() || weight < 0.0 {
            return Err(format!(
                "{path}.surfaces.{surf:?}: weight must be finite >= 0"
            ));
        }
    }
    validate_predicate_at(&spawn.when, &format!("{path}.when"), avail, None)?;
    if let Some(rare) = &spawn.rare {
        if !(0.1..=MAX_DURATION_SEC).contains(&rare.mean_interval_sec) {
            return Err(format!(
                "{path}.rare.meanIntervalSec must be finite in 0.1..={MAX_DURATION_SEC}"
            ));
        }
        check_positive_duration(rare.duration_sec, &format!("{path}.rare.durationSec"))?;
    }
    validate_spawn_transition(&spawn.enter, &format!("{path}.enter"), avail)?;
    validate_spawn_transition(&spawn.exit, &format!("{path}.exit"), avail)
}

fn validate_spawn_transition(
    tr: &SpawnTransition,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    if let SpawnTransition::FromCover {
        medium,
        min_depth_dip,
    } = tr
    {
        check_radius(*min_depth_dip, &format!("{path}.minDepthDip"))?;
        if medium.trim().is_empty() {
            return Err(format!("{path}.medium must not be empty"));
        }
        check_ref(
            medium,
            &avail.media,
            &format!("{path}.medium"),
            "surface medium",
        )?;
    }
    Ok(())
}

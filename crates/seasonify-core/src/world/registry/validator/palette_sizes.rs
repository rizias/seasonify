use super::*;

pub(super) fn validate_palette_sizes(pack: &PackFileV3) -> Result<(), String> {
    let mut total = 0;
    let mut count = |len: usize, limit: usize| {
        total += len;
        if len > limit {
            Err(format!("palette: exceeds {limit} entries"))
        } else if total > 4096 {
            Err("palette: exceeds 4096 entries per pack".to_owned())
        } else {
            Ok(())
        }
    };
    for rig in &pack.rigs {
        count(rig.default_palette.len(), 256)?;
        for map in rig.palette_by_theme.values() {
            count(map.len(), 256)?;
        }
    }
    for entity in &pack.entities {
        if let VisualAssetRef::ProceduralRig {
            palette,
            palette_by_theme,
            ..
        } = &entity.visual
        {
            count(palette.len(), 256)?;
            for map in palette_by_theme.values() {
                count(map.len(), 256)?;
            }
        }
        for stage in entity.lifecycle.iter().flat_map(|life| &life.stages) {
            count(stage.palette.len(), 256)?;
        }
    }
    validate_decor_limits(&pack.decor, &mut count)?;
    for med in &pack.surface_media {
        for map in med.palette_by_theme.values() {
            count(map.len(), 256)?;
        }
    }
    for particle in &pack.particles {
        count(particle.colors.len(), 256)?;
        for colors in particle.palette_by_theme.values() {
            count(colors.len(), 256)?;
        }
    }
    for layer in &pack.atmosphere {
        for colors in layer.palette_by_theme.values() {
            count(colors.len(), 256)?;
        }
        if let AtmosphereLayerSpec::FogBank { colors, .. }
        | AtmosphereLayerSpec::CloudBand { colors, .. }
        | AtmosphereLayerSpec::Rainbow { colors, .. } = &layer.spec
        {
            count(colors.len(), 256)?;
        }
    }
    Ok(())
}

fn validate_decor_limits(
    defs: &[DecorDef],
    count: &mut impl FnMut(usize, usize) -> Result<(), String>,
) -> Result<(), String> {
    for decor in defs {
        for map in decor.palette_by_theme.values() {
            count(map.len(), 64)?;
        }
        if let Some(hanger) = &decor.hanger {
            if hanger.profile.len() > 64 {
                return Err("hanger.profile: exceeds 64 entries".into());
            }
            count(hanger.colors.len(), 64)?;
        }
        if let Some(strand) = &decor.strand {
            if strand.ornaments.len() > 32 {
                return Err("strand.ornaments: exceeds 32 entries".into());
            }
            count(strand.rope.colors.len(), 64)?;
            for ornament in &strand.ornaments {
                count(ornament.colors.len(), 64)?;
            }
        }
    }
    Ok(())
}

pub(super) fn validate_tags_and_toggles(pack: &PackFileV3) -> Result<(), String> {
    if pack.tags.len() > MAX_TAG_BITS {
        return Err(format!(
            "tags: cannot declare more than {MAX_TAG_BITS} tags"
        ));
    }
    let mut seen_tags = HashSet::new();
    for (idx, tag) in pack.tags.iter().enumerate() {
        let path = format!("tags[{idx}].id");
        check_tag_str(&tag.id, &path)?;
        validate_translations(
            &tag.descriptions,
            &format!("tags[{idx}].descriptions"),
            1024,
        )?;
        if !seen_tags.insert(tag.id.as_str()) {
            return Err(format!("{path}: duplicate tag '{}'", tag.id));
        }
    }
    let mut seen_toggles = HashSet::new();
    for (idx, tog) in pack.toggles.iter().enumerate() {
        let path = format!("toggles[{idx}]");
        check_ident(&tog.id, &format!("{path}.id"))?;
        if !seen_toggles.insert(tog.id.as_str()) {
            return Err(format!("{path}.id: duplicate toggle '{}'", tog.id));
        }
        validate_names(&tog.names, &format!("{path}.names"))?;
    }
    Ok(())
}

pub(super) fn validate_unique_section_ids(pack: &PackFileV3) -> Result<(), String> {
    check_unique_ids(pack.rigs.iter().map(|x| x.id.as_str()), "rigs")?;
    check_unique_ids(pack.animations.iter().map(|x| x.id.as_str()), "animations")?;
    check_unique_ids(pack.particles.iter().map(|x| x.id.as_str()), "particles")?;
    check_unique_ids(
        pack.surface_media.iter().map(|x| x.id.as_str()),
        "surfaceMedia",
    )?;
    check_unique_ids(pack.decor.iter().map(|x| x.id.as_str()), "decor")?;
    check_unique_ids(pack.atmosphere.iter().map(|x| x.id.as_str()), "atmosphere")?;
    check_unique_ids(pack.blueprints.iter().map(|x| x.id.as_str()), "blueprints")?;
    check_unique_ids(pack.entities.iter().map(|x| x.id.as_str()), "entities")
}

fn check_unique_ids<'a, I: Iterator<Item = &'a str>>(iter: I, section: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for (idx, id) in iter.enumerate() {
        let path = format!("{section}[{idx}].id");
        check_ident(id, &path)?;
        if !seen.insert(id) {
            return Err(format!("{path}: duplicate id '{id}'"));
        }
    }
    Ok(())
}

pub(super) fn validate_world_layers(
    pack: &PackFileV3,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    for (idx, part) in pack.particles.iter().enumerate() {
        validate_particle_at(part, &format!("particles[{idx}]"), avail)?;
    }
    for (idx, med) in pack.surface_media.iter().enumerate() {
        validate_surface_medium_at(med, &format!("surfaceMedia[{idx}]"), avail)?;
    }
    for (idx, dec) in pack.decor.iter().enumerate() {
        validate_decor_at(dec, &format!("decor[{idx}]"), avail)?;
    }
    for (idx, atm) in pack.atmosphere.iter().enumerate() {
        validate_atmosphere_at(atm, &format!("atmosphere[{idx}]"), avail)?;
    }
    for (idx, wm) in pack.weather.iter().enumerate() {
        validate_weather_at(wm, &format!("weather[{idx}]"), avail)?;
    }
    Ok(())
}

fn validate_particle_at(
    part: &ParticleDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_opt_ref(
        part.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    validate_particle_shape(&part.shape, &format!("{path}.shape"), avail)?;
    check_ordered_pair(
        part.size_dip,
        0.1,
        MAX_RADIUS_DIP,
        &format!("{path}.sizeDip"),
    )?;
    check_ordered_pair(part.alpha, 0.0, 1.0, &format!("{path}.alpha"))?;
    check_signed_speed(part.gravity_dip_s2, &format!("{path}.gravityDipS2"))?;
    check_speed(part.drag, &format!("{path}.drag"))?;
    validate_particle_velocity(part.velocity_x_dip_s, &format!("{path}.velocityXDipS"))?;
    validate_particle_velocity(part.velocity_y_dip_s, &format!("{path}.velocityYDipS"))?;
    check_finite(part.wind_factor, &format!("{path}.windFactor"))?;
    check_finite(part.spin_deg_s[0], &format!("{path}.spinDegS[0]"))?;
    check_finite(part.spin_deg_s[1], &format!("{path}.spinDegS[1]"))?;
    check_finite(part.flutter, &format!("{path}.flutter"))?;
    check_ordered_pair(
        part.lifetime_sec,
        0.01,
        MAX_DURATION_SEC,
        &format!("{path}.lifetimeSec"),
    )?;
    check_duration(part.fade_out_sec, &format!("{path}.fadeOutSec"))?;
    for (idx, hex) in part.colors.iter().enumerate() {
        check_hex_color(hex, &format!("{path}.colors[{idx}]"))?;
    }
    for (theme, palette) in &part.palette_by_theme {
        for (idx, hex) in palette.iter().enumerate() {
            check_hex_color(
                hex,
                &format!("{path}.paletteByTheme.{}[{idx}]", preview(theme)),
            )?;
        }
    }
    if let Some(land) = &part.on_land {
        check_radius(land.deposit_dip, &format!("{path}.onLand.depositDip"))?;
        check_opt_ref(
            land.deposit_medium.as_deref(),
            &avail.media,
            &format!("{path}.onLand.depositMedium"),
            "surface medium",
        )?;
        check_opt_ref(
            land.splash.as_deref(),
            &avail.particles,
            &format!("{path}.onLand.splash"),
            "particle",
        )?;
    }
    Ok(())
}

pub(super) fn validate_particle_velocity(pair: [f32; 2], path: &str) -> Result<(), String> {
    check_ordered_pair(pair, -MAX_SPEED_DIP_S, MAX_SPEED_DIP_S, path)
}

pub(super) fn validate_particle_shape(
    shape: &ParticleShapeSpec,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    match shape {
        ParticleShapeSpec::Rig { rig_id } => {
            check_ref(rig_id, &avail.rigs, &format!("{path}.rigId"), "rig")
        }
        ParticleShapeSpec::Sprite { sheet, .. } => validate_relative_sheet_path(sheet)
            .map(|_| ())
            .map_err(|e| format!("{path}.sheet: {e}")),
        _ => Ok(()),
    }
}

fn validate_surface_medium_at(
    med: &SurfaceMediumDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_opt_ref(
        med.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    if med.seasons.len() > 4 {
        return Err(format!("{path}.seasons: exceeds 4 seasons"));
    }
    check_positive_radius(med.max_height_dip, &format!("{path}.maxHeightDip"))?;
    check_radius(med.initial_height_dip, &format!("{path}.initialHeightDip"))?;
    check_speed(med.growth_rate_dip_s, &format!("{path}.growthRateDipS"))?;
    check_finite(med.sway_wind_factor, &format!("{path}.swayWindFactor"))?;
    check_speed(med.decay_rate_dip_s, &format!("{path}.decayRateDipS"))?;
    check_speed(med.melt_rate_dip_s, &format!("{path}.meltRateDipS"))?;
    if let Some(temp) = med.melt_below_temp_c {
        check_finite(temp, &format!("{path}.meltBelowTempC"))?;
    }
    check_hex_color(&med.primary_color, &format!("{path}.primaryColor"))?;
    check_hex_color(&med.highlight_color, &format!("{path}.highlightColor"))?;
    check_hex_color(&med.shadow_color, &format!("{path}.shadowColor"))?;
    for (theme, palette) in &med.palette_by_theme {
        for (slot, value) in palette {
            if crate::render::pack_color(value).is_none() {
                return Err(format!(
                    "{path}.paletteByTheme.{}.{}: expected #RRGGBB or #RRGGBBAA",
                    preview(theme),
                    preview(slot)
                ));
            }
        }
    }
    if let Some(sp) = &med.sprite {
        validate_relative_sheet_path(sp).map_err(|e| format!("{path}.sprite: {e}"))?;
    }
    if let Some(cb) = &med.on_cursor_brush {
        check_finite(cb.strength, &format!("{path}.onCursorBrush.strength"))?;
        check_opt_ref(
            cb.emit_particle.as_deref(),
            &avail.particles,
            &format!("{path}.onCursorBrush.emitParticle"),
            "particle",
        )?;
    }
    if let Some(wd) = &med.on_window_drag {
        check_radius(
            wd.min_depth_dip,
            &format!("{path}.onWindowDrag.minDepthDip"),
        )?;
        check_opt_ref(
            wd.shed_as_particle.as_deref(),
            &avail.particles,
            &format!("{path}.onWindowDrag.shedAsParticle"),
            "particle",
        )?;
        check_opt_ref(
            wd.shed_as_entity.as_deref(),
            &avail.ballistic,
            &format!("{path}.onWindowDrag.shedAsEntity"),
            "ballistic entity",
        )?;
    }
    Ok(())
}

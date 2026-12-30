use super::*;

pub(super) fn validate_decor_at(
    dec: &DecorDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_opt_ref(
        dec.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    for (theme, palette) in &dec.palette_by_theme {
        for (slot, value) in palette {
            validate_decor_color(
                value,
                &format!("{path}.paletteByTheme.{}.{}", preview(theme), preview(slot)),
            )?;
        }
    }
    if let Some(sway) = &dec.sway_physics {
        check_speed(sway.spring, &format!("{path}.swayPhysics.spring"))?;
        check_speed(sway.damping, &format!("{path}.swayPhysics.damping"))?;
        check_speed(
            sway.cursor_factor,
            &format!("{path}.swayPhysics.cursorFactor"),
        )?;
        check_speed(
            sway.window_factor,
            &format!("{path}.swayPhysics.windowFactor"),
        )?;
        check_positive_radius(sway.max_sway_dip, &format!("{path}.swayPhysics.maxSwayDip"))?;
    }
    if let Some(thaw) = &dec.on_thaw {
        check_positive_duration(thaw.interval_sec, &format!("{path}.onThaw.intervalSec"))?;
        check_ref(
            &thaw.emit_particle,
            &avail.particles,
            &format!("{path}.onThaw.emitParticle"),
            "particle",
        )?;
        check_opt_ref(
            thaw.gate.as_deref(),
            &avail.toggles,
            &format!("{path}.onThaw.gate"),
            "toggle",
        )?;
    }
    match dec.kind {
        DecorKind::Strand => {
            let Some(st) = &dec.strand else {
                return Err(format!("{path}.strand: required when kind is 'strand'"));
            };
            validate_strand_decor(st, &format!("{path}.strand"), avail)?;
        }
        DecorKind::Hanger => {
            let Some(hg) = &dec.hanger else {
                return Err(format!("{path}.hanger: required when kind is 'hanger'"));
            };
            validate_hanger_decor(hg, &format!("{path}.hanger"), avail)?;
        }
    }
    if let Some(cut) = &dec.cut {
        check_speed(
            cut.min_cursor_speed_dip_s,
            &format!("{path}.cut.minCursorSpeedDipS"),
        )?;
        check_opt_ref(
            cut.piece.as_deref(),
            &avail.ballistic,
            &format!("{path}.cut.piece"),
            "ballistic entity",
        )?;
        check_opt_ref(
            cut.emit_particle.as_deref(),
            &avail.particles,
            &format!("{path}.onCut.emitParticle"),
            "particle",
        )?;
    }
    Ok(())
}

fn validate_decor_color(value: &str, path: &str) -> Result<(), String> {
    if crate::render::pack_color(value).is_none() {
        return Err(format!("{path}: expected #RRGGBB or #RRGGBBAA"));
    }
    Ok(())
}

fn validate_strand_decor(
    st: &crate::world::types::StrandDecorSpec,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_positive_radius(st.segment_dip, &format!("{path}.segmentDip"))?;
    if let Some(span) = st.span_dip {
        check_positive_radius(span, &format!("{path}.spanDip"))?;
    }
    if let Some(sag) = st.sag_dip {
        check_radius(sag, &format!("{path}.sagDip"))?;
    }
    check_unit_interval(st.glow, &format!("{path}.glow"))?;
    check_speed(st.twinkle_hz, &format!("{path}.twinkleHz"))?;
    check_unit_interval(st.sag_fraction, &format!("{path}.sagFraction"))?;
    check_unit_interval(st.stiffness, &format!("{path}.stiffness"))?;
    check_finite(st.wind_factor, &format!("{path}.windFactor"))?;
    check_positive_radius(st.rope.width_dip, &format!("{path}.rope.widthDip"))?;
    for (idx, hex) in st.rope.colors.iter().enumerate() {
        validate_decor_color(hex, &format!("{path}.rope.colors[{idx}]"))?;
    }
    for (idx, orn) in st.ornaments.iter().enumerate() {
        let opath = format!("{path}.ornaments[{idx}]");
        check_ordered_pair(
            [orn.every_dip; 2],
            6.0,
            MAX_RADIUS_DIP,
            &format!("{opath}.everyDip"),
        )?;
        check_positive_radius(orn.radius_dip, &format!("{opath}.radiusDip"))?;
        for (idx, color) in orn.colors.iter().enumerate() {
            validate_decor_color(color, &format!("{opath}.colors[{idx}]"))?;
        }
        validate_particle_shape(&orn.shape, &format!("{opath}.shape"), avail)?;
        if let Some(em) = &orn.emitter {
            if !(0.0..=60.0).contains(&em.rate_per_sec) {
                return Err(format!("{opath}.emitter.ratePerSec: must be in 0..=60"));
            }
            check_ref(
                &em.particle,
                &avail.particles,
                &format!("{opath}.emitter.particle"),
                "particle",
            )?;
        }
    }
    Ok(())
}

fn validate_hanger_decor(
    hg: &crate::world::types::HangerDecorSpec,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_ordered_pair(
        [hg.spacing_dip; 2],
        6.0,
        MAX_RADIUS_DIP,
        &format!("{path}.spacingDip"),
    )?;
    check_radius(hg.min_width_dip, &format!("{path}.minWidthDip"))?;
    if let Some(len) = hg.initial_length_dip {
        check_radius(len, &format!("{path}.initialLengthDip"))?;
    }
    for (idx, item) in hg.profile.iter().enumerate() {
        let p = format!("{path}.profile[{idx}]");
        check_radius(
            item.offset_from_right_dip,
            &format!("{p}.offsetFromRightDip"),
        )?;
        check_positive_radius(item.length_dip, &format!("{p}.lengthDip"))?;
        check_positive_radius(item.width_dip, &format!("{p}.widthDip"))?;
    }
    for (idx, hex) in hg.colors.iter().enumerate() {
        validate_decor_color(hex, &format!("{path}.colors[{idx}]"))?;
    }
    if let Some(gr) = &hg.growth {
        check_speed(gr.rate_dip_s, &format!("{path}.growth.rateDipS"))?;
        check_positive_radius(gr.max_len_dip, &format!("{path}.growth.maxLenDip"))?;
    }
    if let Some(dr) = &hg.drip {
        check_speed(dr.rate_per_sec, &format!("{path}.drip.ratePerSec"))?;
        check_ref(
            &dr.particle,
            &avail.particles,
            &format!("{path}.drip.particle"),
            "particle",
        )?;
    }
    Ok(())
}

fn check_atmosphere_colors(colors: &[String], path: &str) -> Result<(), String> {
    if colors.is_empty() {
        return Err(format!("{path}: expected a nonempty palette"));
    }
    for (i, color) in colors.iter().enumerate() {
        check_hex_color(color, &format!("{path}[{i}]"))?;
    }
    Ok(())
}

pub(super) fn validate_atmosphere_at(
    atm: &AtmosphereLayerDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_opt_ref(
        atm.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    check_unit_interval(atm.opacity, &format!("{path}.opacity"))?;
    for (theme, colors) in &atm.palette_by_theme {
        check_atmosphere_colors(colors, &format!("{path}.paletteByTheme.{}", preview(theme)))?;
    }
    match &atm.spec {
        AtmosphereLayerSpec::FogBank {
            density,
            colors,
            height_fraction,
            drift_dip_s,
            noise_scale,
        } => {
            check_unit_interval(*density, &format!("{path}.density"))?;
            check_unit_interval(*height_fraction, &format!("{path}.heightFraction"))?;
            check_signed_speed(*drift_dip_s, &format!("{path}.driftDipS"))?;
            check_finite(*noise_scale, &format!("{path}.noiseScale"))?;
            check_atmosphere_colors(colors, &format!("{path}.colors"))?;
        }
        AtmosphereLayerSpec::Tint {
            color_hex, alpha, ..
        } => {
            check_hex_color(color_hex, &format!("{path}.colorHex"))?;
            check_unit_interval(*alpha, &format!("{path}.alpha"))?;
        }
        AtmosphereLayerSpec::CloudBand { .. } => {
            validate_cloud_band_at(&atm.spec, path, avail)?;
        }
        AtmosphereLayerSpec::Rainbow {
            duration_sec,
            colors,
        } => {
            for (idx, c) in colors.iter().enumerate() {
                check_hex_color(c, &format!("{path}.colors[{idx}]"))?;
            }
            check_positive_duration(*duration_sec, &format!("{path}.durationSec"))?;
        }
        AtmosphereLayerSpec::WaveArc { duration_sec } => {
            check_positive_duration(*duration_sec, &format!("{path}.durationSec"))?;
        }
        AtmosphereLayerSpec::WindStreaks { density, color_hex } => {
            check_unit_interval(*density, &format!("{path}.density"))?;
            check_hex_color(color_hex, &format!("{path}.colorHex"))?;
        }
        AtmosphereLayerSpec::CornerFrost {
            growth_rate,
            color_hex,
        } => {
            check_speed(*growth_rate, &format!("{path}.growthRate"))?;
            check_hex_color(color_hex, &format!("{path}.colorHex"))?;
        }
        AtmosphereLayerSpec::Glow {
            color_hex,
            radius_dip,
        } => {
            check_hex_color(color_hex, &format!("{path}.colorHex"))?;
            check_positive_radius(*radius_dip, &format!("{path}.radiusDip"))?;
        }
    }
    Ok(())
}

fn validate_cloud_band_at(
    spec: &AtmosphereLayerSpec,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    let AtmosphereLayerSpec::CloudBand {
        coverage,
        colors,
        lightning,
        speed,
        height_dip,
        rain_intensity,
    } = spec
    else {
        return Ok(());
    };
    check_speed(*speed, &format!("{path}.speed"))?;
    check_positive_radius(*height_dip, &format!("{path}.heightDip"))?;
    check_unit_interval(*rain_intensity, &format!("{path}.rainIntensity"))?;
    check_unit_interval(*coverage, &format!("{path}.coverage"))?;
    check_atmosphere_colors(colors, &format!("{path}.colors"))?;
    if let Some(lt) = lightning {
        check_opt_ref(
            lt.gate.as_deref(),
            &avail.toggles,
            &format!("{path}.lightning.gate"),
            "toggle",
        )?;
        check_positive_duration(
            lt.mean_interval_sec,
            &format!("{path}.lightning.meanIntervalSec"),
        )?;
        check_unit_interval(lt.max_alpha, &format!("{path}.lightning.maxAlpha"))?;
        check_hex_color(&lt.color_hex, &format!("{path}.lightning.colorHex"))?;
    }
    Ok(())
}

pub(super) fn validate_weather_at(
    wm: &WeatherMappingDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    check_count(&format!("{path}.atmosphere"), wm.atmosphere.len(), 64)?;
    check_opt_ref(
        wm.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    for (idx, pr) in wm.precipitation.iter().enumerate() {
        let ppath = format!("{path}.precipitation[{idx}]");
        if let Some(density) = pr.density_per_kpx {
            check_speed(density, &format!("{ppath}.densityPerKpx"))?;
        }
        if let Some(pair) = pr.velocity_x_dip_s {
            validate_particle_velocity(pair, &format!("{ppath}.velocityXDipS"))?;
        }
        if let Some(pair) = pr.velocity_y_dip_s {
            validate_particle_velocity(pair, &format!("{ppath}.velocityYDipS"))?;
        }
        check_opt_ref(
            pr.gate.as_deref(),
            &avail.toggles,
            &format!("{ppath}.gate"),
            "toggle",
        )?;
        check_speed(
            pr.rate_per_sec_per_kpx,
            &format!("{ppath}.ratePerSecPerKpx"),
        )?;
        check_ref(
            &pr.particle,
            &avail.particles,
            &format!("{ppath}.particle"),
            "particle",
        )?;
    }
    for (idx, atmo_id) in wm.atmosphere.iter().enumerate() {
        check_ref(
            atmo_id,
            &avail.atmosphere,
            &format!("{path}.atmosphere[{idx}]"),
            "atmosphere layer",
        )?;
    }
    Ok(())
}

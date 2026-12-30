use super::*;

pub(super) fn validate_locomotion_at(
    loco: &LocomotionSpec,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    match loco {
        LocomotionSpec::StaticAnchored {
            sway_stiffness,
            sway_damping,
            ..
        } => {
            check_finite(*sway_stiffness, &format!("{path}.swayStiffness"))?;
            check_finite(*sway_damping, &format!("{path}.swayDamping"))
        }
        LocomotionSpec::Walker {
            walk_speed_dip_s,
            run_speed_dip_s,
            max_jump_gap_dip,
            ..
        } => {
            check_speed(*walk_speed_dip_s, &format!("{path}.walkSpeedDipS"))?;
            check_speed(*run_speed_dip_s, &format!("{path}.runSpeedDipS"))?;
            check_radius(*max_jump_gap_dip, &format!("{path}.maxJumpGapDip"))
        }
        LocomotionSpec::Hopper {
            hop_distance_dip,
            hop_height_dip,
            rest_interval_sec,
            gravity_dip_s2,
            crouch_sec,
            initial_rest_sec,
            ..
        } => {
            if let Some(range) = initial_rest_sec {
                check_ordered_pair(
                    *range,
                    0.0,
                    MAX_DURATION_SEC,
                    &format!("{path}.initialRestSec"),
                )?;
            }
            check_duration(*crouch_sec, &format!("{path}.crouchSec"))?;
            check_radius(*hop_distance_dip, &format!("{path}.hopDistanceDip"))?;
            check_radius(*hop_height_dip, &format!("{path}.hopHeightDip"))?;
            check_ordered_pair(
                *rest_interval_sec,
                0.0,
                MAX_DURATION_SEC,
                &format!("{path}.restIntervalSec"),
            )?;
            check_speed(*gravity_dip_s2, &format!("{path}.gravityDipS2"))
        }
        LocomotionSpec::Crawler {
            crawl_speed_dip_s,
            initial_emerge_frac,
            ..
        } => {
            if let Some(frac) = initial_emerge_frac {
                check_unit_interval(*frac, &format!("{path}.initialEmergeFrac"))?;
            }
            check_speed(*crawl_speed_dip_s, &format!("{path}.crawlSpeedDipS"))
        }
        LocomotionSpec::Percher {
            hop_speed_dip_s,
            flight_speed_dip_s,
            affected_by_wind,
            ..
        } => {
            check_speed(*hop_speed_dip_s, &format!("{path}.hopSpeedDipS"))?;
            check_speed(*flight_speed_dip_s, &format!("{path}.flightSpeedDipS"))?;
            check_finite(*affected_by_wind, &format!("{path}.affectedByWind"))
        }
        _ => validate_locomotion_extended(loco, path, avail),
    }
}

fn validate_locomotion_extended(
    loco: &LocomotionSpec,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    match loco {
        LocomotionSpec::FreeFlyer {
            max_speed_dip_s,
            cruise_speed_dip_s,
            turn_rate_deg_s,
            altitude_band_dip,
            wander,
            ..
        } => {
            check_speed(*max_speed_dip_s, &format!("{path}.maxSpeedDipS"))?;
            if let Some(cruise) = cruise_speed_dip_s {
                check_ordered_pair(
                    [*cruise, *max_speed_dip_s],
                    0.0,
                    *max_speed_dip_s,
                    &format!("{path}.cruiseSpeedDipS"),
                )?;
            }
            check_finite(*turn_rate_deg_s, &format!("{path}.turnRateDegS"))?;
            check_ordered_pair(
                *altitude_band_dip,
                -MAX_RADIUS_DIP,
                MAX_RADIUS_DIP,
                &format!("{path}.altitudeBandDip"),
            )?;
            check_finite(*wander, &format!("{path}.wander"))
        }
        LocomotionSpec::Wheeled {
            cruise_speed_dip_s,
            accel_dip_s2,
            wheel_radius_dip,
            ..
        } => {
            check_speed(*cruise_speed_dip_s, &format!("{path}.cruiseSpeedDipS"))?;
            check_speed(*accel_dip_s2, &format!("{path}.accelDipS2"))?;
            check_radius(*wheel_radius_dip, &format!("{path}.wheelRadiusDip"))
        }
        LocomotionSpec::Ballistic {
            gravity_dip_s2,
            drag,
            bounce,
            spin,
            ..
        } => {
            check_speed(*gravity_dip_s2, &format!("{path}.gravityDipS2"))?;
            check_finite(*drag, &format!("{path}.drag"))?;
            check_unit_interval(*bounce, &format!("{path}.bounce"))?;
            check_finite(*spin, &format!("{path}.spin"))
        }
        LocomotionSpec::Projectile {
            speed_dip_s,
            gravity_dip_s2,
            homing,
            max_range_dip,
            max_lifetime_sec,
            on_contact,
        } => {
            check_speed(*speed_dip_s, &format!("{path}.speedDipS"))?;
            check_signed_speed(*gravity_dip_s2, &format!("{path}.gravityDipS2"))?;
            check_unit_interval(*homing, &format!("{path}.homing"))?;
            check_positive_radius(*max_range_dip, &format!("{path}.maxRangeDip"))?;
            if let Some(ttl) = max_lifetime_sec {
                check_positive_duration(*ttl, &format!("{path}.maxLifetimeSec"))?;
            }
            for (idx, tag) in on_contact.target_tags.iter().enumerate() {
                check_tag_str(tag, &format!("{path}.onContact.targetTags[{idx}]"))?;
            }
            validate_effects(
                &on_contact.effects,
                &format!("{path}.onContact.effects"),
                avail,
                None,
            )
        }
        _ => Ok(()),
    }
}

pub(super) fn validate_visual_at(
    vis: &VisualAssetRef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<bool, String> {
    match vis {
        VisualAssetRef::ProceduralRig {
            rig_id,
            palette,
            palette_by_theme,
        } => {
            check_ref(rig_id, &avail.rigs, &format!("{path}.rigId"), "rig")?;
            crate::world::schema::rig_v3::validate_palette_map(
                palette,
                &format!("{path}.palette"),
            )?;
            for (theme_name, pal) in palette_by_theme {
                crate::world::schema::rig_v3::validate_palette_map(
                    pal,
                    &format!("{path}.paletteByTheme.{}", preview(theme_name)),
                )?;
            }
            Ok(false)
        }
        VisualAssetRef::SpriteSheet {
            sheet_path,
            frame_w_px,
            frame_h_px,
            pivot_px,
            attachment_rig_id,
            attachment_offset_dip,
            ..
        } => {
            validate_relative_sheet_path(sheet_path)
                .map_err(|e| format!("{path}.sheetPath: {e}"))?;
            if *frame_w_px == 0
                || u32::from(*frame_w_px) > MAX_ATLAS_DIM_PX
                || *frame_h_px == 0
                || u32::from(*frame_h_px) > MAX_ATLAS_DIM_PX
            {
                return Err(format!(
                    "{path}.frameWPx: sprite frame dimensions must be in 1..={MAX_ATLAS_DIM_PX}"
                ));
            }
            check_finite(pivot_px[0], &format!("{path}.pivotPx[0]"))?;
            check_finite(pivot_px[1], &format!("{path}.pivotPx[1]"))?;
            if let Some(rig_id) = attachment_rig_id
                && !avail.rigs.contains(rig_id.as_str())
            {
                return Err(format!("{path}.attachmentRigId: unknown rig '{rig_id}'"));
            }
            check_finite(
                attachment_offset_dip[0],
                &format!("{path}.attachmentOffsetDip[0]"),
            )?;
            check_finite(
                attachment_offset_dip[1],
                &format!("{path}.attachmentOffsetDip[1]"),
            )?;
            Ok(true)
        }
    }
}

pub(super) fn validate_entity_lifecycle_and_health(
    ent: &EntityDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    let stage_ids: Option<HashSet<&str>> = ent
        .lifecycle
        .as_ref()
        .map(|lc| lc.stages.iter().map(|s| s.id.as_str()).collect());
    if let Some(lc) = &ent.lifecycle {
        validate_lifecycle_at(
            lc,
            ent,
            &format!("{path}.lifecycle"),
            avail,
            stage_ids.as_ref(),
        )?;
    }
    if let Some(hp) = &ent.health {
        validate_health_at(hp, &format!("{path}.health"), avail, stage_ids.as_ref())?;
    }
    Ok(())
}

fn validate_lifecycle_header(
    lc: &LifecycleDef,
    path: &str,
    avail: &KnownContentIndex,
) -> Result<(), String> {
    if lc.stages.is_empty() || lc.stages.len() > 32 {
        return Err(format!("{path}.stages: must contain 1..=32 stages"));
    }
    if let Some(growth) = &lc.growth {
        check_ordered_pair(
            [growth.initial_scale; 2],
            0.0,
            1.0,
            &format!("{path}.growth.initialScale"),
        )?;
        check_radius(growth.scale_per_sec, &format!("{path}.growth.scalePerSec"))?;
    }
    if let Some(clock) = &lc.stage_rate_in_medium {
        if let crate::world::StageRateInput::Cover(name) = &clock.medium {
            check_ref(
                name,
                &avail.media,
                &format!("{path}.stageRateInMedium.medium"),
                "surface medium",
            )?;
        }
        check_radius(
            clock.min_depth_dip,
            &format!("{path}.stageRateInMedium.minDepthDip"),
        )?;
        check_ordered_pair(
            [clock.rate, clock.rate],
            0.01,
            100.0,
            &format!("{path}.stageRateInMedium.rate"),
        )?;
    }
    Ok(())
}

fn validate_lifecycle_at(
    lc: &LifecycleDef,
    ent: &EntityDef,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    validate_lifecycle_header(lc, path, avail)?;
    let rule_ids: HashSet<&str> = ent.behaviors.iter().map(|r| r.id.as_str()).collect();
    let mut seen_stages = HashSet::new();
    for (idx, st) in lc.stages.iter().enumerate() {
        let spath = format!("{path}.stages[{idx}]");
        check_ident(&st.id, &format!("{spath}.id"))?;
        crate::world::schema::rig_v3::validate_palette_map(
            &st.palette,
            &format!("{spath}.palette"),
        )?;
        if !seen_stages.insert(st.id.as_str()) {
            return Err(format!("{spath}.id: duplicate stage '{}'", st.id));
        }
        check_opt_ref(
            st.clip.as_deref(),
            &avail.clips,
            &format!("{spath}.clip"),
            "clip",
        )?;
        for (slot, cid) in &st.anim_map {
            check_opt_ref(
                Some(cid.as_str()),
                &avail.clips,
                &format!("{spath}.animMap.{slot:?}"),
                "clip",
            )?;
        }
        check_duration(st.min_sec, &format!("{spath}.minSec"))?;
        for (n_idx, nx) in st.next.iter().enumerate() {
            let npath = format!("{spath}.next[{n_idx}]");
            if let Some(sids) = stage_ids
                && !sids.contains(nx.to.as_str())
            {
                return Err(format!(
                    "{npath}.to: unknown target stage '{}'",
                    preview(&nx.to)
                ));
            }
            validate_stage_condition_at(&nx.when, &format!("{npath}.when"), avail, stage_ids)?;
            validate_effects(&nx.effects, &format!("{npath}.effects"), avail, stage_ids)?;
        }
        validate_effects(&st.on_enter, &format!("{spath}.onEnter"), avail, stage_ids)?;
        for (b_idx, rid) in st.behaviors_enabled.iter().enumerate() {
            if !rule_ids.contains(rid.as_str()) {
                return Err(format!(
                    "{spath}.behaviorsEnabled[{b_idx}]: unknown behavior rule '{}'",
                    preview(rid)
                ));
            }
        }
    }
    reject_immediate_stage_cycles(lc, path)?;
    if let Some(ch) = &lc.charges {
        if ch.max == 0 {
            return Err(format!("{path}.charges.max: must be >= 1"));
        }
        check_positive_duration(ch.regrow_sec, &format!("{path}.charges.regrowSec"))?;
    }
    Ok(())
}

fn reject_immediate_stage_cycles(lc: &LifecycleDef, path: &str) -> Result<(), String> {
    let indices: HashMap<_, _> = lc
        .stages
        .iter()
        .enumerate()
        .map(|(i, stage)| (stage.id.as_str(), i))
        .collect();
    let mut edges = [0_u64; 64];
    for (i, stage) in lc.stages.iter().enumerate() {
        for effect in &stage.on_enter {
            if let BehaviorEffect::SetStage { stage } = effect
                && let Some(&target) = indices.get(stage.as_str())
            {
                edges[i] |= 1 << target;
            }
        }
    }
    loop {
        let mut active = 0_u64;
        for (i, &targets) in edges.iter().enumerate() {
            if targets != 0 {
                active |= 1 << i;
            }
        }
        if active == 0 {
            return Ok(());
        }
        if edges.iter().all(|targets| targets & !active == 0) {
            return Err(format!("{path}.stages: immediate onEnter setStage cycle"));
        }
        for targets in &mut edges {
            *targets &= active;
        }
    }
}

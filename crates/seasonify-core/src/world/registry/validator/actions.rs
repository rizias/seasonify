use super::*;

pub(super) fn validate_action_at(
    action: &BehaviorAction,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
    socket_ids: &HashSet<&str>,
) -> Result<(), String> {
    match action {
        BehaviorAction::ApproachAndInteract {
            target_tag,
            stop_dist_dip,
            approach_clip,
            clip,
            ..
        } => {
            check_tag_str(target_tag, &format!("{path}.targetTag"))?;
            check_opt_ref(
                approach_clip.as_deref(),
                &avail.clips,
                &format!("{path}.approachClip"),
                "clip",
            )?;
            check_radius(*stop_dist_dip, &format!("{path}.stopDistDip"))?;
            check_ref(clip, &avail.clips, &format!("{path}.clip"), "clip")
        }
        BehaviorAction::ApproachCursorAndReact {
            clip,
            react_within_dip,
        } => {
            if let Some(radius) = react_within_dip {
                check_positive_radius(*radius, &format!("{path}.reactWithinDip"))?;
            }
            check_ref(clip, &avail.clips, &format!("{path}.clip"), "clip")
        }
        BehaviorAction::PlayClipInPlace { clip } => {
            check_ref(clip, &avail.clips, &format!("{path}.clip"), "clip")
        }
        BehaviorAction::EvadeCursor { exit_radius_dip } => {
            check_positive_radius(*exit_radius_dip, &format!("{path}.exitRadiusDip"))
        }
        BehaviorAction::EmergeFromSurface { clip, windup_sec }
        | BehaviorAction::BurrowIntoSurface { clip, windup_sec } => {
            check_ref(clip, &avail.clips, &format!("{path}.clip"), "clip")?;
            check_duration(*windup_sec, &format!("{path}.windupSec"))
        }
        BehaviorAction::EvadeTags {
            threat_tags,
            trigger_radius_dip,
            exit_radius_dip,
            ..
        } => {
            if threat_tags.is_empty() {
                return Err(format!("{path}.threatTags: cannot be empty"));
            }
            check_positive_radius(*trigger_radius_dip, &format!("{path}.triggerRadiusDip"))?;
            check_positive_radius(*exit_radius_dip, &format!("{path}.exitRadiusDip"))?;
            if *exit_radius_dip < *trigger_radius_dip {
                return Err(format!("{path}.exitRadiusDip: must be >= triggerRadiusDip"));
            }
            Ok(())
        }
        BehaviorAction::UseSocket {
            target_tag,
            max_travel_sec,
            dwell_sec,
            perform_clip,
            ..
        } => {
            check_tag_str(target_tag, &format!("{path}.targetTag"))?;
            check_positive_duration(*max_travel_sec, &format!("{path}.maxTravelSec"))?;
            check_positive_duration(*dwell_sec, &format!("{path}.dwellSec"))?;
            check_ref(
                perform_clip,
                &avail.clips,
                &format!("{path}.performClip"),
                "clip",
            )
        }
        _ => validate_action_extended(action, path, avail, stage_ids, socket_ids),
    }
}

fn validate_action_extended(
    action: &BehaviorAction,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
    socket_ids: &HashSet<&str>,
) -> Result<(), String> {
    match action {
        BehaviorAction::TraverseAndClearMedium {
            target_media,
            target_residual_dip,
            blade_offset_dip,
            spray_particle,
            ..
        } => {
            check_radius(*target_residual_dip, &format!("{path}.targetResidualDip"))?;
            check_signed_radius(*blade_offset_dip, &format!("{path}.bladeOffsetDip"))?;
            for (idx, m) in target_media.iter().enumerate() {
                check_ref(
                    m,
                    &avail.media,
                    &format!("{path}.targetMedia[{idx}]"),
                    "surface medium",
                )?;
            }
            check_ref(
                spray_particle,
                &avail.particles,
                &format!("{path}.sprayParticle"),
                "particle",
            )
        }
        BehaviorAction::RestInPlace {
            clip,
            min_sec,
            max_sec,
            wake_on,
        } => {
            check_ref(clip, &avail.clips, &format!("{path}.clip"), "clip")?;
            check_ordered_pair([*min_sec, *max_sec], 0.0, MAX_DURATION_SEC, path)?;
            for (idx, pred) in wake_on.iter().enumerate() {
                validate_predicate_at(pred, &format!("{path}.wakeOn[{idx}]"), avail, stage_ids)?;
            }
            Ok(())
        }
        BehaviorAction::Carry {
            target_tags,
            stop_dist_dip,
            clip,
        } => {
            require_target_tags(target_tags, path)?;
            check_radius(*stop_dist_dip, &format!("{path}.stopDistDip"))?;
            if !clip.is_empty() {
                check_ref(clip, &avail.clips, &format!("{path}.clip"), "clip")?;
            }
            Ok(())
        }
        BehaviorAction::DropCarried {
            location: DropLocation::Socket { target_tag, .. },
        } => check_tag_str(target_tag, &format!("{path}.where.targetTag")),
        BehaviorAction::DeliverPart {
            part_tags,
            to_blueprint_tag,
            max_travel_sec,
        } => {
            if part_tags.is_empty() {
                return Err(format!("{path}.partTags: cannot be empty"));
            }
            check_tag_str(to_blueprint_tag, &format!("{path}.toBlueprintTag"))?;
            check_positive_duration(*max_travel_sec, &format!("{path}.maxTravelSec"))
        }
        BehaviorAction::SelfAssemble {
            part_tags,
            search_radius_dip,
        } => {
            if part_tags.is_empty() {
                return Err(format!("{path}.partTags: cannot be empty"));
            }
            check_positive_radius(*search_radius_dip, &format!("{path}.searchRadiusDip"))
        }
        _ => validate_action_combat_and_steering(action, path, avail, socket_ids),
    }
}

fn validate_action_combat_and_steering(
    action: &BehaviorAction,
    path: &str,
    avail: &KnownContentIndex,
    socket_ids: &HashSet<&str>,
) -> Result<(), String> {
    match action {
        BehaviorAction::FireProjectile { .. } => {
            validate_fire_projectile(action, path, avail, socket_ids)
        }
        BehaviorAction::FollowTarget {
            target_tags,
            keep_dist_dip,
        } => {
            require_target_tags(target_tags, path)?;
            check_radius(*keep_dist_dip, &format!("{path}.keepDistDip"))
        }
        BehaviorAction::Patrol {
            waypoints,
            pause_sec,
        } => {
            if let PatrolWaypoints::Band {
                min_fraction,
                max_fraction,
            } = waypoints
            {
                check_ordered_pair(
                    [*min_fraction, *max_fraction],
                    0.0,
                    1.0,
                    &format!("{path}.waypoints"),
                )?;
            }
            check_duration(*pause_sec, &format!("{path}.pauseSec"))
        }
        _ => Ok(()),
    }
}

fn validate_fire_projectile(
    action: &BehaviorAction,
    path: &str,
    avail: &KnownContentIndex,
    socket_ids: &HashSet<&str>,
) -> Result<(), String> {
    let BehaviorAction::FireProjectile {
        projectile,
        target_tags,
        speed_dip_s,
        range_dip,
        spread_deg,
        muzzle_socket,
        muzzle_offset_dip,
        burst,
        burst_interval_sec,
    } = action
    else {
        return Ok(());
    };
    super::super::resolve_entity(
        projectile,
        |id| avail.projectiles.get(id),
        |id| {
            avail
                .aliases
                .get(id)
                .and_then(|name| avail.projectiles.get(name))
        },
    )
    .ok_or_else(|| {
        format!(
            "{path}.projectile: expected a projectile entity, got '{}'",
            preview(projectile)
        )
    })?;
    validate_target_tags(target_tags, path)?;
    if let Some(speed) = speed_dip_s {
        check_speed(*speed, &format!("{path}.speedDipS"))?;
    }
    for (i, offset) in muzzle_offset_dip.iter().enumerate() {
        check_signed_radius(*offset, &format!("{path}.muzzleOffsetDip[{i}]"))?;
    }
    check_positive_radius(*range_dip, &format!("{path}.rangeDip"))?;
    check_finite(*spread_deg, &format!("{path}.spreadDeg"))?;
    if !(0.0..=360.0).contains(spread_deg) {
        return Err(format!("{path}.spreadDeg: must be 0..360"));
    }
    if *burst == 0 {
        return Err(format!("{path}.burst: must be >= 1"));
    }
    check_duration(*burst_interval_sec, &format!("{path}.burstIntervalSec"))?;
    if let Some(ms) = muzzle_socket
        && !socket_ids.contains(ms.as_str())
    {
        return Err(format!(
            "{path}.muzzleSocket: unknown socket '{}'",
            preview(ms)
        ));
    }
    Ok(())
}

pub(super) fn validate_effect_at(
    eff: &BehaviorEffect,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    match eff {
        BehaviorEffect::EmitParticles {
            particle,
            count,
            speed_dip_s,
            color_hex,
        } => {
            check_ref(
                particle,
                &avail.particles,
                &format!("{path}.particle"),
                "particle",
            )?;
            if !(1..=24).contains(count) {
                return Err(format!("{path}.count: must be in 1..=24"));
            }
            check_speed(*speed_dip_s, &format!("{path}.speedDipS"))?;
            if let Some(hex) = color_hex {
                check_hex_color(hex, &format!("{path}.colorHex"))?;
            }
            Ok(())
        }
        BehaviorEffect::ImpulseTarget {
            impulse: TargetImpulse::Shake { intensity },
        } => check_radius(*intensity, &format!("{path}.impulse.intensity")),
        BehaviorEffect::ImpulseTarget {
            impulse: TargetImpulse::Push { dip_s },
        } => check_speed(*dip_s, &format!("{path}.impulse.dipS")),
        BehaviorEffect::ModifySurfaceMedium {
            medium,
            delta_dip,
            radius_dip,
        } => {
            check_ref(
                medium,
                &avail.media,
                &format!("{path}.medium"),
                "surface medium",
            )?;
            check_signed_radius(*delta_dip, &format!("{path}.deltaDip"))?;
            check_radius(*radius_dip, &format!("{path}.radiusDip"))
        }
        BehaviorEffect::VisualWaveArc { color_hex, rings } => {
            check_hex_color(color_hex, &format!("{path}.colorHex"))?;
            if *rings == 0 || *rings > 12 {
                return Err(format!("{path}.rings: must be in 1..=12"));
            }
            Ok(())
        }
        BehaviorEffect::SpawnChild {
            entity,
            offset_dip,
            velocity_dip_s,
            count,
        } => {
            avail.check_entity(entity, &format!("{path}.entity"))?;
            check_signed_radius(offset_dip[0], &format!("{path}.offsetDip[0]"))?;
            check_signed_radius(offset_dip[1], &format!("{path}.offsetDip[1]"))?;
            check_signed_speed(velocity_dip_s[0], &format!("{path}.velocityDipS[0]"))?;
            check_signed_speed(velocity_dip_s[1], &format!("{path}.velocityDipS[1]"))?;
            if !(1..=16).contains(count) {
                return Err(format!("{path}.count: must be in 1..=16"));
            }
            Ok(())
        }
        BehaviorEffect::DropPhysicalProp { prop_tag } => {
            avail.check_entity(prop_tag, &format!("{path}.propTag"))
        }
        _ => validate_effect_extended(eff, path, stage_ids),
    }
}

fn require_target_tags(tags: &[String], path: &str) -> Result<(), String> {
    if tags.is_empty() {
        return Err(format!("{path}.targetTags: cannot be empty"));
    }
    validate_target_tags(tags, path)
}

pub(super) fn validate_target_tags(tags: &[String], path: &str) -> Result<(), String> {
    for (idx, tag) in tags.iter().enumerate() {
        check_tag_str(tag, &format!("{path}.targetTags[{idx}]"))?;
    }
    Ok(())
}

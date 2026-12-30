use super::*;

pub(super) fn validate_health_at(
    hp: &HealthDef,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    if !hp.max.is_finite() || hp.max <= 0.0 {
        return Err(format!("{path}.max: must be finite > 0"));
    }
    check_finite(hp.regen_per_sec, &format!("{path}.regenPerSec"))?;
    if hp.regen_per_sec < 0.0 {
        return Err(format!("{path}.regenPerSec: must be >= 0"));
    }
    validate_effects(&hp.on_death, &format!("{path}.onDeath"), avail, stage_ids)
}

pub(super) fn validate_entity_behaviors_and_emitters(
    ent: &EntityDef,
    path: &str,
    is_sprite: bool,
    avail: &KnownContentIndex,
    local_clips: &HashMap<&str, &AnimationClip>,
) -> Result<(), String> {
    for (slot, clip_id) in &ent.anim_map {
        let apath = format!("{path}.animMap.{slot:?}");
        check_ref(clip_id, &avail.clips, &apath, "clip")?;
        if let Some(clip) = local_clips.get(clip_id.as_str()) {
            if is_sprite && clip.sprite_frames.is_empty() {
                return Err(format!(
                    "{apath}: spriteSheet entity references bone-only clip '{clip_id}'"
                ));
            }
            if !is_sprite && clip.bone_tracks.is_empty() {
                return Err(format!(
                    "{apath}: proceduralRig entity references sprite-only clip '{clip_id}'"
                ));
            }
        }
    }
    let stage_ids: Option<HashSet<&str>> = ent
        .lifecycle
        .as_ref()
        .map(|lc| lc.stages.iter().map(|s| s.id.as_str()).collect());
    let socket_ids: HashSet<&str> = ent.sockets.iter().map(|s| s.id.as_str()).collect();

    for (idx, rule) in ent.behaviors.iter().enumerate() {
        validate_rule_at(
            rule,
            &format!("{path}.behaviors[{idx}]"),
            avail,
            stage_ids.as_ref(),
            &socket_ids,
        )?;
    }
    for (idx, em) in ent.emitters.iter().enumerate() {
        validate_emitter_at(
            em,
            &format!("{path}.emitters[{idx}]"),
            avail,
            stage_ids.as_ref(),
            &socket_ids,
        )?;
    }
    Ok(())
}

fn validate_emitter_at(
    em: &EmitterDef,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
    socket_ids: &HashSet<&str>,
) -> Result<(), String> {
    check_ref(
        &em.particle,
        &avail.particles,
        &format!("{path}.particle"),
        "particle",
    )?;
    check_speed(em.rate_per_sec, &format!("{path}.ratePerSec"))?;
    if let Some(periodic) = &em.periodic {
        check_duration(
            periodic.initial_delay_sec,
            &format!("{path}.periodic.initialDelaySec"),
        )?;
        check_ordered_pair(
            [periodic.interval_sec; 2],
            0.1,
            600.0,
            &format!("{path}.periodic.intervalSec"),
        )?;
    }
    if let Some(sock) = &em.from_socket
        && !socket_ids.contains(sock.as_str())
    {
        return Err(format!(
            "{path}.fromSocket: unknown socket '{}'",
            preview(sock)
        ));
    }
    validate_predicate_at(&em.when, &format!("{path}.when"), avail, stage_ids)
}

fn validate_rule_at(
    rule: &BehaviorRuleDef,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
    socket_ids: &HashSet<&str>,
) -> Result<(), String> {
    check_ident(&rule.id, &format!("{path}.id"))?;
    check_opt_ref(
        rule.gate.as_deref(),
        &avail.toggles,
        &format!("{path}.gate"),
        "toggle",
    )?;
    check_duration(rule.initial_delay_sec, &format!("{path}.initialDelaySec"))?;
    if rule.priority > MAX_PACK_RULE_PRIORITY {
        return Err(format!(
            "{path}.priority: {} exceeds max {MAX_PACK_RULE_PRIORITY} (System band reserved)",
            rule.priority
        ));
    }
    if !rule.cooldown_sec.is_finite()
        || !(MIN_RULE_COOLDOWN_SEC..=MAX_DURATION_SEC).contains(&rule.cooldown_sec)
    {
        return Err(format!(
            "{path}.cooldownSec: {} must be in {MIN_RULE_COOLDOWN_SEC}..={MAX_DURATION_SEC}",
            rule.cooldown_sec
        ));
    }
    if !rule.max_duration_sec.is_finite()
        || rule.max_duration_sec <= 0.0
        || rule.max_duration_sec > MAX_RULE_DURATION_SEC
    {
        return Err(format!(
            "{path}.maxDurationSec: {} must be in (0, {MAX_RULE_DURATION_SEC}]",
            rule.max_duration_sec
        ));
    }
    validate_predicate_at(&rule.when, &format!("{path}.when"), avail, stage_ids)?;
    validate_action_at(
        &rule.action,
        &format!("{path}.action"),
        avail,
        stage_ids,
        socket_ids,
    )?;
    validate_effects(&rule.on_tick, &format!("{path}.onTick"), avail, stage_ids)?;
    validate_effects(
        &rule.on_complete,
        &format!("{path}.onComplete"),
        avail,
        stage_ids,
    )?;
    validate_effects(&rule.on_fail, &format!("{path}.onFail"), avail, stage_ids)
}

pub(super) fn validate_effects(
    effects: &[BehaviorEffect],
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    check_count(path, effects.len(), MAX_EFFECTS)?;
    for (idx, eff) in effects.iter().enumerate() {
        validate_effect_at(eff, &format!("{path}[{idx}]"), avail, stage_ids)?;
    }
    Ok(())
}

pub(crate) fn validate_predicate_at(
    pred: &TriggerPredicate,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    let mut nodes = 0usize;
    walk_predicate(pred, path, 0, &mut nodes, avail, stage_ids)
}

fn walk_predicate(
    pred: &TriggerPredicate,
    path: &str,
    depth: usize,
    nodes: &mut usize,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    if depth > MAX_PREDICATE_DEPTH {
        return Err(format!(
            "{path}: predicate depth {depth} exceeds max {MAX_PREDICATE_DEPTH}"
        ));
    }
    *nodes += 1;
    if *nodes > MAX_PREDICATE_NODES {
        return Err(format!(
            "{path}: predicate node count {} exceeds max {MAX_PREDICATE_NODES}",
            *nodes
        ));
    }
    match pred {
        TriggerPredicate::All { items } | TriggerPredicate::Any { items } => {
            if items.is_empty() {
                return Err(format!("{path}.items: composite predicate cannot be empty"));
            }
            for (idx, child) in items.iter().enumerate() {
                walk_predicate(
                    child,
                    &format!("{path}.items[{idx}]"),
                    depth + 1,
                    nodes,
                    avail,
                    stage_ids,
                )?;
            }
            Ok(())
        }
        TriggerPredicate::Not { inner } => walk_predicate(
            inner,
            &format!("{path}.inner"),
            depth + 1,
            nodes,
            avail,
            stage_ids,
        ),
        _ => validate_predicate_leaf(pred, path, avail, stage_ids),
    }
}

fn validate_predicate_leaf(
    pred: &TriggerPredicate,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    match pred {
        TriggerPredicate::NearEntityWithTag {
            tag, radius_dip, ..
        }
        | TriggerPredicate::EntityWithTagApproaching { tag, radius_dip } => {
            check_tag_str(tag, &format!("{path}.tag"))?;
            check_positive_radius(*radius_dip, &format!("{path}.radiusDip"))
        }
        TriggerPredicate::CursorWithin {
            radius_dip,
            max_cursor_speed_dip_s,
        } => {
            check_positive_radius(*radius_dip, &format!("{path}.radiusDip"))?;
            if let Some(spd) = max_cursor_speed_dip_s {
                check_speed(*spd, &format!("{path}.maxCursorSpeedDipS"))?;
            }
            Ok(())
        }
        TriggerPredicate::SurfaceMediumAbove {
            medium,
            min_depth_dip,
        } => {
            check_ref(
                medium,
                &avail.media,
                &format!("{path}.medium"),
                "surface medium",
            )?;
            check_radius(*min_depth_dip, &format!("{path}.minDepthDip"))
        }
        TriggerPredicate::IdleFor { min_sec } => {
            check_duration(*min_sec, &format!("{path}.minSec"))
        }
        TriggerPredicate::StageIs { stage } => {
            if let Some(sids) = stage_ids
                && !sids.contains(stage.as_str())
            {
                return Err(format!("{path}.stage: unknown stage '{}'", preview(stage)));
            }
            check_ident(stage, &format!("{path}.stage"))
        }
        TriggerPredicate::HpBelow { fraction } | TriggerPredicate::HpAbove { fraction } => {
            check_unit_interval(*fraction, &format!("{path}.fraction"))
        }
        TriggerPredicate::Health {
            min_fraction,
            max_fraction,
        } => {
            check_unit_interval(*min_fraction, &format!("{path}.minFraction"))?;
            check_unit_interval(*max_fraction, &format!("{path}.maxFraction"))?;
            if min_fraction > max_fraction {
                return Err(format!("{path}.minFraction: exceeds maxFraction"));
            }
            Ok(())
        }
        TriggerPredicate::Chance { per_sec } => check_speed(*per_sec, &format!("{path}.perSec")),
        TriggerPredicate::Carrying { tag: Some(t) } => check_tag_str(t, &format!("{path}.tag")),
        TriggerPredicate::AssemblyMissing {
            blueprint_tag: Some(t),
        } => check_tag_str(t, &format!("{path}.blueprintTag")),
        _ => Ok(()),
    }
}

pub(super) fn validate_stage_condition_at(
    cond: &StageCondition,
    path: &str,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    let mut nodes = 0usize;
    walk_stage_condition(cond, path, 0, &mut nodes, avail, stage_ids)
}

fn walk_stage_condition(
    cond: &StageCondition,
    path: &str,
    depth: usize,
    nodes: &mut usize,
    avail: &KnownContentIndex,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    if depth > MAX_PREDICATE_DEPTH {
        return Err(format!(
            "{path}: stage condition depth {depth} exceeds max {MAX_PREDICATE_DEPTH}"
        ));
    }
    *nodes += 1;
    if *nodes > MAX_PREDICATE_NODES {
        return Err(format!(
            "{path}: stage condition node count {} exceeds max {MAX_PREDICATE_NODES}",
            *nodes
        ));
    }
    match cond {
        StageCondition::Any { items } | StageCondition::All { items } => {
            if items.is_empty() {
                return Err(format!("{path}.items: cannot be empty"));
            }
            for (idx, item) in items.iter().enumerate() {
                walk_stage_condition(
                    item,
                    &format!("{path}.items[{idx}]"),
                    depth + 1,
                    nodes,
                    avail,
                    stage_ids,
                )?;
            }
            Ok(())
        }
        StageCondition::Not { inner } => walk_stage_condition(
            inner,
            &format!("{path}.inner"),
            depth + 1,
            nodes,
            avail,
            stage_ids,
        ),
        StageCondition::Timer { sec: Some(s) } => check_duration(*s, &format!("{path}.sec")),
        StageCondition::WindAbove { dip_s } => check_speed(*dip_s, &format!("{path}.dipS")),
        StageCondition::ToggleEnabled { toggle } => {
            check_ref(toggle, &avail.toggles, &format!("{path}.toggle"), "toggle")
        }
        StageCondition::HpBelow { fraction } => {
            check_unit_interval(*fraction, &format!("{path}.fraction"))
        }
        StageCondition::Predicate { predicate } => walk_predicate(
            predicate,
            &format!("{path}.predicate"),
            depth,
            nodes,
            avail,
            stage_ids,
        ),
        _ => Ok(()),
    }
}

use super::*;

pub(super) fn collect_unguarded_entity_spawns<'a>(
    ent: &'a EntityDef,
    path: &str,
    cue_stages: &CueStages<'a>,
) -> Vec<SpawnEdge<'a>> {
    let mut out = Vec::new();
    for (slot, clip) in &ent.anim_map {
        out.push(SpawnEdge {
            target: SpawnNode::Clip(clip),
            field_path: format!("{path}.animMap.{slot:?}"),
        });
    }
    let mut immediate_stages: HashSet<&str> = HashSet::new();
    for (r_idx, rule) in ent.behaviors.iter().enumerate() {
        let rpath = format!("{path}.behaviors[{r_idx}]");
        for (field, clip) in action_clips(&rule.action) {
            out.push(SpawnEdge {
                target: SpawnNode::Clip(clip),
                field_path: format!("{rpath}.action.{field}"),
            });
        }
        push_spawn_edges(&rule.on_tick, &format!("{rpath}.onTick"), &mut out);
        collect_set_stage_targets(&rule.on_tick, &mut immediate_stages);
        if rule.cooldown_sec < MIN_RULE_COOLDOWN_SEC {
            push_spawn_edges(&rule.on_complete, &format!("{rpath}.onComplete"), &mut out);
            push_spawn_edges(&rule.on_fail, &format!("{rpath}.onFail"), &mut out);
            collect_set_stage_targets(&rule.on_complete, &mut immediate_stages);
            collect_set_stage_targets(&rule.on_fail, &mut immediate_stages);
        }
    }
    if let Some(hp) = &ent.health {
        push_spawn_edges(&hp.on_death, &format!("{path}.health.onDeath"), &mut out);
        collect_set_stage_targets(&hp.on_death, &mut immediate_stages);
    }
    if let LocomotionSpec::Projectile { on_contact, .. } = &ent.locomotion {
        collect_set_stage_targets(&on_contact.effects, &mut immediate_stages);
        push_spawn_edges(
            &on_contact.effects,
            &format!("{path}.locomotion.onContact.effects"),
            &mut out,
        );
    }
    if let Some(lc) = &ent.lifecycle {
        collect_unguarded_lifecycle_spawns(
            lc,
            immediate_stages,
            cue_stages,
            &format!("{path}.lifecycle"),
            &mut out,
        );
    }
    out
}

fn collect_set_stage_targets<'a>(effects: &'a [BehaviorEffect], out: &mut HashSet<&'a str>) {
    for eff in effects {
        if let BehaviorEffect::SetStage { stage } = eff {
            out.insert(stage.as_str());
        }
    }
}

fn collect_unguarded_lifecycle_spawns<'a>(
    lc: &'a LifecycleDef,
    mut queue: HashSet<&'a str>,
    cue_stages: &CueStages<'a>,
    path: &str,
    out: &mut Vec<SpawnEdge<'a>>,
) {
    if lc.stages.is_empty() {
        return;
    }
    let idx_map: HashMap<&str, usize> = lc
        .stages
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();
    let mut visited = HashSet::new();
    queue.insert(&lc.stages[0].id);
    let enqueue_cues = |clip: &str, queue: &mut HashSet<&'a str>| {
        if let Some(targets) = cue_stages.get(clip) {
            queue.extend(idx_map.keys().copied().filter(|id| targets.contains(id)));
        }
    };
    for edge in &*out {
        if let SpawnNode::Clip(clip) = edge.target {
            enqueue_cues(clip, &mut queue);
        }
    }
    while let Some(&id) = queue.iter().next() {
        queue.remove(id);
        let Some(&s_idx) = idx_map.get(id) else {
            continue;
        };
        if !visited.insert(s_idx) {
            continue;
        }
        let st = &lc.stages[s_idx];
        if let Some(clip) = &st.clip {
            enqueue_cues(clip, &mut queue);
            out.push(SpawnEdge {
                target: SpawnNode::Clip(clip),
                field_path: format!("{path}.stages[{s_idx}].clip"),
            });
        }
        push_spawn_edges(
            &st.on_enter,
            &format!("{path}.stages[{s_idx}].onEnter"),
            out,
        );
        collect_set_stage_targets(&st.on_enter, &mut queue);
        if st.min_sec >= MIN_RULE_COOLDOWN_SEC {
            continue;
        }
        for nx in &st.next {
            let timer_gated = matches!(
                nx.when,
                StageCondition::Timer { sec: Some(s) } if s >= MIN_RULE_COOLDOWN_SEC
            );
            if !timer_gated {
                queue.insert(&nx.to);
                collect_set_stage_targets(&nx.effects, &mut queue);
                push_spawn_edges(
                    &nx.effects,
                    &format!("{path}.stages[{s_idx}].next.effects"),
                    out,
                );
            }
        }
    }
}

pub(super) fn spawned_entity(effect: &BehaviorEffect) -> Option<(&str, &'static str)> {
    match effect {
        BehaviorEffect::SpawnChild { entity, .. } => Some((entity, "entity")),
        BehaviorEffect::DropPhysicalProp { prop_tag } => Some((prop_tag, "propTag")),
        _ => None,
    }
}

fn push_spawn_edges<'a>(
    effects: &'a [BehaviorEffect],
    base_path: &str,
    out: &mut Vec<SpawnEdge<'a>>,
) {
    for (idx, eff) in effects.iter().enumerate() {
        if let Some((entity, field)) = spawned_entity(eff) {
            out.push(SpawnEdge {
                target: SpawnNode::Entity(entity),
                field_path: format!("{base_path}[{idx}].{field}"),
            });
        }
    }
}

pub(super) fn validate_names(values: &BTreeMap<String, String>, path: &str) -> Result<(), String> {
    if !values.values().any(|text| !text.trim().is_empty()) {
        return Err(format!(
            "{path}: expected non-empty 'name' (English) or at least one translation in 'names'"
        ));
    }
    validate_translations(values, path, 96)
}

pub(super) fn validate_translations(
    values: &BTreeMap<String, String>,
    path: &str,
    max_chars: usize,
) -> Result<(), String> {
    check_count(path, values.len(), 32)?;
    for (code, text) in values {
        if !crate::i18n::valid_locale_code(code) {
            return Err(format!("{path}: invalid locale code '{}'", preview(code)));
        }
        if text.chars().count() > max_chars {
            return Err(format!("{path}.{code}: exceeds {max_chars} chars"));
        }
    }
    Ok(())
}

pub(super) fn check_ident(id: &str, path: &str) -> Result<(), String> {
    if !is_valid_pack_identifier(id) {
        return Err(format!(
            "{path}: invalid identifier '{}' (expected 1..=64 lowercase ASCII [a-z0-9._-])",
            preview(id)
        ));
    }
    Ok(())
}

pub(super) fn check_tag_str(tag: &str, path: &str) -> Result<(), String> {
    let len = tag.len();
    let valid = (1..=64).contains(&len)
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'));
    if !valid {
        return Err(format!("{path}: invalid tag '{}'", preview(tag)));
    }
    Ok(())
}

pub(super) fn check_hex_color(hex: &str, path: &str) -> Result<(), String> {
    if parse_hex_rgb(hex).is_none() {
        return Err(format!(
            "{path}: invalid #RRGGBB hex color '{}'",
            preview(hex)
        ));
    }
    Ok(())
}

pub(super) fn check_finite(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() {
        return Err(format!("{path}: value must be finite"));
    }
    Ok(())
}

pub(super) fn check_speed(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || !(0.0..=MAX_SPEED_DIP_S).contains(&val) {
        return Err(format!(
            "{path}: speed {val} must be finite in 0.0..={MAX_SPEED_DIP_S}"
        ));
    }
    Ok(())
}

pub(super) fn check_signed_speed(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || !(-MAX_SPEED_DIP_S..=MAX_SPEED_DIP_S).contains(&val) {
        return Err(format!(
            "{path}: signed speed {val} must be finite in -{MAX_SPEED_DIP_S}..={MAX_SPEED_DIP_S}"
        ));
    }
    Ok(())
}

pub(super) fn check_radius(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || !(0.0..=MAX_RADIUS_DIP).contains(&val) {
        return Err(format!(
            "{path}: radius {val} must be finite in 0.0..={MAX_RADIUS_DIP}"
        ));
    }
    Ok(())
}

pub(super) fn check_positive_radius(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || val <= 0.0 || val > MAX_RADIUS_DIP {
        return Err(format!(
            "{path}: radius {val} must be finite in (0.0, {MAX_RADIUS_DIP}]"
        ));
    }
    Ok(())
}

pub(super) fn check_signed_radius(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || !(-MAX_RADIUS_DIP..=MAX_RADIUS_DIP).contains(&val) {
        return Err(format!(
            "{path}: offset {val} must be finite in -{MAX_RADIUS_DIP}..={MAX_RADIUS_DIP}"
        ));
    }
    Ok(())
}

pub(super) fn check_duration(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || !(0.0..=MAX_DURATION_SEC).contains(&val) {
        return Err(format!(
            "{path}: duration {val} must be finite in 0.0..={MAX_DURATION_SEC}"
        ));
    }
    Ok(())
}

pub(super) fn check_positive_duration(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || val <= 0.0 || val > MAX_DURATION_SEC {
        return Err(format!(
            "{path}: duration {val} must be finite in (0.0, {MAX_DURATION_SEC}]"
        ));
    }
    Ok(())
}

pub(super) fn check_unit_interval(val: f32, path: &str) -> Result<(), String> {
    if !val.is_finite() || !(0.0..=1.0).contains(&val) {
        return Err(format!("{path}: {val} must be finite in 0.0..=1.0"));
    }
    Ok(())
}

pub(super) fn check_ordered_pair(
    pair: [f32; 2],
    min: f32,
    max: f32,
    path: &str,
) -> Result<(), String> {
    if !pair[0].is_finite()
        || !pair[1].is_finite()
        || pair[0] < min
        || pair[1] > max
        || pair[0] > pair[1]
    {
        return Err(format!(
            "{path}: range [{}, {}] must be ordered within [{min}, {max}]",
            pair[0], pair[1]
        ));
    }
    Ok(())
}

pub(super) fn check_ref(
    id: &str,
    known: &HashSet<String>,
    path: &str,
    kind_label: &str,
) -> Result<(), String> {
    if !known.contains(id) {
        return Err(format!("{path}: unknown {kind_label} '{}'", preview(id)));
    }
    Ok(())
}

pub(super) fn check_opt_ref(
    id: Option<&str>,
    known: &HashSet<String>,
    path: &str,
    kind_label: &str,
) -> Result<(), String> {
    if let Some(target) = id {
        check_ref(target, known, path, kind_label)?;
    }
    Ok(())
}

pub(crate) fn parse_external_pack_json(
    raw: &str,
    base: &KnownContentIndex,
) -> Result<(PackFileV3, &'static str), String> {
    let (pack, fmt) = parse_and_validate_pack_v3(raw, base)?;
    if pack.pack_id.starts_with("builtin-") {
        return Err(format!(
            "packId: external pack cannot use reserved 'builtin-' prefix ('{}')",
            pack.pack_id
        ));
    }
    Ok((pack, fmt))
}

pub fn validate_pack_file(path: &Path) -> Result<PackValidationReport, String> {
    let raw = read_bounded_utf8_pack_file(path, MAX_PACK_FILE_BYTES).map_err(|e| {
        bounded_error(format!(
            "cannot read '{}': {e}",
            preview(&path.to_string_lossy())
        ))
    })?;
    let builtin = ContentRegistry::with_built_ins();
    let base = builtin.known_content_index();
    validate_pack_v3_on_disk(path, &raw, builtin, &base)
}

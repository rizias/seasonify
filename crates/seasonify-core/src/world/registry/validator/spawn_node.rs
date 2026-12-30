use super::*;

pub(super) fn validate_effect_extended(
    eff: &BehaviorEffect,
    path: &str,
    stage_ids: Option<&HashSet<&str>>,
) -> Result<(), String> {
    match eff {
        BehaviorEffect::Damage {
            amount,
            radius_dip,
            target_tags,
        }
        | BehaviorEffect::Heal {
            amount,
            radius_dip,
            target_tags,
        } => {
            validate_target_tags(target_tags, path)?;
            if !amount.is_finite() || *amount < 0.0 {
                return Err(format!("{path}.amount: must be finite >= 0"));
            }
            check_radius(*radius_dip, &format!("{path}.radiusDip"))
        }
        BehaviorEffect::DetachParts { impulse_dip_s, .. } => {
            check_speed(*impulse_dip_s, &format!("{path}.impulseDipS"))
        }
        BehaviorEffect::SetStage { stage } => {
            if let Some(sids) = stage_ids
                && !sids.contains(stage.as_str())
            {
                return Err(format!("{path}.stage: unknown stage '{}'", preview(stage)));
            }
            check_ident(stage, &format!("{path}.stage"))
        }
        BehaviorEffect::AddTags {
            tags, duration_sec, ..
        }
        | BehaviorEffect::RemoveTags {
            tags, duration_sec, ..
        } => {
            for (idx, tag) in tags.iter().enumerate() {
                check_tag_str(tag, &format!("{path}.tags[{idx}]"))?;
            }
            if let Some(dur) = duration_sec {
                check_duration(*dur, &format!("{path}.durationSec"))?;
            }
            Ok(())
        }
        BehaviorEffect::CutDecor { radius_dip } => {
            check_positive_radius(*radius_dip, &format!("{path}.radiusDip"))
        }
        _ => Ok(()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum SpawnNode<'a> {
    Entity(&'a str),
    Clip(&'a str),
}

pub(super) struct SpawnEdge<'a> {
    pub(super) target: SpawnNode<'a>,
    pub(super) field_path: String,
}

pub(super) type ClipIndex<'a> = HashMap<&'a str, (usize, &'a AnimationClip)>;

pub(super) type CueStages<'a> = HashMap<&'a str, HashSet<&'a str>>;

fn validate_world_ownership(pack: &PackFileV3, reg: &ContentRegistry) -> Result<(), String> {
    if let Some(&existing) = reg.pack_indices.get(&pack.pack_id)
        && (pack.kind == crate::world::PackKind::World
            || !reg.pack_active(existing, &super::super::ActiveWorldScope::default()))
    {
        return Err(format!(
            "packId: duplicate world '{}'",
            preview(&pack.pack_id)
        ));
    }
    let check = |section: &str, id: &str, owner: Option<crate::world::PackIndex>| {
        if let Some(owner) = owner
            && (pack.kind == crate::world::PackKind::World
                || !reg.pack_active(owner, &super::super::ActiveWorldScope::default()))
        {
            return Err(format!(
                "{section}: '{}' conflicts with another world's definition",
                preview(id)
            ));
        }
        Ok(())
    };
    for def in &pack.entities {
        for id in std::iter::once(&def.id).chain(&def.aliases) {
            check("entities", id, reg.compiled_for(id).map(|d| d.pack_index))?;
        }
    }
    for def in &pack.particles {
        check(
            "particles",
            &def.id,
            reg.particle_def(&def.id).map(|d| d.pack_index),
        )?;
    }
    for def in &pack.surface_media {
        check(
            "surfaceMedia",
            &def.id,
            reg.surface_medium(&def.id).map(|d| d.pack_index),
        )?;
    }
    for def in &pack.decor {
        let owner = reg
            .decor_id_for(&def.id)
            .map(|id| reg.decor[usize::from(id.0)].pack_index);
        check("decor", &def.id, owner)?;
    }
    for def in &pack.atmosphere {
        let owner = reg
            .atmosphere_index
            .get(&def.id)
            .map(|id| reg.atmosphere[usize::from(id.0)].pack_index);
        check("atmosphere", &def.id, owner)?;
    }
    for def in &pack.toggles {
        let owner = reg
            .toggle_id_for(&def.id)
            .map(|id| reg.toggles[usize::from(id.0)].pack_index);
        check("toggles", &def.id, owner)?;
    }
    Ok(())
}

pub(crate) fn validate_pack_links(
    pack: &PackFileV3,
    base: Option<&ContentRegistry>,
    sprites: Option<(&SpriteAtlasStore, &Path)>,
) -> Result<(), String> {
    let mut entities: Vec<_> = pack.entities.iter().collect();
    let mut clips = ClipIndex::new();
    let mut rigs = HashMap::new();
    let mut aliases = HashMap::new();
    if let Some(reg) = base {
        validate_world_ownership(pack, reg)?;
        let replaced: HashSet<_> = pack.entities.iter().map(|ent| ent.id.as_str()).collect();
        entities.extend(
            reg.entities
                .iter()
                .filter(|ent| !replaced.contains(ent.id.as_str())),
        );
        for (alias, &idx) in &reg.alias_index {
            aliases.insert(alias.as_str(), reg.entities[idx].id.as_str());
        }
        for (idx, clip) in reg.clips.iter().enumerate() {
            clips.insert(clip.id.as_str(), (idx, clip));
        }
        for rig in &reg.rig_list {
            rigs.insert(rig.id.as_str(), rig.as_ref());
        }
    }
    for rig in &pack.rigs {
        if !base.is_some_and(|reg| reg.protected_assets.contains(&rig.id)) {
            rigs.insert(rig.id.as_str(), rig);
        }
    }
    for (idx, clip) in pack.animations.iter().enumerate() {
        if !base.is_some_and(|reg| reg.protected_assets.contains(&clip.id)) {
            clips.insert(clip.id.as_str(), (idx, clip));
        }
    }
    for ent in &pack.entities {
        for alias in &ent.aliases {
            aliases.insert(alias.as_str(), ent.id.as_str());
        }
    }
    let mut canonical = HashSet::new();
    for (idx, ent) in entities.iter().enumerate() {
        canonical.insert(ent.id.as_str());
        if aliases.contains_key(ent.id.as_str()) {
            return Err(format!(
                "entities[{idx}]: alias collides with canonical id '{}'",
                preview(&ent.id)
            ));
        }
        let grid = if let Some((atlases, dir)) = sprites
            && let VisualAssetRef::SpriteSheet {
                sheet_path,
                frame_w_px,
                frame_h_px,
                ..
            } = &ent.visual
        {
            let atlas = if idx < pack.entities.len() {
                atlases.pack_sprite(dir, sheet_path)
            } else {
                base.and_then(|reg| reg.atlas(reg.compiled_for(&ent.id)?.sprite_sheet_id?))
            };
            let atlas = atlas.ok_or_else(|| {
                format!(
                    "entities[{idx}]: missing sprite sheet '{}'",
                    preview(sheet_path)
                )
            })?;
            Some((
                atlas.width_px / u32::from(*frame_w_px),
                atlas.height_px / u32::from(*frame_h_px),
            ))
        } else {
            None
        };
        if base.is_some() || grid.is_some() {
            verify_entity_clips(ent, &format!("entities[{idx}]"), grid, &clips, &rigs)?;
        }
    }
    detect_unguarded_spawn_cycles(&entities, &clips, &canonical, &aliases)
}

fn detect_unguarded_spawn_cycles<'a>(
    entities: &[&'a EntityDef],
    clips: &ClipIndex<'a>,
    canonical: &HashSet<&'a str>,
    aliases: &HashMap<&'a str, &'a str>,
) -> Result<(), String> {
    let mut graph = HashMap::new();
    let mut cue_stages = CueStages::new();
    for &(idx, clip) in clips.values() {
        let mut edges = Vec::new();
        for (event, cue) in clip.events.iter().enumerate() {
            if let Some((entity, field)) = spawned_entity(&cue.effect) {
                edges.push(SpawnEdge {
                    target: SpawnNode::Entity(entity),
                    field_path: format!("animations[{idx}].events[{event}].effect.{field}"),
                });
            } else if let BehaviorEffect::SetStage { stage } = &cue.effect {
                cue_stages.entry(&clip.id).or_default().insert(stage);
            }
        }
        if !edges.is_empty() {
            graph.insert(SpawnNode::Clip(&clip.id), edges);
        }
    }
    for (idx, ent) in entities.iter().enumerate() {
        let edges = collect_unguarded_entity_spawns(ent, &format!("entities[{idx}]"), &cue_stages);
        if !edges.is_empty() {
            graph.insert(SpawnNode::Entity(&ent.id), edges);
        }
    }
    for edge in graph.values_mut().flatten() {
        if let SpawnNode::Entity(name) = edge.target
            && let Some(id) = super::super::resolve_entity(
                name,
                |id| canonical.get(id).copied(),
                |id| aliases.get(id).copied(),
            )
        {
            edge.target = SpawnNode::Entity(id);
        }
    }
    let mut color = HashMap::new();
    let mut stack = Vec::new();
    for ent in entities {
        let id = SpawnNode::Entity(&ent.id);
        if !color.contains_key(&id) {
            dfs_spawn_cycle(id, &graph, &mut color, &mut stack)?;
        }
    }
    Ok(())
}

fn dfs_spawn_cycle<'a>(
    node: SpawnNode<'a>,
    graph: &HashMap<SpawnNode<'a>, Vec<SpawnEdge<'a>>>,
    color: &mut HashMap<SpawnNode<'a>, u8>,
    stack: &mut Vec<(SpawnNode<'a>, usize)>,
) -> Result<(), String> {
    color.insert(node, 1);
    stack.push((node, 0));
    while let Some((current, next)) = stack.last_mut() {
        let Some(edge) = graph.get(current).and_then(|edges| edges.get(*next)) else {
            color.insert(*current, 2);
            stack.pop();
            continue;
        };
        *next += 1;
        if color.get(&edge.target) == Some(&1) {
            let chain: Vec<_> = stack
                .iter()
                .map(|(node, _)| *node)
                .skip_while(|node| *node != edge.target)
                .chain([edge.target])
                .take(4)
                .map(|node| match node {
                    SpawnNode::Entity(id) | SpawnNode::Clip(id) => id,
                })
                .collect();
            return Err(format!(
                "{}: unguarded spawnChild cycle detected ({})",
                edge.field_path,
                chain.join(" -> ")
            ));
        }
        if !color.contains_key(&edge.target) && graph.contains_key(&edge.target) {
            color.insert(edge.target, 1);
            stack.push((edge.target, 0));
        }
    }
    Ok(())
}

pub(super) fn action_clips(action: &BehaviorAction) -> impl Iterator<Item = (&'static str, &str)> {
    let clips = match action {
        BehaviorAction::ApproachAndInteract {
            clip,
            approach_clip,
            ..
        } => [
            Some(("clip", clip.as_str())),
            approach_clip.as_deref().map(|id| ("approachClip", id)),
        ],
        BehaviorAction::UseSocket { perform_clip, .. } => {
            [Some(("performClip", perform_clip.as_str())), None]
        }
        BehaviorAction::ApproachCursorAndReact { clip, .. }
        | BehaviorAction::PlayClipInPlace { clip }
        | BehaviorAction::EmergeFromSurface { clip, .. }
        | BehaviorAction::BurrowIntoSurface { clip, .. }
        | BehaviorAction::RestInPlace { clip, .. }
        | BehaviorAction::Carry { clip, .. } => [Some(("clip", clip.as_str())), None],
        _ => [None, None],
    };
    clips
        .into_iter()
        .flatten()
        .filter(|(_, clip)| !clip.is_empty())
}

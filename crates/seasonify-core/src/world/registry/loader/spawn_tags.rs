use super::*;

impl ContentRegistry {
    pub(super) fn compile_entity_sockets(
        &mut self,
        ent: &EntityDef,
        rig: Option<&crate::world::types::RigDef>,
    ) -> Vec<CompiledSocketDef> {
        ent.sockets
            .iter()
            .map(|s| {
                let accepts: Vec<_> = s.accepts_tags.iter().map(|t| self.tags.intern(t)).collect();
                CompiledSocketDef {
                    kind: s.kind,
                    offset_dip: s.offset_dip,
                    bone_index: s
                        .bone
                        .as_deref()
                        .and_then(|bname| rig.and_then(|r| r.bone_index(bname))),
                    capacity: s.capacity,
                    facing_right: s.facing_right,
                    accepts_mask: TagMask::from_tags(&accepts),
                }
            })
            .collect()
    }

    pub(super) fn compile_entity_lifecycle(
        &mut self,
        ent: &EntityDef,
    ) -> (Vec<CompiledStageSummary>, u8, f32) {
        let Some(lc) = &ent.lifecycle else {
            return (Vec::new(), 0, 0.0);
        };
        let stages = lc
            .stages
            .iter()
            .enumerate()
            .map(|(idx, st)| {
                let add_ids: Vec<_> = st.tags_add.iter().map(|t| self.tags.intern(t)).collect();
                let rem_ids: Vec<_> = st.tags_remove.iter().map(|t| self.tags.intern(t)).collect();
                let mut behaviors_mask = if st.behaviors_enabled.is_empty() {
                    u64::MAX
                } else {
                    0u64
                };
                for rid in &st.behaviors_enabled {
                    if let Some(pos) = ent.behaviors.iter().position(|r| r.id == *rid) {
                        behaviors_mask |= 1u64 << pos;
                    }
                }
                let anim_slots = st
                    .anim_map
                    .iter()
                    .filter_map(|(&slot, name)| self.clip_index.get(name).map(|&id| (slot, id)))
                    .collect();
                CompiledStageSummary {
                    stage_index: idx.min(u8::MAX as usize) as u8,
                    clip: st
                        .clip
                        .as_ref()
                        .and_then(|c| self.clip_index.get(c).copied()),
                    anim_slots,
                    min_sec: st.min_sec,
                    tags_add: TagMask::from_tags(&add_ids),
                    tags_remove: TagMask::from_tags(&rem_ids),
                    behaviors_mask,
                    despawn: st.despawn,
                }
            })
            .collect();
        let (max_ch, regrow) = lc.charges.map_or((0, 0.0), |c| (c.max, c.regrow_sec));
        (stages, max_ch, regrow)
    }

    pub(super) fn compile_entity_emitters(
        &self,
        ent: &EntityDef,
        rig: Option<&crate::world::types::RigDef>,
    ) -> Vec<CompiledEmitterSummary> {
        ent.emitters
            .iter()
            .map(|em| {
                let socket_index = em
                    .from_socket
                    .as_deref()
                    .and_then(|sname| ent.sockets.iter().position(|s| s.id == sname))
                    .and_then(|i| u8::try_from(i).ok());
                let bone_index = em
                    .from_bone
                    .as_deref()
                    .and_then(|bname| rig.and_then(|r| r.bone_index(bname)));
                CompiledEmitterSummary {
                    particle: self.particle_index.get(&em.particle).copied(),
                    rate_per_sec: em.rate_per_sec,
                    burst: em.burst,
                    socket_index,
                    bone_index,
                }
            })
            .collect()
    }

    pub(super) fn decrement_overridden_pack_count(&mut self, idx: usize, new_pack_id: &str) {
        let prev_pack_id = self.entities[idx].pack_id.clone();
        if self.entities[idx].in_catalog()
            && prev_pack_id != new_pack_id
            && let Some(prev_pack) = self.packs.iter_mut().find(|p| p.pack_id == prev_pack_id)
        {
            prev_pack.creature_count = prev_pack.creature_count.saturating_sub(1);
        }
    }

    pub(super) fn bind_animation_tracks(&mut self) {
        use crate::world::systems::emit_system::EntityAppearance;
        let palettes: Vec<_> = self
            .rig_list
            .iter()
            .map(|rig| EntityAppearance::rig_palettes(rig))
            .collect();
        for def in &mut self.compiled {
            let Some(id) = def.rig_id else {
                continue;
            };
            let rig = &self.rig_list[usize::from(id.0)];
            def.appearance.bind(
                &self.entities[usize::from(def.def_id.0)],
                &palettes[usize::from(id.0)],
            );
            for id in def
                .anim_slots
                .values()
                .copied()
                .chain(def.stages.iter().filter_map(|s| s.clip))
            {
                if def.track_slots.iter().any(|(bound, _)| *bound == id) {
                    continue;
                }
                let Some(clip) = self.clips.get(usize::from(id.0)) else {
                    continue;
                };
                if !clip.sprite_frames.is_empty() {
                    continue;
                }
                let slots = clip
                    .bone_tracks
                    .iter()
                    .map(|t| rig.bone_index(&t.bone).unwrap_or(u8::MAX))
                    .collect();
                def.track_slots.push((id, slots));
            }
        }
    }

    pub(super) fn prebake_all_previews(&mut self) {
        let mut painter = WinterScenePainter::new();
        for (idx, ent) in self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, ent)| ent.in_catalog())
        {
            let atlas = self.compiled[idx]
                .sprite_sheet_id
                .and_then(|sid| self.atlases.get(sid));
            if let Some(preview) = render_entity_thumbnail(&mut painter, self, atlas, ent) {
                self.previews.insert(ent.id.clone(), preview);
            }
        }
    }
}

pub(super) fn collect_spawn_tags(
    predicate: &crate::world::TriggerPredicate,
    tags: &TagInterner,
    mask: &mut TagMask,
) {
    use crate::world::TriggerPredicate;
    match predicate {
        TriggerPredicate::NearEntityWithTag { tag, .. }
        | TriggerPredicate::EntityWithTagApproaching { tag, .. } => {
            if let Some(tag) = tags.lookup(tag) {
                mask.insert_tag(tag);
            }
        }
        TriggerPredicate::Any { items } | TriggerPredicate::All { items } => {
            for item in items {
                collect_spawn_tags(item, tags, mask);
            }
        }
        TriggerPredicate::Not { inner } => collect_spawn_tags(inner, tags, mask),
        _ => {}
    }
}

pub(super) fn compile_entity_rules(
    registry: &ContentRegistry,
    ent: &EntityDef,
) -> Vec<CompiledRuleSummary> {
    use crate::world::{BehaviorAction, DropLocation};
    ent.behaviors
        .iter()
        .enumerate()
        .map(|(idx, r)| CompiledRuleSummary {
            target_mask: match &r.action {
                BehaviorAction::Carry { target_tags, .. }
                | BehaviorAction::FollowTarget { target_tags, .. } => {
                    registry.tags.mask(target_tags)
                }
                BehaviorAction::DropCarried {
                    location: DropLocation::Socket { target_tag, .. },
                } => registry.tags.mask(std::slice::from_ref(target_tag)),
                _ => TagMask::EMPTY,
            },
            gate: r
                .gate
                .as_deref()
                .and_then(|name| registry.toggle_id_for(name)),
            initial_delay_sec: r.initial_delay_sec,
            rule_index: idx.min(u8::MAX as usize) as u8,
            priority: r.priority,
            cooldown_sec: r.cooldown_sec,
            max_duration_sec: r.max_duration_sec,
            interruptible: r.interruptible,
        })
        .collect()
}

pub(crate) fn validate_tag_capacity(
    pack: &PackFileV3,
    base: &TagInterner,
) -> Result<TagInterner, String> {
    use crate::world::MAX_TAG_BITS;
    let mut tags = base.clone();
    for tag in &pack.tags {
        tags.intern(&tag.id);
    }
    for part in pack.blueprints.iter().flat_map(|bp| &bp.parts) {
        intern_slice_tags(&mut tags, &part.accepts_tags);
    }
    for cue in pack.animations.iter().flat_map(|clip| &clip.events) {
        intern_effects_tags(&mut tags, std::slice::from_ref(&cue.effect));
    }
    for ent in &pack.entities {
        intern_slice_tags(&mut tags, &ent.tags);
        intern_entity_referenced_tags(&mut tags, ent);
        for socket in &ent.sockets {
            intern_slice_tags(&mut tags, &socket.accepts_tags);
        }
        for stage in ent.lifecycle.iter().flat_map(|lc| &lc.stages) {
            intern_slice_tags(&mut tags, &stage.tags_add);
            intern_slice_tags(&mut tags, &stage.tags_remove);
        }
    }
    if tags.len() > MAX_TAG_BITS {
        return Err(format!(
            "tags: {} distinct tags exceed the limit of {MAX_TAG_BITS}",
            tags.len()
        ));
    }
    Ok(tags)
}

fn intern_entity_referenced_tags(tags: &mut crate::world::registry::TagInterner, ent: &EntityDef) {
    intern_predicate_tags(tags, &ent.spawn.when);
    if let crate::world::types::LocomotionSpec::Projectile { on_contact, .. } = &ent.locomotion {
        for t in &on_contact.target_tags {
            let _ = tags.intern(t);
        }
        intern_effects_tags(tags, &on_contact.effects);
    }
    if let Some(health) = &ent.health {
        intern_effects_tags(tags, &health.on_death);
    }
    for em in &ent.emitters {
        intern_predicate_tags(tags, &em.when);
    }
    if let Some(lc) = &ent.lifecycle {
        for st in &lc.stages {
            intern_effects_tags(tags, &st.on_enter);
            for transition in &st.next {
                intern_effects_tags(tags, &transition.effects);
            }
        }
    }
    for rule in &ent.behaviors {
        intern_predicate_tags(tags, &rule.when);
        intern_action_tags(tags, &rule.action);
        intern_effects_tags(tags, &rule.on_tick);
        intern_effects_tags(tags, &rule.on_complete);
        intern_effects_tags(tags, &rule.on_fail);
    }
}

fn intern_predicate_tags(
    tags: &mut crate::world::registry::TagInterner,
    pred: &crate::world::types::TriggerPredicate,
) {
    use crate::world::types::TriggerPredicate;
    match pred {
        TriggerPredicate::NearEntityWithTag { tag, .. }
        | TriggerPredicate::EntityWithTagApproaching { tag, .. }
        | TriggerPredicate::Carrying { tag: Some(tag) }
        | TriggerPredicate::AssemblyMissing {
            blueprint_tag: Some(tag),
        } => {
            let _ = tags.intern(tag);
        }
        TriggerPredicate::Any { items } | TriggerPredicate::All { items } => {
            for item in items {
                intern_predicate_tags(tags, item);
            }
        }
        TriggerPredicate::Not { inner } => intern_predicate_tags(tags, inner),
        _ => {}
    }
}

fn intern_action_tags(
    tags: &mut crate::world::registry::TagInterner,
    action: &crate::world::types::BehaviorAction,
) {
    use crate::world::types::BehaviorAction;
    match action {
        BehaviorAction::ApproachAndInteract { target_tag, .. }
        | BehaviorAction::DropCarried {
            location: crate::world::DropLocation::Socket { target_tag, .. },
        }
        | BehaviorAction::UseSocket { target_tag, .. } => {
            let _ = tags.intern(target_tag);
        }
        BehaviorAction::EvadeTags { threat_tags, .. } => intern_slice_tags(tags, threat_tags),
        BehaviorAction::TraverseAndClearMedium {
            sweep_debris_tags, ..
        } => intern_slice_tags(tags, sweep_debris_tags),
        BehaviorAction::Carry { target_tags, .. }
        | BehaviorAction::FireProjectile { target_tags, .. }
        | BehaviorAction::FollowTarget { target_tags, .. } => intern_slice_tags(tags, target_tags),
        BehaviorAction::DeliverPart {
            part_tags,
            to_blueprint_tag,
            ..
        } => {
            intern_slice_tags(tags, part_tags);
            let _ = tags.intern(to_blueprint_tag);
        }
        BehaviorAction::SelfAssemble { part_tags, .. } => intern_slice_tags(tags, part_tags),
        BehaviorAction::RestInPlace { wake_on, .. } => {
            for p in wake_on {
                intern_predicate_tags(tags, p);
            }
        }
        _ => {}
    }
}

fn intern_effects_tags(
    tags: &mut crate::world::registry::TagInterner,
    effects: &[crate::world::types::BehaviorEffect],
) {
    use crate::world::types::BehaviorEffect;
    for eff in effects {
        match eff {
            BehaviorEffect::AddTags { tags: list, .. }
            | BehaviorEffect::RemoveTags { tags: list, .. } => intern_slice_tags(tags, list),
            BehaviorEffect::Damage { target_tags, .. }
            | BehaviorEffect::Heal { target_tags, .. } => intern_slice_tags(tags, target_tags),
            _ => {}
        }
    }
}

fn intern_slice_tags(tags: &mut crate::world::registry::TagInterner, items: &[String]) {
    for t in items {
        let _ = tags.intern(t);
    }
}

use super::*;

impl ContentRegistry {
    pub(super) fn register_rig(&mut self, rig: crate::world::types::RigDef) {
        if let Some(&existing) = self.rig_index.get(&rig.id) {
            self.rig_list[usize::from(existing.0)] = rig.into();
        } else {
            let id = RigId(self.rig_list.len() as u16);
            self.rig_index.insert(rig.id.clone(), id);
            self.rig_list.push(rig.into());
        }
    }

    pub(super) fn register_medium(
        &mut self,
        med: crate::world::types::SurfaceMediumDef,
    ) -> MediumId {
        if let Some(&existing) = self.media_index.get(&med.id) {
            self.media_list[usize::from(existing.0)] = med;
            existing
        } else {
            let id = MediumId(self.media_list.len() as u16);
            self.media_index.insert(med.id.clone(), id);
            self.media_list.push(med);
            id
        }
    }

    pub(super) fn register_pack_world_layers(&mut self, pack: &PackFileV3, is_embedded: bool) {
        for tog in &pack.toggles {
            if is_embedded {
                self.protected_assets.insert(tog.id.clone());
            }
            if let Some(&existing) = self.toggle_index.get(&tog.id) {
                self.toggles[usize::from(existing.0)] = tog.clone();
            } else {
                let id = ToggleId(self.toggles.len() as u16);
                self.toggle_index.insert(tog.id.clone(), id);
                self.toggles.push(tog.clone());
            }
        }
        for part in &pack.particles {
            if is_embedded {
                self.protected_assets.insert(part.id.clone());
            }
            if let Some(&existing) = self.particle_index.get(&part.id) {
                self.particles[usize::from(existing.0)] = part.clone();
            } else {
                let id = ParticleId(self.particles.len() as u16);
                self.particle_index.insert(part.id.clone(), id);
                self.particles.push(part.clone());
            }
        }
        for dec in &pack.decor {
            if let Some(&existing) = self.decor_index.get(&dec.id) {
                self.decor[usize::from(existing.0)] = dec.clone();
            } else {
                let id = DecorId(self.decor.len() as u16);
                self.decor_index.insert(dec.id.clone(), id);
                self.decor.push(dec.clone());
            }
        }
        self.register_pack_atmo_weather_and_blueprints(pack, is_embedded);
    }

    pub(super) fn register_pack_atmo_weather_and_blueprints(
        &mut self,
        pack: &PackFileV3,
        is_embedded: bool,
    ) {
        for atm in &pack.atmosphere {
            if is_embedded {
                self.protected_assets.insert(atm.id.clone());
            }
            if let Some(&existing) = self.atmosphere_index.get(&atm.id) {
                self.atmosphere[usize::from(existing.0)] = atm.clone();
            } else {
                let id = AtmosphereId(self.atmosphere.len() as u16);
                self.atmosphere_index.insert(atm.id.clone(), id);
                self.atmosphere.push(atm.clone());
            }
        }
        for bp in &pack.blueprints {
            if is_embedded {
                self.protected_assets.insert(bp.id.clone());
            }
            if let Some(&existing) = self.blueprint_index.get(&bp.id) {
                self.blueprints[usize::from(existing.0)] = bp.clone();
            } else {
                let id = BlueprintId(self.blueprints.len() as u16);
                self.blueprint_index.insert(bp.id.clone(), id);
                self.blueprints.push(bp.clone());
            }
        }
        self.weather_mappings.extend(pack.weather.iter().cloned());
        self.calendar_count += pack.calendar_overlays.len();
    }

    pub(super) fn register_pack_v3(
        &mut self,
        mut pack: PackFileV3,
        origin: PackOrigin,
        packs_dir: Option<&Path>,
    ) {
        let is_embedded = origin == PackOrigin::Embedded;
        let index = *self
            .pack_indices
            .entry(pack.pack_id.clone())
            .or_insert_with(|| {
                let index = PackIndex(self.pack_metadata.len() as u16);
                self.pack_metadata.push(super::super::PackMetadata {
                    pack_id: pack.pack_id.clone(),
                    names: pack.names.clone(),
                    toggles: Vec::new(),
                    version: pack.version.clone(),
                    kind: pack.kind,
                    built_in: is_embedded,
                });
                self.pack_dirs.push(packs_dir.map(Path::to_path_buf));
                index
            });
        for def in &mut pack.toggles {
            def.pack_index = index;
        }
        for def in &mut pack.particles {
            def.pack_index = index;
        }
        for def in &mut pack.weather {
            def.pack_index = index;
        }
        for def in &mut pack.surface_media {
            def.pack_index = index;
        }
        for def in &mut pack.decor {
            def.pack_index = index;
        }
        for def in &mut pack.atmosphere {
            def.pack_index = index;
        }
        if let Some(dir) = packs_dir {
            self.bind_pack_sprites(&pack, dir);
        }
        self.register_pack_world_layers(&pack, is_embedded);
        self.register_pack_shared_assets(
            pack.rigs,
            pack.animations,
            pack.surface_media,
            is_embedded,
        );

        let mut added_count = 0usize;
        for mut ent in pack.entities {
            let visible = ent.in_catalog();
            ent.pack_id.clone_from(&pack.pack_id);
            self.register_entity(ent, index, packs_dir);
            if visible {
                added_count += 1;
            }
        }
        if is_embedded && added_count == 0 {
            return;
        }
        let summary = FaunaPackSummary {
            pack_id: pack.pack_id.trim().into(),
            names: pack.names,
            version: pack.version.trim().into(),
            built_in: is_embedded,
            regions: pack.regions,
            seasons: pack.seasons,
            creature_count: added_count,
        };
        if let Some(slot) = self.packs.iter_mut().find(|p| p.pack_id == summary.pack_id) {
            *slot = summary;
        } else {
            self.packs.push(summary);
        }
    }

    pub(super) fn bind_pack_sprites(&mut self, pack: &PackFileV3, dir: &Path) {
        for def in &pack.particles {
            self.particle_atlases.remove(&def.id);
            if let crate::world::ParticleShapeSpec::Sprite { sheet, .. } = &def.shape
                && let Some(atlas) = self.atlases.pack_sprite(dir, sheet)
            {
                self.particle_atlases.insert(def.id.clone(), atlas.id);
            }
        }
        for def in &pack.surface_media {
            if self.protected_assets.contains(&def.id) {
                continue;
            }
            self.medium_atlases.remove(&def.id);
            if let Some(sheet) = &def.sprite
                && let Some(atlas) = self.atlases.pack_sprite(dir, sheet)
            {
                self.medium_atlases.insert(def.id.clone(), atlas.id);
            }
        }
    }

    pub(super) fn register_pack_shared_assets(
        &mut self,
        rigs: Vec<crate::world::types::RigDef>,
        animations: Vec<crate::world::types::AnimationClip>,
        surface_media: Vec<crate::world::types::SurfaceMediumDef>,
        is_embedded: bool,
    ) {
        for rig in rigs {
            if is_embedded {
                self.protected_assets.insert(rig.id.clone());
                self.register_rig(rig);
            } else if !self.protected_assets.contains(&rig.id) {
                self.register_rig(rig);
            }
        }
        for clip in animations {
            if is_embedded {
                self.protected_assets.insert(clip.id.clone());
                self.register_clip(clip);
            } else if !self.protected_assets.contains(&clip.id) {
                self.register_clip(clip);
            }
        }
        for med in surface_media {
            if is_embedded {
                self.protected_assets.insert(med.id.clone());
                let short = med.id.split_once('.').map(|(_, short)| short.to_owned());
                let id = self.register_medium(med);
                if let Some(short) = short {
                    self.protected_assets.insert(short.clone());
                    self.media_index.entry(short).or_insert(id);
                }
            } else if !self.protected_assets.contains(&med.id) {
                self.register_medium(med);
            }
        }
    }

    pub(super) fn register_entity(
        &mut self,
        ent: EntityDef,
        pack_index: PackIndex,
        packs_dir: Option<&Path>,
    ) {
        let sprite_sheet_id = match &ent.visual {
            VisualAssetRef::ProceduralRig { .. } => None,
            VisualAssetRef::SpriteSheet { sheet_path, .. } => packs_dir
                .and_then(|dir| self.atlases.pack_sprite(dir, sheet_path))
                .map(|atlas| atlas.id),
        };
        let target_idx = self
            .entity_index
            .get(&ent.id)
            .copied()
            .unwrap_or(self.entities.len());
        let compiled_def = self.compile_entity_def(
            EntityDefId(target_idx as u16),
            pack_index,
            &ent,
            sprite_sheet_id,
        );

        for alias in &ent.aliases {
            self.alias_index
                .insert(alias.trim().to_ascii_lowercase(), target_idx);
        }
        if target_idx < self.entities.len() {
            self.decrement_overridden_pack_count(target_idx, &ent.pack_id);
            self.compiled[target_idx] = compiled_def;
            self.entities[target_idx] = ent;
        } else {
            self.entity_index.insert(ent.id.clone(), target_idx);
            self.compiled.push(compiled_def);
            self.entities.push(ent);
        }
    }

    pub(super) fn compile_entity_def(
        &mut self,
        def_id: EntityDefId,
        pack_index: PackIndex,
        ent: &EntityDef,
        sprite_sheet_id: Option<crate::world::types::SpriteSheetId>,
    ) -> CompiledEntityDef {
        let tag_ids: Vec<_> = ent
            .tags
            .iter()
            .map(|t| self.tags.intern(t))
            .filter(|&id| id != TagInterner::CARRIED)
            .collect();
        let tag_mask = TagMask::from_tags(&tag_ids);
        let flags = entity_flags(ent);
        let (rig_id, attachment_rig_id, equip_label) = self.resolve_entity_rig_metadata(ent);
        let rig_ref = rig_id.and_then(|id| self.shared_rig(id)).cloned();
        let anim_slots = ent
            .anim_map
            .iter()
            .filter_map(|(&slot, clip_name)| self.clip_index.get(clip_name).map(|&cid| (slot, cid)))
            .collect();
        let sockets = self.compile_entity_sockets(ent, rig_ref.as_deref());
        let behaviors = compile_entity_rules(self, ent);
        let (stages, max_charges, charge_regrow_sec) = self.compile_entity_lifecycle(ent);
        let emitters = self.compile_entity_emitters(ent, rig_ref.as_deref());

        CompiledEntityDef {
            def_id,
            pack_index,
            seed_key: entity_seed_key(&ent.id),
            gate: ent
                .gate
                .as_ref()
                .and_then(|g| self.toggle_index.get(g).copied()),
            category: ent.category,
            flocking: self
                .tags
                .lookup("flocking")
                .is_some_and(|tag| tag_mask.contains_tag(tag)),
            tags: tag_ids,
            tag_mask,
            size_dip: ent.size_dip,
            scale_range: ent.scale_range,
            genome_ranges: ent.genome_ranges,
            z_layer: ent.z_layer,
            flags,
            spawn_count: ent.spawn.count,
            locomotion: ent.locomotion.clone(),
            sockets,
            behaviors,
            stages,
            max_charges,
            charge_regrow_sec,
            max_hp: ent.health.as_ref().map(|h| h.max),
            hp_regen_per_sec: ent.health.as_ref().map_or(0.0, |h| h.regen_per_sec),
            blueprint_id: ent
                .blueprint
                .as_ref()
                .and_then(|bp| self.blueprint_index.get(bp).copied()),
            emitters,
            rig_id,
            attachment_rig_id,
            equip_label,
            appearance: crate::world::systems::emit_system::EntityAppearance::new(ent),
            anim_slots,
            track_slots: Vec::new(),
            sprite_sheet_id,
        }
    }

    fn resolve_entity_rig_metadata(
        &self,
        ent: &EntityDef,
    ) -> (Option<RigId>, Option<RigId>, Option<std::sync::Arc<str>>) {
        let rig_id = match &ent.visual {
            VisualAssetRef::ProceduralRig { rig_id, .. } => self.rig_index.get(rig_id).copied(),
            VisualAssetRef::SpriteSheet { .. } => None,
        };
        let attachment_rig_id = match &ent.visual {
            VisualAssetRef::SpriteSheet {
                attachment_rig_id: Some(rid),
                ..
            } => self.rig_index.get(rid).copied(),
            _ => None,
        };
        let equip_label = ent
            .tags
            .iter()
            .find_map(|tag| tag.strip_prefix("equip:"))
            .filter(|label| !label.is_empty())
            .map(std::sync::Arc::<str>::from);
        (rig_id, attachment_rig_id, equip_label)
    }
}

fn entity_flags(ent: &EntityDef) -> EntityFlags {
    let mut flags = EntityFlags::NONE;
    if ent.flags.evictable
        || matches!(
            ent.locomotion,
            crate::world::LocomotionSpec::Projectile { .. }
        )
    {
        flags.insert(EntityFlags::EVICTABLE);
    }
    if ent.flags.persistent {
        flags.insert(EntityFlags::PERSISTENT);
    }
    if ent.behaviors.is_empty() {
        flags.insert(EntityFlags::NO_BRAIN);
    }
    flags
}

fn entity_seed_key(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

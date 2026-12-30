use super::*;

impl ContentRegistry {
    pub(crate) fn category_filter<'a>(
        &self,
        scene: &'a crate::config::EditablePreset,
        category: EntityCategory,
        exclusive: Option<PackIndex>,
    ) -> Option<&'a [String]> {
        let ids = scene.category_filter(category)?;
        if exclusive.is_some()
            && !ids.is_empty()
            && !ids.iter().any(|id| {
                self.compiled_for(id)
                    .is_some_and(|c| c.category == category && Some(c.pack_index) == exclusive)
            })
        {
            return None;
        }
        Some(ids)
    }

    pub(crate) fn selected_vehicle(
        &self,
        scene: &crate::config::EditablePreset,
        season: crate::packs::SeasonId,
        scope: &ActiveWorldScope,
    ) -> Option<&EntityDef> {
        if !scene.layers.taskbar_cleaner {
            return None;
        }
        match self.category_filter(scene, EntityCategory::Vehicle, scope.exclusive) {
            None => self
                .entities()
                .iter()
                .zip(&self.compiled)
                .find(|(def, compiled)| {
                    self.is_taskbar_cleaner(def)
                        && self.pack_entities_active(compiled.pack_index, scope)
                        && !def.spawn.explicit_only
                        && (def.seasons.is_empty() || def.seasons.contains(&season))
                })
                .map(|(def, _)| def),
            Some(ids) => ids
                .iter()
                .rev()
                .filter_map(|id| self.compiled_for(id))
                .find(|def| {
                    def.category == EntityCategory::Vehicle
                        && self.pack_entities_active(def.pack_index, scope)
                })
                .and_then(|def| self.entity_by_id(def.def_id)),
        }
    }

    pub fn surface_media(&self) -> impl Iterator<Item = (MediumId, &SurfaceMediumDef)> {
        self.media_list
            .iter()
            .enumerate()
            .map(|(i, def)| (MediumId(i as u16), def))
    }

    pub fn entities(&self) -> &[EntityDef] {
        &self.entities
    }

    pub fn compiled(&self) -> &[CompiledEntityDef] {
        &self.compiled
    }

    pub fn tags(&self) -> &TagInterner {
        &self.tags
    }

    pub fn clip(&self, id: ClipId) -> Option<&AnimationClip> {
        self.clips.get(usize::from(id.0))
    }

    pub fn clip_by_name(&self, name: &str) -> Option<(ClipId, &AnimationClip)> {
        let &cid = self.clip_index.get(name)?;
        self.clip(cid).map(|c| (cid, c))
    }

    pub fn surface_medium(&self, id: &str) -> Option<&SurfaceMediumDef> {
        self.medium_by_id(self.medium_id_for(id)?)
    }

    pub fn get_entity(&self, id: &str) -> Option<&EntityDef> {
        let idx = self.resolve_entity_slot_index(id)?;
        self.entities.get(idx)
    }

    pub fn rig(&self, rig_id: &str) -> Option<&RigDef> {
        self.rig_by_id(*self.rig_index.get(rig_id)?)
    }

    pub fn rig_by_id(&self, id: RigId) -> Option<&RigDef> {
        self.shared_rig(id).map(Arc::as_ref)
    }

    pub(crate) fn shared_rig(&self, id: RigId) -> Option<&Arc<RigDef>> {
        self.rig_list.get(usize::from(id.0))
    }

    pub fn resolve_active_birds(
        &self,
        region_code: &str,
        season: SeasonId,
        manual_ids: &[String],
    ) -> Vec<String> {
        if let Some(manual) = self.resolve_manual_bird_ids(manual_ids, &ActiveWorldScope::default())
        {
            return manual;
        }
        self.auto_bird_ids(region_code, season, &ActiveWorldScope::default())
    }

    pub(crate) fn auto_bird_ids(
        &self,
        region_code: &str,
        season: SeasonId,
        scope: &ActiveWorldScope,
    ) -> Vec<String> {
        let reg_up = region_code.trim().to_ascii_uppercase();
        let mut specific: Vec<&EntityDef> = Vec::new();
        let mut global: Vec<&EntityDef> = Vec::new();
        let birds = self
            .entities
            .iter()
            .zip(&self.compiled)
            .filter(|(_, c)| {
                c.category == EntityCategory::Bird && self.pack_entities_active(c.pack_index, scope)
            })
            .map(|(ent, _)| ent);
        for ent in birds.clone() {
            if !(ent.seasons.contains(&season)
                || scope.exclusive.is_some() && ent.seasons.is_empty())
            {
                continue;
            }
            if ent
                .regions
                .iter()
                .any(|r| r != "*" && r.eq_ignore_ascii_case(&reg_up))
            {
                specific.push(ent);
            } else if ent.regions.iter().any(|r| r == "*")
                || (scope.exclusive.is_some() && ent.regions.is_empty())
            {
                global.push(ent);
            }
        }
        specific.sort_by_key(|ent| {
            let pos = ent
                .regions
                .iter()
                .position(|r| r.eq_ignore_ascii_case(&reg_up))
                .unwrap_or(99);
            (pos != 0, pos > 2)
        });
        specific.extend(global);
        if !specific.is_empty() {
            return specific.into_iter().map(|e| e.id.clone()).collect();
        }
        birds.map(|e| e.id.clone()).collect()
    }

    pub(crate) fn resolve_manual_bird_ids(
        &self,
        manual_ids: &[String],
        scope: &ActiveWorldScope,
    ) -> Option<Vec<String>> {
        if manual_ids.is_empty() {
            return None;
        }
        let mut chosen = Vec::new();
        for raw in manual_ids {
            if let Some(idx) = self.resolve_entity_slot_index(raw)
                && self.entities[idx].category == EntityCategory::Bird
                && self.pack_entities_active(self.compiled[idx].pack_index, scope)
                && !chosen.contains(&self.entities[idx].id)
            {
                chosen.push(self.entities[idx].id.clone());
            }
        }
        (!chosen.is_empty()).then_some(chosen)
    }

    pub fn catalog_summaries(&self) -> &[CatalogItemSummary] {
        &self.catalog
    }

    pub(super) fn build_catalog(&self) -> Vec<CatalogItemSummary> {
        let mut bytes = serde_json::to_vec(&(&[] as &[CatalogItemSummary], &self.packs))
            .map_or(usize::MAX, |v| v.len());
        let builtins: HashSet<_> = self
            .packs
            .iter()
            .filter(|p| p.built_in)
            .map(|p| p.pack_id.as_str())
            .collect();
        let mut summaries = Vec::new();
        let entries = [true, false].into_iter().flat_map(|built_in| {
            let ids = &builtins;
            self.entities
                .iter()
                .filter(move |e| e.in_catalog() && ids.contains(e.pack_id.as_str()) == built_in)
                .map(move |e| (e, built_in))
        });
        for (e, built_in) in entries {
            let entry = CatalogItemSummary {
                id: e.id.clone(),
                pack_id: e.pack_id.clone(),
                category: e.category,
                names: e.names.clone(),
                region_labels: e.region_labels.clone(),
                regions: e.regions.clone(),
                seasons: e.seasons.clone(),
                tags: e.tags.clone(),
                built_in,
            };
            let size = serde_json::to_vec(&entry).map_or(usize::MAX, |v| v.len());
            let next = bytes
                .saturating_add(size)
                .saturating_add(usize::from(!summaries.is_empty()));
            if !built_in && next > MAX_CATALOG_WIRE_BYTES {
                break;
            }
            summaries.push(entry);
            bytes = next;
        }
        summaries
    }

    pub fn get_previews_batch(&self, entity_ids: &[String]) -> Vec<EntityPreviewData> {
        let mut out = Vec::with_capacity(entity_ids.len().min(MAX_PREVIEW_BATCH_IDS));
        for raw_id in entity_ids.iter().take(MAX_PREVIEW_BATCH_IDS) {
            if let Some(idx) = self.resolve_entity_slot_index(raw_id)
                && let Some(prev) = self.previews.get(&self.entities[idx].id)
            {
                out.push(prev.clone());
            }
        }
        out
    }
}

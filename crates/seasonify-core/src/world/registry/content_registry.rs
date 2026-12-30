use super::*;

#[derive(Debug, Clone)]
pub struct ContentRegistry {
    pub(super) pack_metadata: Vec<PackMetadata>,
    pub(super) pack_dirs: Vec<Option<std::path::PathBuf>>,
    pub(super) pack_indices: HashMap<String, PackIndex>,
    pub(crate) preview_world: Option<PackIndex>,
    pub(crate) spawn_query_tags: TagMask,
    pub(crate) tags: TagInterner,
    pub(crate) toggles: Vec<PackToggleDef>,
    pub(crate) toggle_index: HashMap<String, ToggleId>,
    pub(crate) particles: Vec<ParticleDef>,
    pub(crate) particle_index: HashMap<String, ParticleId>,
    pub(super) particle_atlases: HashMap<String, SpriteSheetId>,
    pub(super) medium_atlases: HashMap<String, SpriteSheetId>,
    pub(super) catalog: Vec<CatalogItemSummary>,
    pub(crate) weather_mappings: Vec<WeatherMappingDef>,
    pub(super) calendar_count: usize,
    pub(crate) decor: Vec<DecorDef>,
    pub(crate) decor_styles: Vec<crate::render::DecorAppearance>,
    pub(crate) compiled_media: Vec<CompiledSurfaceMedium>,
    pub(crate) decor_index: HashMap<String, DecorId>,
    pub(crate) atmosphere: Vec<AtmosphereLayerDef>,
    pub(crate) atmosphere_index: HashMap<String, AtmosphereId>,
    pub(crate) atmosphere_routes: atmosphere::AtmosphereRoutes,
    pub(crate) blueprints: Vec<BlueprintDef>,
    pub(crate) blueprint_index: HashMap<String, BlueprintId>,
    pub(crate) clips: Vec<AnimationClip>,
    pub(crate) clip_index: HashMap<String, ClipId>,
    pub(crate) rig_list: Vec<Arc<RigDef>>,
    pub(crate) rig_index: HashMap<String, RigId>,
    pub(crate) atlases: SpriteAtlasStore,
    pub(crate) media_list: Vec<SurfaceMediumDef>,
    pub(crate) media_index: HashMap<String, MediumId>,
    pub(crate) protected_assets: HashSet<String>,
    pub(crate) packs: Vec<FaunaPackSummary>,
    pub(crate) entities: Vec<EntityDef>,
    pub(crate) compiled: Vec<CompiledEntityDef>,
    pub(crate) entity_index: HashMap<String, usize>,
    pub(crate) alias_index: HashMap<String, usize>,
    pub(crate) previews: HashMap<String, EntityPreviewData>,
}

impl Default for ContentRegistry {
    fn default() -> Self {
        Self::with_built_ins()
    }
}

impl ContentRegistry {
    pub fn pack_details(&self) -> &[PackMetadata] {
        &self.pack_metadata
    }

    pub(crate) fn pack_indices(&self) -> impl ExactSizeIterator<Item = PackIndex> {
        (0..self.pack_metadata.len()).map(|i| PackIndex(i as u16))
    }

    pub fn pack_metadata(&self, index: PackIndex) -> Option<&PackMetadata> {
        self.pack_metadata.get(usize::from(index.0))
    }

    pub fn world_packs(&self) -> impl Iterator<Item = &PackMetadata> {
        self.pack_metadata
            .iter()
            .filter(|pack| pack.kind == PackKind::World)
    }

    pub fn resolve_world_pack(&self, id: &str) -> Option<PackIndex> {
        let index = *self.pack_indices.get(id)?;
        (self.pack_metadata(index)?.kind == PackKind::World).then_some(index)
    }

    pub fn is_world_pack(&self, id: &str) -> bool {
        self.resolve_world_pack(id).is_some()
    }

    pub fn resolve_exclusive_pack(&self, id: &str) -> Option<PackIndex> {
        self.pack_indices.get(id).copied()
    }

    pub fn is_exclusive_pack_selectable(&self, id: &str) -> bool {
        self.resolve_exclusive_pack(id).is_some()
    }

    pub(crate) fn pack_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        if scope.composed {
            return self.pack_toggles_active(owner, scope);
        }
        self.pack_active_legacy(owner, scope)
    }

    pub(super) fn pack_active_legacy(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        if let Some(selected) = scope.exclusive {
            return owner == selected;
        }
        !scope
            .disabled
            .get(usize::from(owner.0))
            .copied()
            .unwrap_or(false)
            && self
                .pack_metadata(owner)
                .is_some_and(|p| p.built_in || p.kind == PackKind::Addon)
    }

    pub(super) fn capability_flag(
        &self,
        flags: &[bool],
        owner: PackIndex,
        scope: &ActiveWorldScope,
    ) -> bool {
        if !scope.composed {
            return self.pack_active_legacy(owner, scope);
        }
        flags.get(usize::from(owner.0)).copied().unwrap_or(false)
    }

    pub(crate) fn pack_entities_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        self.capability_flag(&scope.entity_packs, owner, scope)
    }

    pub(crate) fn pack_weather_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        self.capability_flag(&scope.weather_packs, owner, scope)
    }

    pub(crate) fn pack_atmosphere_active(
        &self,
        owner: PackIndex,
        scope: &ActiveWorldScope,
    ) -> bool {
        self.capability_flag(&scope.atmosphere_packs, owner, scope)
    }

    pub(crate) fn pack_surface_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        self.capability_flag(&scope.surface_packs, owner, scope)
    }

    pub(crate) fn pack_decor_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        self.capability_flag(&scope.decor_packs, owner, scope)
    }

    pub(crate) fn pack_particles_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        if !scope.composed {
            return self.pack_active_legacy(owner, scope);
        }
        let i = usize::from(owner.0);
        scope.entity_packs.get(i).copied().unwrap_or(false)
            || scope.weather_packs.get(i).copied().unwrap_or(false)
            || scope.surface_packs.get(i).copied().unwrap_or(false)
    }

    pub(crate) fn pack_toggles_active(&self, owner: PackIndex, scope: &ActiveWorldScope) -> bool {
        self.capability_flag(&scope.toggle_packs, owner, scope)
    }

    pub fn with_built_ins() -> Self {
        Self::build_from_packs(Vec::new(), None, &mut Vec::new())
    }

    pub fn load_with_dir(packs_dir: &Path) -> (Self, Vec<String>) {
        Self::load_with_dir_atomic(packs_dir, &mut HashMap::new())
    }

    pub fn load_with_dir_atomic(
        packs_dir: &Path,
        last_good_packs: &mut HashMap<std::path::PathBuf, CachedPack>,
    ) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let reg = Self::load_disk_packs(packs_dir, last_good_packs, None, &mut warnings);
        loader::cap_pack_warnings(&mut warnings);
        (reg, warnings)
    }

    pub fn load_preview_file(path: &Path) -> Result<(Self, String), String> {
        let directory = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let raw = loader::read_bounded_utf8_pack_file(path, MAX_PACK_FILE_BYTES)?;
        let builtin = Self::with_built_ins();
        let base = builtin.known_content_index();
        if loader::embedded_source(&raw) {
            let (pack, _) = validator::parse_and_validate_pack_v3(&raw, &base)?;
            return Ok((builtin, pack.pack_id));
        }
        let (pack, _) = validator::parse_external_pack_json(&raw, &base)?;
        let id = pack.pack_id.clone();
        let (mut reg, warnings) = Self::load_with_dir_and_extra(directory, pack);
        if !reg.packs.iter().any(|summary| summary.pack_id == id) {
            return Err(format!(
                "pack '{id}' failed to load: {}",
                warnings.join(", ")
            ));
        }
        reg.preview_world = reg.resolve_world_pack(&id);
        Ok((reg, id))
    }

    pub fn load_with_dir_and_extra(
        packs_dir: &Path,
        extra_pack: PackFileV3,
    ) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let reg = Self::load_disk_packs(
            packs_dir,
            &mut HashMap::new(),
            Some(extra_pack),
            &mut warnings,
        );
        loader::cap_pack_warnings(&mut warnings);
        (reg, warnings)
    }

    pub fn parse_pack_v3_json(raw: &str) -> Result<PackFileV3, String> {
        let builtin = Self::with_built_ins();
        validator::parse_external_pack_json(raw, &builtin.known_content_index()).map(|(p, _)| p)
    }

    pub fn stats(&self) -> ContentRegistryStats {
        ContentRegistryStats {
            packs_loaded: self.packs.len(),
            entities_total: self.entities.len(),
            clips_total: self.clips.len(),
            tags_interned: self.tags.len(),
            prebaked_previews: self.previews.len(),
            atlases_loaded: self.atlases.len(),
        }
    }

    pub(super) fn resolve_entity_slot_index(&self, entity_id: &str) -> Option<usize> {
        resolve_entity(
            entity_id,
            |id| self.entity_index.get(id).copied(),
            |id| self.alias_index.get(id).copied(),
        )
    }

    pub fn atlas(&self, id: SpriteSheetId) -> Option<&DecodedAtlas> {
        self.atlases.get(id)
    }

    pub fn toggles(&self) -> &[PackToggleDef] {
        &self.toggles
    }

    pub fn particles(&self) -> &[ParticleDef] {
        &self.particles
    }

    pub(crate) fn pack_sprite(&self, dir: &Path, sheet: &str) -> Option<&DecodedAtlas> {
        self.atlases.pack_sprite(dir, sheet)
    }

    pub(crate) fn particle_atlas(&self, name: &str) -> Option<&DecodedAtlas> {
        self.atlas(*self.particle_atlases.get(name)?)
    }

    pub(crate) fn medium_atlas(&self, name: &str) -> Option<&DecodedAtlas> {
        self.atlas(*self.medium_atlases.get(name)?)
    }

    pub(crate) fn shared_rig_named(&self, name: &str) -> Option<&Arc<RigDef>> {
        self.shared_rig(*self.rig_index.get(name)?)
    }

    pub fn weather_mappings(&self) -> &[WeatherMappingDef] {
        &self.weather_mappings
    }

    pub fn decor_id_for(&self, name: &str) -> Option<DecorId> {
        self.decor_index.get(name).copied()
    }

    pub fn decor_defs(&self) -> &[DecorDef] {
        &self.decor
    }

    pub fn atmosphere_layers(&self) -> &[AtmosphereLayerDef] {
        &self.atmosphere
    }

    pub fn blueprints(&self) -> &[BlueprintDef] {
        &self.blueprints
    }

    pub fn blueprint(&self, id: BlueprintId) -> Option<&BlueprintDef> {
        self.blueprints.get(usize::from(id.0))
    }

    pub fn blueprint_by_name(&self, id: &str) -> Option<(BlueprintId, &BlueprintDef)> {
        let &bid = self.blueprint_index.get(id)?;
        self.blueprint(bid).map(|b| (bid, b))
    }

    pub fn compiled_for(&self, entity_id: &str) -> Option<&CompiledEntityDef> {
        let idx = self.resolve_entity_slot_index(entity_id)?;
        self.compiled.get(idx)
    }

    pub fn def_id_for(&self, entity_id: &str) -> Option<EntityDefId> {
        let idx = self.resolve_entity_slot_index(entity_id)?;
        u16::try_from(idx).ok().map(EntityDefId)
    }

    pub fn entity_by_id(&self, id: EntityDefId) -> Option<&EntityDef> {
        self.entities.get(usize::from(id.0))
    }

    pub fn compiled_by_id(&self, id: EntityDefId) -> Option<&CompiledEntityDef> {
        self.compiled.get(usize::from(id.0))
    }

    pub fn particle_id_for(&self, name: &str) -> Option<ParticleId> {
        self.particle_index.get(name).copied()
    }

    pub fn particle_by_id(&self, id: ParticleId) -> Option<&ParticleDef> {
        self.particles.get(usize::from(id.0))
    }

    pub fn medium_id_for(&self, name: &str) -> Option<MediumId> {
        self.media_index.get(name).copied()
    }

    pub fn medium_by_id(&self, id: MediumId) -> Option<&SurfaceMediumDef> {
        self.media_list.get(usize::from(id.0))
    }

    pub fn toggle_id_for(&self, name: &str) -> Option<ToggleId> {
        self.toggle_index.get(name).copied()
    }

    pub fn particle_def(&self, name: &str) -> Option<&ParticleDef> {
        self.particle_id_for(name)
            .and_then(|id| self.particle_by_id(id))
    }

    pub fn pack_summaries(&self) -> &[FaunaPackSummary] {
        &self.packs
    }

    pub fn legacy_layer_for(&self, def: &EntityDef) -> Option<&str> {
        let gate = self.toggle_id_for(def.gate.as_deref()?)?;
        self.toggles
            .get(usize::from(gate.0))?
            .legacy_layer_field
            .as_deref()
    }

    pub(crate) fn is_taskbar_cleaner(&self, def: &EntityDef) -> bool {
        def.category == EntityCategory::Vehicle
            && self.legacy_layer_for(def) == Some("taskbarCleaner")
    }
}

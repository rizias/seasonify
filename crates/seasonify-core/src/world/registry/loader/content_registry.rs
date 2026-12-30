use super::*;

impl ContentRegistry {
    pub(crate) fn load_disk_packs(
        dir: &Path,
        last_good: &mut HashMap<PathBuf, CachedPack>,
        extra: Option<PackFileV3>,
        warnings: &mut Vec<String>,
    ) -> Self {
        let mut reg = Self::seeded(warnings);
        let mut known = reg.known_content_index();
        let mut loaded = HashSet::new();
        let mut pending = Vec::new();
        let files = collect_sorted_pack_files(dir, ".pack.json");
        for (scanned, path) in files.iter().enumerate() {
            if scanned >= MAX_SCANNED_PACK_FILES {
                warnings.push(format!(
                    "packs/: pack file scan limit reached ({MAX_SCANNED_PACK_FILES})"
                ));
                break;
            }
            if loaded.len() >= MAX_EXTERNAL_PACKS {
                warnings.push(format!(
                    "packs/: external pack limit reached ({MAX_EXTERNAL_PACKS})"
                ));
                break;
            }
            let pack_dir = path.parent().unwrap_or(dir);
            let candidate = read_bounded_utf8_pack_file(path, MAX_PACK_FILE_BYTES)
                .and_then(|raw| parse_external_pack_json(&raw, &known))
                .and_then(|(pack, _)| reg.merge_disk_pack(pack, pack_dir));
            match candidate {
                Ok(updated) => {
                    known.absorb_pack(&updated.pack);
                    pending.push((path.clone(), updated));
                }
                Err(err) => {
                    let rel = path.strip_prefix(dir).unwrap_or(path);
                    let name = rel.to_string_lossy();
                    let name = preview(&name);
                    warnings.push(bounded_error(format!("packs/{name}: {err}")));
                    let Some(prev) = last_good.get_mut(path) else {
                        continue;
                    };
                    if let Err(err) = reg.register_cached_pack(prev, pack_dir) {
                        warnings.push(bounded_error(format!("packs/{name}: cached pack incompatible with new definitions ({err}), restoring previous set")));
                        drop(pending);
                        drop(reg);
                        return Self::restore_cached_set(dir, last_good, warnings);
                    }
                    known.absorb_pack(&prev.pack);
                }
            }
            loaded.insert(path);
        }
        last_good.retain(|path, _| loaded.contains(path));
        last_good.extend(pending);
        if let Some(pack) = extra
            && !reg.packs.iter().any(|p| p.pack_id == pack.pack_id)
            && let Err(err) = super::super::validator::validate_pack_v3(&pack, &known)
                .and_then(|()| reg.merge_disk_pack(pack, dir))
        {
            warnings.push(bounded_error(err));
        }
        reg.finish(Some(dir))
    }

    pub(super) fn restore_cached_set(
        dir: &Path,
        last_good: &mut HashMap<PathBuf, CachedPack>,
        warnings: &mut Vec<String>,
    ) -> Self {
        let mut reg = Self::seeded(warnings);
        let mut prior: Vec<_> = last_good.iter_mut().collect();
        prior.sort_unstable_by_key(|(path, _)| *path);
        for (path, prev) in prior.into_iter().take(MAX_EXTERNAL_PACKS) {
            let pack_dir = path.parent().unwrap_or(dir);
            if let Err(err) = reg.register_cached_pack(prev, pack_dir) {
                warnings.push(bounded_error(format!(
                    "{}: cannot restore previous pack: {err}",
                    preview(&path.to_string_lossy())
                )));
            }
        }
        reg.finish(Some(dir))
    }

    pub(crate) fn default_pack_selection() -> (String, Vec<String>) {
        core_metadata()
            .map(|metadata| {
                let defaults = &metadata.preference_defaults;
                (
                    defaults.flora_pack_id.clone(),
                    defaults.active_calendar_ids.clone(),
                )
            })
            .unwrap_or_default()
    }

    pub(crate) fn new_empty() -> Self {
        Self {
            pack_metadata: Vec::new(),
            pack_dirs: Vec::new(),
            pack_indices: HashMap::new(),
            preview_world: None,
            tags: TagInterner::for_world(),
            spawn_query_tags: TagMask::EMPTY,
            toggles: Vec::new(),
            toggle_index: HashMap::new(),
            particles: Vec::new(),
            particle_index: HashMap::new(),
            particle_atlases: HashMap::new(),
            medium_atlases: HashMap::new(),
            catalog: Vec::new(),
            weather_mappings: Vec::new(),
            calendar_count: 0,
            decor: Vec::new(),
            decor_index: HashMap::new(),
            decor_styles: Vec::new(),
            compiled_media: Vec::new(),
            atmosphere: Vec::new(),
            atmosphere_index: HashMap::new(),
            atmosphere_routes: super::super::atmosphere::AtmosphereRoutes::default(),
            blueprints: Vec::new(),
            blueprint_index: HashMap::new(),
            clips: Vec::new(),
            clip_index: HashMap::new(),
            rig_list: Vec::new(),
            rig_index: HashMap::new(),
            atlases: SpriteAtlasStore::new(),
            media_list: Vec::new(),
            media_index: HashMap::new(),
            protected_assets: HashSet::new(),
            packs: Vec::new(),
            entities: Vec::new(),
            compiled: Vec::new(),
            entity_index: HashMap::new(),
            alias_index: HashMap::new(),
            previews: HashMap::new(),
        }
    }

    pub(crate) fn build_from_packs(
        extra_packs: Vec<PackFileV3>,
        packs_dir: Option<&Path>,
        warnings: &mut Vec<String>,
    ) -> Self {
        let mut reg = Self::seeded(warnings);
        for pack in extra_packs {
            let result = if let Some(dir) = packs_dir {
                reg.merge_disk_pack(pack, dir).map(|_| ())
            } else {
                reg.register_without_sprites(pack, PackOrigin::ExternalDisk)
            };
            if let Err(err) = result {
                warnings.push(bounded_error(err));
            }
        }
        reg.finish(packs_dir)
    }

    #[cfg(test)]
    pub(crate) fn isolated_pack(raw: &str) -> Result<Self, String> {
        let mut reg = Self::new_empty();
        let (pack, _) =
            super::super::validator::parse_and_validate_pack_v3(raw, &reg.known_content_index())?;
        reg.register_without_sprites(pack, PackOrigin::ExternalDisk)?;
        Ok(reg.finish(None))
    }

    pub(super) fn seeded(warnings: &mut Vec<String>) -> Self {
        let mut reg = Self::new_empty();
        reg.seed_builtin_assets_and_packs(warnings);
        reg
    }

    pub(super) fn finish(mut self, packs_dir: Option<&Path>) -> Self {
        use crate::render::{CoverVisual, RenderThemeId};
        for toggle in &self.toggles {
            self.pack_metadata[usize::from(toggle.pack_index.0)]
                .toggles
                .push(crate::world::PackToggleSummary {
                    id: toggle.id.clone(),
                    names: toggle.names.clone(),
                    default: toggle.default,
                    legacy_layer_field: toggle.legacy_layer_field.clone(),
                });
        }
        self.atmosphere_routes = super::super::atmosphere::AtmosphereRoutes::compile(&self);
        self.compiled_media = self
            .media_list
            .iter()
            .map(|def| {
                let drag = def.on_window_drag.as_ref();
                super::super::CompiledSurfaceMedium {
                    shed_as_entity: drag
                        .and_then(|d| d.shed_as_entity.as_deref())
                        .and_then(|name| self.def_id_for(name)),
                    shed_as_particle: drag
                        .and_then(|d| d.shed_as_particle.as_deref())
                        .and_then(|name| self.particle_id_for(name)),
                    colors: [
                        RenderThemeId::CompactCozy,
                        RenderThemeId::NeutralFluent,
                        RenderThemeId::PixelArt,
                    ]
                    .map(|theme| CoverVisual::colors(def, theme)),
                }
            })
            .collect();
        self.decor_styles = self
            .decor
            .iter()
            .map(|def| {
                let dir = self
                    .pack_dirs
                    .get(usize::from(def.pack_index.0))
                    .and_then(Option::as_deref)
                    .or(packs_dir);
                crate::render::DecorAppearance::resolve(def, &self, dir)
            })
            .collect();
        for entity in &self.entities {
            collect_spawn_tags(&entity.spawn.when, &self.tags, &mut self.spawn_query_tags);
        }
        self.bind_animation_tracks();
        self.catalog = self.build_catalog();
        self.prebake_all_previews();
        self
    }

    pub(crate) fn known_content_index(&self) -> KnownContentIndex {
        let entities: HashSet<String> = self.entity_index.keys().cloned().collect();
        KnownContentIndex {
            decor: self.decor_index.keys().cloned().collect(),
            calendar_count: self.calendar_count,
            weather_count: self.weather_mappings.len(),
            medium_count: self.media_list.len(),
            rigs: self.rig_index.keys().cloned().collect(),
            clips: self.clips.iter().map(|clip| clip.id.clone()).collect(),
            particles: self.particle_index.keys().cloned().collect(),
            media: self.media_index.keys().cloned().collect(),
            blueprints: self.blueprint_index.keys().cloned().collect(),
            toggles: self.toggle_index.keys().cloned().collect(),
            atmosphere: self.atmosphere_index.keys().cloned().collect(),
            projectiles: self
                .entities
                .iter()
                .filter(|e| {
                    matches!(
                        e.locomotion,
                        crate::world::LocomotionSpec::Projectile { .. }
                    )
                })
                .map(|e| e.id.clone())
                .collect(),
            ballistic: entities
                .iter()
                .chain(self.alias_index.keys())
                .filter(|name| {
                    self.get_entity(name).is_some_and(|e| {
                        matches!(e.locomotion, crate::world::LocomotionSpec::Ballistic { .. })
                    })
                })
                .cloned()
                .collect(),
            aliases: self
                .alias_index
                .iter()
                .map(|(alias, &idx)| (alias.clone(), self.entities[idx].id.clone()))
                .collect(),
            entities,
        }
    }

    pub(super) fn seed_builtin_assets_and_packs(&mut self, warnings: &mut Vec<String>) {
        let embedded_root = Path::new(EMBEDDED_SPRITE_ROOT);
        for (rel, bytes) in EMBEDDED_SPRITES {
            let key = SpriteAtlasStore::pack_key(embedded_root, rel);
            if let Err(err) = self.atlases.decode_png_bytes(key, bytes) {
                warnings.push(bounded_error(format!("embedded sprite '{rel}': {err}")));
            }
        }
        for raw in std::iter::once(CORE_BUILTIN_PACK_JSON).chain(REGIONAL_PACKS) {
            if let Err(err) = parse_and_validate_pack_v3(raw, &self.known_content_index())
                .and_then(|(pack, _)| self.register_without_sprites(pack, PackOrigin::Embedded))
            {
                warnings.push(bounded_error(format!("embedded pack: {err}")));
            }
        }
    }

    pub(super) fn register_without_sprites(
        &mut self,
        pack: PackFileV3,
        origin: PackOrigin,
    ) -> Result<(), String> {
        self.check_new_pack(&pack)?;
        if origin == PackOrigin::ExternalDisk {
            super::super::validator::validate_pack_v3(&pack, &self.known_content_index())?;
            super::super::validator::validate_pack_links(&pack, Some(self), None)?;
        }
        self.tags = validate_tag_capacity(&pack, &self.tags)?;
        let dir = (origin == PackOrigin::Embedded).then(|| Path::new(EMBEDDED_SPRITE_ROOT));
        self.register_pack_v3(pack, origin, dir);
        Ok(())
    }

    pub(super) fn check_new_pack(&self, pack: &PackFileV3) -> Result<(), String> {
        if self.pack_indices.contains_key(&pack.pack_id) {
            return Err(format!("packId: duplicate '{}'", preview(&pack.pack_id)));
        }
        Ok(())
    }

    pub(super) fn merge_disk_pack(
        &mut self,
        pack: PackFileV3,
        dir: &Path,
    ) -> Result<CachedPack, String> {
        self.check_new_pack(&pack)?;
        let (sprites, _) = super::super::validator::load_pack_sprites(&pack, dir)?;
        let mut cached = CachedPack { pack, sprites };
        self.register_cached_pack(&mut cached, dir)?;
        Ok(cached)
    }

    pub(crate) fn register_cached_pack(
        &mut self,
        cached: &mut CachedPack,
        dir: &Path,
    ) -> Result<(), String> {
        let pack = &cached.pack;
        if self
            .packs
            .iter()
            .any(|p| p.pack_id == pack.pack_id && p.built_in)
        {
            return Err(format!(
                "packs/{}: cannot override embedded pack id",
                preview(&pack.pack_id)
            ));
        }
        super::super::validator::validate_pack_v3(pack, &self.known_content_index())?;
        super::super::validator::validate_pack_links(
            pack,
            Some(self),
            Some((&cached.sprites, dir)),
        )?;
        let tags = validate_tag_capacity(pack, &self.tags)?;
        self.atlases.merge_pack(&mut cached.sprites)?;
        self.tags = tags;
        self.register_pack_v3(pack.clone(), PackOrigin::ExternalDisk, Some(dir));
        Ok(())
    }

    pub(crate) fn estimated_catalog_wire_bytes(&self) -> usize {
        serde_json::to_vec(&(&self.build_catalog(), &self.packs)).map_or(usize::MAX, |v| v.len())
    }

    pub(super) fn register_clip(&mut self, clip: AnimationClip) {
        if let Some(&existing) = self.clip_index.get(&clip.id) {
            self.clips[usize::from(existing.0)] = clip;
        } else {
            let id = ClipId(self.clips.len() as u16);
            self.clip_index.insert(clip.id.clone(), id);
            self.clips.push(clip);
        }
    }
}

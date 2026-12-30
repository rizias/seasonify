use super::*;

pub const MAX_PACK_FILE_BYTES: usize = 8 * 1024 * 1024;

pub const MAX_CATALOG_ITEMS: usize = 128;

pub const MAX_CATALOG_WIRE_BYTES: usize = 140 * 1024;

pub const MAX_PREVIEW_BATCH_IDS: usize = 8;

pub const MAX_PREVIEW_PNG_BYTES: usize = 24 * 1024;

pub(super) fn resolve_entity<T>(
    raw: &str,
    canonical: impl Fn(&str) -> Option<T>,
    alias: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let name = raw.trim();
    canonical(name).or_else(|| {
        let mut bytes = [0; 64];
        let lower = bytes.get_mut(..name.len())?;
        lower.copy_from_slice(name.as_bytes());
        lower.make_ascii_lowercase();
        let lower = std::str::from_utf8(lower).ok()?;
        canonical(lower).or_else(|| alias(lower))
    })
}

#[derive(Debug, Default, Clone)]
pub struct TagInterner {
    pub(super) to_id: HashMap<String, TagId>,
    pub(super) to_str: Vec<String>,
    pub(super) team_tags: TagMask,
}

impl TagInterner {
    pub(super) fn for_world() -> Self {
        let mut tags = Self::default();
        let carried = tags.intern("carried");
        debug_assert_eq!(carried, Self::CARRIED);
        tags
    }

    pub(crate) const CARRIED: TagId = TagId(0);

    pub fn intern(&mut self, raw: &str) -> TagId {
        let norm = raw.trim().to_ascii_lowercase();
        if let Some(&id) = self.to_id.get(&norm) {
            return id;
        }
        if self.to_str.len() > crate::world::MAX_TAG_BITS {
            return TagId(crate::world::MAX_TAG_BITS as u16);
        }
        let id = TagId(self.to_str.len() as u16);
        if norm.starts_with("team:") {
            self.team_tags.insert_tag(id);
        }
        self.to_str.push(norm.clone());
        self.to_id.insert(norm, id);
        id
    }

    pub fn lookup(&self, raw: &str) -> Option<TagId> {
        let tag = raw.trim();
        self.to_id.get(tag).copied().or_else(|| {
            if tag.bytes().any(|b| b.is_ascii_uppercase()) {
                self.to_str
                    .iter()
                    .position(|name| name.eq_ignore_ascii_case(tag))
                    .map(|idx| TagId(idx as u16))
            } else {
                None
            }
        })
    }

    pub fn name(&self, id: TagId) -> Option<&str> {
        self.to_str.get(usize::from(id.0)).map(String::as_str)
    }

    pub(crate) fn teams(&self, mut tags: TagMask) -> TagMask {
        for (word, teams) in tags.0.iter_mut().zip(self.team_tags.0) {
            *word &= teams;
        }
        tags
    }

    pub(crate) fn mask(&self, tags: &[impl AsRef<str>]) -> TagMask {
        let mut mask = TagMask::EMPTY;
        for id in tags.iter().filter_map(|tag| self.lookup(tag.as_ref())) {
            mask.insert_tag(id);
        }
        mask
    }

    pub fn len(&self) -> usize {
        self.to_str.len()
    }

    pub fn is_empty(&self) -> bool {
        self.to_str.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledSocketDef {
    pub kind: SocketKind,
    pub offset_dip: [f32; 2],
    pub bone_index: Option<u8>,
    pub capacity: u8,
    pub facing_right: bool,
    pub accepts_mask: TagMask,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledRuleSummary {
    pub(crate) target_mask: TagMask,
    pub gate: Option<ToggleId>,
    pub initial_delay_sec: f32,
    pub rule_index: u8,
    pub priority: u8,
    pub cooldown_sec: f32,
    pub max_duration_sec: f32,
    pub interruptible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledStageSummary {
    pub stage_index: u8,
    pub clip: Option<ClipId>,
    pub anim_slots: BTreeMap<AnimSlot, ClipId>,
    pub min_sec: f32,
    pub tags_add: TagMask,
    pub tags_remove: TagMask,
    pub behaviors_mask: u64,
    pub despawn: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledEmitterSummary {
    pub particle: Option<ParticleId>,
    pub rate_per_sec: f32,
    pub burst: u8,
    pub socket_index: Option<u8>,
    pub bone_index: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct CompiledEntityDef {
    pub def_id: EntityDefId,
    pub pack_index: PackIndex,
    pub(crate) seed_key: u64,
    pub gate: Option<ToggleId>,
    pub(crate) flocking: bool,
    pub category: EntityCategory,
    pub tags: Vec<TagId>,
    pub tag_mask: TagMask,
    pub size_dip: [f32; 2],
    pub scale_range: [f32; 2],
    pub genome_ranges: GenomeRanges,
    pub z_layer: i8,
    pub flags: EntityFlags,
    pub spawn_count: u16,
    pub locomotion: LocomotionSpec,
    pub sockets: Vec<CompiledSocketDef>,
    pub behaviors: Vec<CompiledRuleSummary>,
    pub stages: Vec<CompiledStageSummary>,
    pub max_charges: u8,
    pub charge_regrow_sec: f32,
    pub max_hp: Option<f32>,
    pub hp_regen_per_sec: f32,
    pub blueprint_id: Option<BlueprintId>,
    pub emitters: Vec<CompiledEmitterSummary>,
    pub rig_id: Option<RigId>,
    pub attachment_rig_id: Option<RigId>,
    pub equip_label: Option<Arc<str>>,
    pub(crate) appearance: crate::world::systems::emit_system::EntityAppearance,
    pub anim_slots: BTreeMap<AnimSlot, ClipId>,
    pub(crate) track_slots: Vec<(ClipId, Box<[u8]>)>,
    pub sprite_sheet_id: Option<SpriteSheetId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRegistryStats {
    pub packs_loaded: usize,
    pub entities_total: usize,
    pub clips_total: usize,
    pub tags_interned: usize,
    pub prebaked_previews: usize,
    pub atlases_loaded: usize,
}

pub struct CachedPack {
    pub(super) pack: PackFileV3,
    pub(super) sprites: SpriteAtlasStore,
}

#[derive(Debug, Clone)]
pub(crate) struct CompiledSurfaceMedium {
    pub colors: [crate::render::CoverColors; 3],
    pub shed_as_entity: Option<EntityDefId>,
    pub shed_as_particle: Option<ParticleId>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ActiveWorldScope {
    pub exclusive: Option<PackIndex>,
    pub(super) disabled: Vec<bool>,
    pub composed: bool,
    pub(super) entity_packs: Vec<bool>,
    pub(super) weather_packs: Vec<bool>,
    pub(super) atmosphere_packs: Vec<bool>,
    pub(super) surface_packs: Vec<bool>,
    pub(super) decor_packs: Vec<bool>,
    pub(super) toggle_packs: Vec<bool>,
}

fn enable_pack_flag(flags: &mut [bool], index: PackIndex) {
    if let Some(slot) = flags.get_mut(usize::from(index.0)) {
        *slot = true;
    }
}

impl ActiveWorldScope {
    pub fn set_disabled(&mut self, registry: &ContentRegistry, ids: &[String]) {
        self.disabled.clear();
        if ids.is_empty() {
            return;
        }
        self.disabled.extend(
            registry
                .pack_metadata
                .iter()
                .map(|p| !p.built_in && p.kind == PackKind::Addon && ids.contains(&p.pack_id)),
        );
    }

    pub fn set_composition(
        &mut self,
        registry: &ContentRegistry,
        composition: Option<&SceneComposition>,
        legacy_disabled: &[String],
        legacy_exclusive: Option<PackIndex>,
    ) {
        self.exclusive = legacy_exclusive;
        self.set_disabled(registry, legacy_disabled);
        let Some(comp) = composition else {
            self.composed = false;
            return;
        };
        let n = registry.pack_metadata.len();
        self.composed = true;
        self.exclusive = None;
        for vec in [
            &mut self.entity_packs,
            &mut self.weather_packs,
            &mut self.atmosphere_packs,
            &mut self.surface_packs,
            &mut self.decor_packs,
            &mut self.toggle_packs,
        ] {
            vec.clear();
            vec.resize(n, false);
        }
        self.enable_content_packs(registry, &comp.content);
        self.enable_weather_packs(registry, &comp.weather_source, comp.include_builtin_decor);
        for i in 0..n {
            self.toggle_packs[i] = self.entity_packs[i]
                || self.weather_packs[i]
                || self.atmosphere_packs[i]
                || self.surface_packs[i]
                || self.decor_packs[i];
        }
    }

    pub(super) fn enable_content_packs(
        &mut self,
        registry: &ContentRegistry,
        content: &ContentSelection,
    ) {
        match content {
            ContentSelection::Mix { packs } => {
                for sel in packs {
                    self.enable_selected_pack(registry, &sel.pack_id);
                }
            }
            ContentSelection::Standalone { pack_id, .. } => {
                self.enable_selected_pack(registry, pack_id);
            }
        }
    }

    pub(super) fn enable_selected_pack(&mut self, registry: &ContentRegistry, pack_id: &str) {
        let Some(&idx) = registry.pack_indices.get(pack_id) else {
            return;
        };
        enable_pack_flag(&mut self.entity_packs, idx);
        let is_builtin_world = registry
            .pack_metadata(idx)
            .is_some_and(|p| p.built_in && p.kind == PackKind::World);
        if !is_builtin_world {
            enable_pack_flag(&mut self.atmosphere_packs, idx);
            enable_pack_flag(&mut self.surface_packs, idx);
            enable_pack_flag(&mut self.decor_packs, idx);
        }
    }

    pub(super) fn enable_weather_packs(
        &mut self,
        registry: &ContentRegistry,
        weather: &WeatherSource,
        include_builtin_decor: bool,
    ) {
        match weather {
            WeatherSource::BuiltIn => {
                for (i, meta) in registry.pack_metadata.iter().enumerate() {
                    if meta.built_in && meta.kind == PackKind::World {
                        let idx = PackIndex(i as u16);
                        enable_pack_flag(&mut self.weather_packs, idx);
                        enable_pack_flag(&mut self.surface_packs, idx);
                        enable_pack_flag(&mut self.atmosphere_packs, idx);
                    }
                }
            }
            WeatherSource::Pack { pack_id } => {
                if let Some(&idx) = registry.pack_indices.get(pack_id) {
                    enable_pack_flag(&mut self.weather_packs, idx);
                    enable_pack_flag(&mut self.surface_packs, idx);
                    enable_pack_flag(&mut self.atmosphere_packs, idx);
                }
            }
            WeatherSource::None => {}
        }
        if include_builtin_decor {
            for (i, meta) in registry.pack_metadata.iter().enumerate() {
                if meta.built_in && meta.kind == PackKind::World {
                    let idx = PackIndex(i as u16);
                    enable_pack_flag(&mut self.decor_packs, idx);
                    enable_pack_flag(&mut self.atmosphere_packs, idx);
                }
            }
        }
    }
}

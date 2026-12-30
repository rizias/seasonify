use super::*;

impl Default for InactiveFrostConfig {
    fn default() -> Self {
        Self {
            mode: InactiveFrostMode::default(),
            delay_sec: default_inactive_frost_delay(),
            opacity_pct: default_inactive_frost_opacity(),
            doodles_enabled: false,
        }
    }
}

impl From<&AppPreferences> for InactiveFrostConfig {
    fn from(prefs: &AppPreferences) -> Self {
        Self {
            mode: prefs.inactive_frost_mode,
            delay_sec: prefs.inactive_frost_delay_sec,
            opacity_pct: prefs.inactive_frost_opacity_pct,
            doodles_enabled: prefs.inactive_frost_doodles,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneComposition {
    pub content: ContentSelection,
    #[serde(default)]
    pub weather_source: WeatherSource,
    #[serde(default)]
    pub style_source: StyleSource,
    #[serde(default)]
    pub auto_percher_total: u16,
    #[serde(default)]
    pub ambient_cadence: AmbientCadence,
    #[serde(default)]
    pub inactive_frost: InactiveFrostConfig,
    #[serde(default)]
    pub include_builtin_decor: bool,
}

impl SceneComposition {
    pub fn find_pack(&self, pack_id: &str) -> Option<&PackSelection> {
        match &self.content {
            ContentSelection::Mix { packs } => packs.iter().find(|p| p.pack_id == pack_id),
            ContentSelection::Standalone {
                pack_id: pid,
                population,
            } => (pid == pack_id).then_some(population),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match &self.content {
            ContentSelection::Mix { packs } => {
                if packs.len() > MAX_COMPOSITION_PACKS {
                    return Err(format!(
                        "composition packs count {} exceeds max {MAX_COMPOSITION_PACKS}",
                        packs.len()
                    ));
                }
                let mut seen = BTreeSet::new();
                for pack in packs {
                    if !seen.insert(&pack.pack_id) {
                        return Err(format!("duplicate composition packId '{}'", pack.pack_id));
                    }
                    pack.validate()?;
                }
            }
            ContentSelection::Standalone {
                pack_id,
                population,
            } => {
                if !crate::world::registry::loader::is_valid_pack_identifier(pack_id) {
                    return Err(format!("invalid standalone packId '{pack_id}'"));
                }
                if population.pack_id != *pack_id {
                    return Err("standalone packId mismatch".into());
                }
                population.validate()?;
            }
        }
        if let WeatherSource::Pack { pack_id } = &self.weather_source
            && !crate::world::registry::loader::is_valid_pack_identifier(pack_id)
        {
            return Err(format!("invalid weatherSource packId '{pack_id}'"));
        }
        if self.auto_percher_total > MAX_COMPOSITION_AUTO_PERCHER {
            return Err(format!(
                "autoPercherTotal must be within 0..={MAX_COMPOSITION_AUTO_PERCHER}"
            ));
        }
        if !(3..=300).contains(&self.inactive_frost.delay_sec) {
            return Err("inactiveFrost.delaySec must be within 3..=300".into());
        }
        if !(15..=95).contains(&self.inactive_frost.opacity_pct) {
            return Err("inactiveFrost.opacityPct must be within 15..=95".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditablePreset {
    pub name: String,
    pub theme: RenderThemeId,
    pub precipitation: PrecipitationMode,
    #[serde(default)]
    pub weather_style: WeatherStyle,
    #[serde(default)]
    pub climate_mode: ClimateMode,
    #[serde(default)]
    pub solar_rhythm: SolarRhythmMode,
    #[serde(default)]
    pub holiday_policy: HolidayPolicy,
    pub intensity_pct: u8,
    pub drift_height_px: u8,
    #[serde(default = "default_bird_count")]
    pub bird_count: u8,
    #[serde(default = "default_creature_scale_pct")]
    pub creature_scale_pct: u16,
    #[serde(default = "default_creature_liveliness_pct")]
    pub creature_liveliness_pct: u8,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub pinned_out_of_season: Vec<String>,
    #[serde(
        default,
        alias = "enabledBirds",
        deserialize_with = "deserialize_null_default"
    )]
    pub enabled_creatures: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub category_selections: BTreeMap<EntityCategory, CategorySelection>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub category_caps: BTreeMap<EntityCategory, u8>,
    #[serde(default = "default_density")]
    pub particle_density_pct: u16,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub entity_counts: BTreeMap<String, u16>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub pack_toggles: BTreeMap<String, bool>,
    pub layers: SceneLayers,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<SceneComposition>,
}

impl EditablePreset {
    pub(crate) fn particle_density(&self) -> f32 {
        f32::from(self.particle_density_pct.min(200)) / 100.0
    }

    pub(super) fn validate_world_settings(&self) -> Result<(), String> {
        if self.particle_density_pct > 200 {
            return Err("particleDensityPct must be within 0..=200".into());
        }
        if self.entity_counts.len() > 128 || self.pack_toggles.len() > 128 {
            return Err("entityCounts and packToggles each accept at most 128 entries".into());
        }
        if self.entity_counts.values().any(|&count| count > 256) {
            return Err("entityCounts must be within 0..=256".into());
        }
        for id in self.entity_counts.keys().chain(self.pack_toggles.keys()) {
            if !crate::world::registry::loader::is_valid_pack_identifier(id) {
                return Err(format!("invalid entityCounts or packToggles id '{id}'"));
            }
        }
        Ok(())
    }

    pub(crate) fn category_filter(&self, cat: EntityCategory) -> Option<&[String]> {
        match self.category_selections.get(&cat) {
            Some(CategorySelection::Only { ids }) => Some(ids),
            Some(CategorySelection::Disabled) => Some(&[]),
            Some(CategorySelection::Auto) => None,
            None => match cat {
                EntityCategory::Bird if !self.enabled_creatures.is_empty() => {
                    Some(&self.enabled_creatures)
                }
                EntityCategory::Vehicle if !self.layers.taskbar_cleaner => Some(&[]),
                _ => None,
            },
        }
    }

    pub fn effective_category_selection(&self, cat: EntityCategory) -> CategorySelection {
        match self.category_filter(cat) {
            None => CategorySelection::Auto,
            Some([])
                if !matches!(
                    self.category_selections.get(&cat),
                    Some(CategorySelection::Only { .. })
                ) =>
            {
                CategorySelection::Disabled
            }
            Some(ids) => CategorySelection::Only { ids: ids.to_vec() },
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        self.validate_world_settings()?;
        if let Some(comp) = &self.composition {
            comp.validate()?;
        }
        let trimmed = self.name.trim();
        let char_count = trimmed.chars().count();
        if char_count == 0 || char_count > 64 {
            return Err("preset name must be 1..=64 non-whitespace chars".to_string());
        }
        if self.intensity_pct > 100 {
            return Err("intensityPct must be within 0..=100".to_string());
        }
        if !(4..=16).contains(&self.drift_height_px) {
            return Err("driftHeightPx must be within 4..=16".to_string());
        }
        if self.bird_count > 25 {
            return Err("birdCount must be within 0..=25".to_string());
        }
        if !(80..=160).contains(&self.creature_scale_pct) {
            return Err("creatureScalePct must be within 80..=160".to_string());
        }
        if self.creature_liveliness_pct > 100 {
            return Err("creatureLivelinessPct must be within 0..=100".to_string());
        }
        if let ClimateMode::Kaleidoscope { cycle_minutes } = self.climate_mode
            && !(5..=1440).contains(&cycle_minutes)
        {
            return Err("kaleidoscope cycleMinutes must be within 5..=1440".to_string());
        }
        if self.pinned_out_of_season.len() > 32 {
            return Err("pinnedOutOfSeason must contain at most 32 items".to_string());
        }
        for id in &self.pinned_out_of_season {
            validate_entity_id_str(id)?;
        }
        if self.enabled_creatures.len() > 32 {
            return Err("enabledCreatures must contain at most 32 items".to_string());
        }
        for id in &self.enabled_creatures {
            validate_entity_id_str(id)?;
        }
        for (cat, sel) in &self.category_selections {
            if let CategorySelection::Only { ids } = sel {
                if ids.is_empty() || ids.len() > 32 {
                    return Err(format!(
                        "categorySelections[{cat:?}] Only mode must contain 1..=32 items"
                    ));
                }
                for id in ids {
                    validate_entity_id_str(id)?;
                }
            }
        }
        for (&cat, &cap) in &self.category_caps {
            if cap > cat.max_cap() {
                return Err(format!(
                    "categoryCaps[{cat:?}]={cap} exceeds max cap {}",
                    cat.max_cap()
                ));
            }
        }
        Ok(())
    }
}

fn validate_entity_id_str(id: &str) -> Result<(), String> {
    let t = id.trim();
    if t.is_empty()
        || t.len() > 64
        || !t
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(format!("invalid creature/entity id '{id}'"));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetDefinition {
    pub id: String,
    pub built_in: bool,
    #[serde(flatten)]
    pub spec: EditablePreset,
}

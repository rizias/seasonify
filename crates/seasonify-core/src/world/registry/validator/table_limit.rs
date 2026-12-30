use super::*;

pub(crate) const MAX_PACK_ENTITIES: usize = crate::world::MAX_EXTERNAL_PACK_ENTITIES;

pub(crate) const MAX_ATMOSPHERE_LAYERS: usize = 256;

pub(super) const MAX_EFFECTS: usize = 32;

struct TableLimit {
    pub(super) key: &'static str,
    pub(super) per_pack: usize,
    pub(super) merged: usize,
    pub(super) pack_len: fn(&PackFileV3) -> usize,
    pub(super) merged_len: fn(&KnownContentIndex) -> usize,
}

macro_rules! table {
    ($key:literal, $field:ident, $per_pack:expr, $merged:expr, $count:expr) => {{
        const _: () = assert!($per_pack <= $merged && $merged < u16::MAX as usize);
        TableLimit {
            key: $key,
            per_pack: $per_pack,
            merged: $merged,
            pack_len: |pack| pack.$field.len(),
            merged_len: $count,
        }
    }};
}

const TABLE_LIMITS: &[TableLimit] = &[
    table!("toggles", toggles, 128, 1024, |i| i.toggles.len()),
    table!("particles", particles, 256, 2048, |i| i.particles.len()),
    table!("weather", weather, 128, 1024, |i| i.weather_count),
    table!("surfaceMedia", surface_media, 32, 128, |i| i.medium_count),
    table!("decor", decor, 64, 256, |i| i.decor.len()),
    table!("atmosphere", atmosphere, 64, MAX_ATMOSPHERE_LAYERS, |i| i
        .atmosphere
        .len()),
    table!("rigs", rigs, 256, 2048, |i| i.rigs.len()),
    table!("animations", animations, 4096, 16_384, |i| i.clips.len()),
    table!("blueprints", blueprints, 128, 1024, |i| i.blueprints.len()),
    table!("entities", entities, MAX_PACK_ENTITIES, 8192, |i| i
        .entities
        .len()),
    table!("calendarOverlays", calendar_overlays, 64, 256, |i| i
        .calendar_count),
];

pub(crate) fn check_raw_table_sizes(
    obj: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    for limit in TABLE_LIMITS {
        if let Some(rows) = obj.get(limit.key).and_then(serde_json::Value::as_array) {
            check_count(limit.key, rows.len(), limit.per_pack)?;
        }
    }
    Ok(())
}

pub(super) fn check_count(path: &str, count: usize, limit: usize) -> Result<(), String> {
    if count > limit {
        return Err(format!("{path}: exceeds {limit} entries"));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackValidationReport {
    pub format: &'static str,
    pub pack_id: String,
    pub version: String,
    pub entities_count: usize,
    pub rigs_count: usize,
    pub clips_count: usize,
    pub atlases_checked: usize,
    pub estimated_catalog_wire_bytes: usize,
}

#[derive(Debug, Clone, Default)]
pub struct KnownContentIndex {
    pub decor: HashSet<String>,
    pub calendar_count: usize,
    pub weather_count: usize,
    pub medium_count: usize,
    pub rigs: HashSet<String>,
    pub clips: HashSet<String>,
    pub particles: HashSet<String>,
    pub media: HashSet<String>,
    pub blueprints: HashSet<String>,
    pub toggles: HashSet<String>,
    pub atmosphere: HashSet<String>,
    pub entities: HashSet<String>,
    pub aliases: HashMap<String, String>,
    pub ballistic: HashSet<String>,
    pub projectiles: HashSet<String>,
}

impl KnownContentIndex {
    #[must_use]
    pub fn with_pack(&self, pack: &PackFileV3) -> Self {
        let mut out = self.clone();
        out.absorb_pack(pack);
        out
    }

    pub fn absorb_pack(&mut self, pack: &PackFileV3) {
        self.decor.extend(pack.decor.iter().map(|d| d.id.clone()));
        self.calendar_count += pack.calendar_overlays.len();
        self.weather_count += pack.weather.len();
        self.rigs.extend(pack.rigs.iter().map(|r| r.id.clone()));
        self.clips
            .extend(pack.animations.iter().map(|c| c.id.clone()));
        self.particles
            .extend(pack.particles.iter().map(|p| p.id.clone()));
        for medium in &pack.surface_media {
            if self.media.insert(medium.id.clone()) {
                self.medium_count += 1;
            }
        }
        self.blueprints
            .extend(pack.blueprints.iter().map(|b| b.id.clone()));
        self.toggles
            .extend(pack.toggles.iter().map(|t| t.id.clone()));
        self.atmosphere
            .extend(pack.atmosphere.iter().map(|a| a.id.clone()));
        for ent in &pack.entities {
            self.entities.insert(ent.id.clone());
            if matches!(ent.locomotion, LocomotionSpec::Projectile { .. }) {
                self.projectiles.insert(ent.id.clone());
            } else {
                self.projectiles.remove(&ent.id);
            }
            for alias in &ent.aliases {
                self.aliases
                    .insert(alias.to_ascii_lowercase(), ent.id.clone());
            }
            for name in std::iter::once(&ent.id).chain(&ent.aliases) {
                if matches!(ent.locomotion, LocomotionSpec::Ballistic { .. }) {
                    self.ballistic.insert(name.clone());
                } else {
                    self.ballistic.remove(name);
                }
            }
        }
    }

    pub(super) fn check_entity(&self, name: &str, path: &str) -> Result<(), String> {
        super::super::resolve_entity(name, |id| self.entities.get(id), |id| self.aliases.get(id))
            .map(|_| ())
            .ok_or_else(|| format!("{path}: unknown entity '{}'", preview(name)))
    }
}

fn sync_entities_seasons_in_json(root_obj: &mut Map<String, Value>) {
    let pack_seasons = root_obj
        .get("seasons")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let Some(arr) = root_obj.get_mut("entities").and_then(Value::as_array_mut) else {
        return;
    };
    for item in arr {
        let Some(ent_obj) = item.as_object_mut() else {
            continue;
        };
        let top_seasons = ent_obj.get("seasons").and_then(Value::as_array).cloned();
        let spawn_seasons = ent_obj
            .get("spawn")
            .and_then(Value::as_object)
            .and_then(|s| s.get("seasons"))
            .and_then(Value::as_array)
            .cloned();
        match (top_seasons, spawn_seasons) {
            (Some(ts), None) if !ts.is_empty() => {
                let spawn = ent_obj.entry("spawn").or_insert_with(|| json!({}));
                if let Some(sobj) = spawn.as_object_mut() {
                    sobj.insert("seasons".into(), Value::Array(ts));
                }
            }
            (None, Some(ss)) if !ss.is_empty() => {
                ent_obj.insert("seasons".into(), Value::Array(ss));
            }
            (Some(ts), Some(ss)) if ts.is_empty() && !ss.is_empty() => {
                ent_obj.insert("seasons".into(), Value::Array(ss));
            }
            (None, None) => {
                if let Some(ps) = pack_seasons.as_array()
                    && !ps.is_empty()
                {
                    ent_obj.insert("seasons".into(), pack_seasons.clone());
                }
            }
            _ => {}
        }
    }
}

fn normalize_name_object(obj: &mut Map<String, Value>, path: &str) -> Result<(), String> {
    let default_name = match obj.remove("name") {
        None => None,
        Some(Value::String(s)) => Some(s),
        Some(_) => return Err(format!("{path}.name: expected a string")),
    };
    let Some(name) = default_name else {
        return Ok(());
    };
    let names_val = obj
        .entry("names")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(names_obj) = names_val.as_object_mut() else {
        return Err(format!("{path}.names: expected an object"));
    };
    let has_en = names_obj
        .get("en")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    if !has_en {
        names_obj.insert("en".into(), Value::String(name));
    }
    Ok(())
}

fn normalize_name_array(root_obj: &mut Map<String, Value>, field: &str) -> Result<(), String> {
    let Some(arr) = root_obj.get_mut(field).and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for (idx, item) in arr.iter_mut().enumerate() {
        if let Some(obj) = item.as_object_mut() {
            normalize_name_object(obj, &format!("{field}[{idx}]"))?;
        }
    }
    Ok(())
}

fn normalize_default_names_in_json(root_obj: &mut Map<String, Value>) -> Result<(), String> {
    normalize_name_object(root_obj, "pack")?;
    for field in ["toggles", "entities", "calendarOverlays"] {
        normalize_name_array(root_obj, field)?;
    }
    Ok(())
}

pub(crate) fn parse_and_validate_pack_v3(
    raw: &str,
    base: &KnownContentIndex,
) -> Result<(PackFileV3, &'static str), String> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if raw.len() > MAX_PACK_FILE_BYTES {
        return Err(format!(
            "pack: file size {} exceeds {MAX_PACK_FILE_BYTES} byte limit",
            raw.len()
        ));
    }
    let mut raw_val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("pack: invalid JSON: {e}"))?;
    let obj = raw_val
        .as_object_mut()
        .ok_or("pack: expected a JSON object")?;
    if obj.get("schemaVersion").and_then(Value::as_u64) != Some(u64::from(PACK_V3_SCHEMA_VERSION)) {
        return Err(format!("schemaVersion: expected {PACK_V3_SCHEMA_VERSION}"));
    }
    if let Some(raw) = obj.get("seasons")
        && !raw.as_array().is_some_and(|values| {
            values.len() <= 4
                && values
                    .iter()
                    .all(|v| matches!(v.as_str(), Some("winter" | "spring" | "summer" | "autumn")))
        })
    {
        return Err("seasons: expected an array of at most 4 season names".into());
    }
    check_raw_table_sizes(obj)?;
    normalize_default_names_in_json(obj).map_err(bounded_error)?;
    sync_entities_seasons_in_json(obj);
    let mut pack: PackFileV3 = serde_json::from_value(raw_val)
        .map_err(|e| bounded_error(format!("pack: schema v3 deserialization failed: {e}")))?;
    validate_pack_v3(&pack, base).map_err(bounded_error)?;
    for name in pack.names.values_mut() {
        if name.trim().len() != name.len() {
            *name = name.trim().to_owned();
        }
    }
    for ent in &mut pack.entities {
        ent.pack_id.clone_from(&pack.pack_id);
    }
    Ok((pack, "pack-v3"))
}

pub(crate) fn validate_pack_v3(pack: &PackFileV3, base: &KnownContentIndex) -> Result<(), String> {
    validate_pack_header_v3(pack)?;
    validate_palette_sizes(pack)?;
    validate_unique_section_ids(pack)?;

    let avail = base.with_pack(pack);
    for limit in TABLE_LIMITS {
        check_count(limit.key, (limit.merged_len)(&avail), limit.merged)?;
    }
    if let Some(alias) = avail
        .aliases
        .keys()
        .find(|alias| avail.entities.contains(*alias))
    {
        return Err(format!(
            "entities: alias '{}' collides with canonical id",
            preview(alias)
        ));
    }
    for (idx, rig) in pack.rigs.iter().enumerate() {
        rig.validate_at(&format!("rigs[{idx}]"))?;
    }
    for (idx, bp) in pack.blueprints.iter().enumerate() {
        validate_blueprint_at(bp, &format!("blueprints[{idx}]"))?;
    }
    validate_world_layers(pack, &avail)?;

    let local_clips = validate_pack_animations(pack, &avail)?;
    for (idx, ent) in pack.entities.iter().enumerate() {
        validate_entity_at(ent, &format!("entities[{idx}]"), &avail, &local_clips)?;
    }
    validate_tag_capacity(pack, &TagInterner::default())?;
    validate_pack_links(pack, None, None)
}

fn validate_pack_header_v3(pack: &PackFileV3) -> Result<(), String> {
    if pack.schema_version != PACK_V3_SCHEMA_VERSION {
        return Err(format!(
            "schemaVersion: expected {PACK_V3_SCHEMA_VERSION}, got {}",
            pack.schema_version
        ));
    }
    check_ident(&pack.pack_id, "packId")?;
    for limit in TABLE_LIMITS {
        check_count(limit.key, (limit.pack_len)(pack), limit.per_pack)?;
    }
    validate_names(&pack.names, "pack.names")?;
    for (index, overlay) in pack.calendar_overlays.iter().enumerate() {
        validate_names(&overlay.names, &format!("calendarOverlays[{index}].names"))?;
    }
    if pack.version.trim().is_empty() || pack.version.len() > 32 {
        return Err("version: expected non-empty text up to 32 bytes".into());
    }
    if pack.author.len() > 128 {
        return Err("author: exceeds 128 bytes".into());
    }
    if pack.description.len() > 1024 {
        return Err("description: exceeds 1024 bytes".into());
    }
    if pack.regions.len() > 64
        || pack
            .regions
            .iter()
            .any(|r| !is_valid_region_code_or_star(r))
    {
        return Err("regions: exceeds 64 entries or has invalid ISO region code".into());
    }
    if pack.seasons.len() > 4 {
        return Err("seasons: exceeds 4 entries".into());
    }
    validate_tags_and_toggles(pack)
}

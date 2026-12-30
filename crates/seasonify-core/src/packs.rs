use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::traits::ColorRgba;

pub const MAX_EXTERNAL_PACKS: usize = 32;
pub const MAX_SCANNED_PACK_FILES: usize = 64;
pub const MAX_PACK_WARNINGS: usize = 16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SeasonId {
    #[default]
    Winter,
    Spring,
    Summer,
    Autumn,
}

pub fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn hex_to_rgba(hex: &str, alpha: u8) -> ColorRgba {
    let [r, g, b] = parse_hex_rgb(hex).unwrap_or([220, 224, 232]);
    ColorRgba::from_u8(r, g, b, alpha)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaunaPackSummary {
    pub pack_id: String,
    pub names: BTreeMap<String, String>,
    pub version: String,
    pub built_in: bool,
    pub regions: Vec<String>,
    pub seasons: Vec<SeasonId>,
    pub creature_count: usize,
}

pub fn normalize_legacy_creature_id(raw: &str) -> String {
    use std::collections::HashMap;
    use std::sync::LazyLock;
    #[derive(Deserialize)]
    struct Aliases {
        entities: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        aliases: Vec<String>,
    }
    static ALIASES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        crate::world::registry::loader::REGIONAL_PACKS
            .iter()
            .filter_map(|raw| serde_json::from_str::<Aliases>(raw).ok())
            .flat_map(|pack| pack.entities)
            .flat_map(|entry| {
                entry
                    .aliases
                    .into_iter()
                    .map(move |alias| (alias, entry.id.clone()))
            })
            .collect()
    });
    let lower = raw.trim().to_ascii_lowercase();
    ALIASES.get(&lower).cloned().unwrap_or(lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ContentRegistry;
    use serde_json::{Value, json};

    fn custom_pack() -> Value {
        json!({
            "schemaVersion": 3, "packId":"user-tropical-winter",
            "names":{"en":"Test Pack","ru":"Тестовый пак"}, "version":"1.0.0",
            "regions":["AU"], "seasons":["winter","summer"],
            "entities":[{
                "id":"custom.kookaburra","category":"bird",
                "names":{"en":"Kookaburra","ru":"Кукабарра"},
                "regionLabels":{"en":"Australia","ru":"Австралия"},
                "regions":["AU"],"seasons":["winter","summer"],
                "tags":["forage-soil-worms"],
                "visual":{"kind":"proceduralRig","rigId":"builtin.meadow-hare",
                    "paletteByTheme":{"pixelArt":{"body":"#F4EFE6"}}}
            }]
        })
    }

    #[test]
    fn built_in_packs_parse_cleanly_and_resolve_distinct_regional_rosters() {
        let reg = ContentRegistry::with_built_ins();
        let roster = |region| reg.resolve_active_birds(region, SeasonId::Winter, &[]);
        assert_eq!(roster("RU")[0], "eurasia.bullfinch");
        assert!(roster("RU").contains(&"eurasia.waxwing".to_owned()));
        assert!(matches!(
            roster("US")[0].as_str(),
            "na.cardinal" | "na.blue-jay"
        ));
        assert!(roster("US").contains(&"na.blue-jay".to_owned()));
        assert_eq!(roster("JP")[0], "jp.shima-enaga");
        assert_eq!(roster("GB")[0], "europe.robin");
        assert_eq!(
            reg.resolve_active_birds(
                "RU",
                SeasonId::Winter,
                &["BULLFINCH".into(), "blue_jay".into(), "shimaEnaga".into()]
            ),
            ["eurasia.bullfinch", "na.blue-jay", "jp.shima-enaga"]
        );
    }

    #[test]
    fn invalid_fields_keep_last_good() -> Result<(), Box<dyn std::error::Error>> {
        let dir =
            std::env::temp_dir().join(format!("seasonify-pack-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("demo.pack.json");
        let good = custom_pack();
        std::fs::write(&path, good.to_string())?;
        let mut cache = std::collections::HashMap::new();
        let (original, warnings) = ContentRegistry::load_with_dir_atomic(&dir, &mut cache);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut padded = good.clone();
        padded["entities"][0]["names"]["en"] = json!(format!("{}x", " ".repeat(100)));
        let mut invalid_region = good.clone();
        invalid_region["regions"] = json!(["XYZ"]);
        let mut label = good;
        label["entities"][0]["regionLabels"]["ru"] = json!("Я".repeat(97));
        for bad in [padded, invalid_region, label] {
            std::fs::write(&path, bad.to_string())?;
            let (registry, warnings) = ContentRegistry::load_with_dir_atomic(&dir, &mut cache);
            assert!(!warnings.is_empty());
            assert!(cache.contains_key(&path));
            assert_eq!(
                registry.get_entity("custom.kookaburra"),
                original.get_entity("custom.kookaburra")
            );
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn external_custom_json_pack_registers_custom_bird_and_rejects_bad_hex() -> Result<(), String> {
        let raw = custom_pack().to_string();
        let pack = ContentRegistry::parse_pack_v3_json(&raw)?;
        let mut warnings = Vec::new();
        let registry = ContentRegistry::build_from_packs(vec![pack], None, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            registry.resolve_active_birds("AU", SeasonId::Winter, &[])[0],
            "custom.kookaburra"
        );
        assert!(
            registry
                .get_entity("custom.kookaburra")
                .is_some_and(|entity| entity.tags.iter().any(|tag| tag == "forage-soil-worms"))
        );
        assert!(ContentRegistry::parse_pack_v3_json(&raw.replace("#F4EFE6", "not-a-hex")).is_err());
        Ok(())
    }

    #[test]
    fn rejects_old_schema_versions_and_bilingual_only_fields() -> Result<(), String> {
        let mut doc = custom_pack();
        for version in [1, 2] {
            doc["schemaVersion"] = json!(version);
            assert!(
                ContentRegistry::parse_pack_v3_json(&doc.to_string())
                    .is_err_and(|e| e.contains("schemaVersion"))
            );
        }
        for path in ["", "/entities/0"] {
            let mut doc = custom_pack();
            let obj = doc
                .pointer_mut(path)
                .and_then(Value::as_object_mut)
                .ok_or("missing test object")?;
            obj.remove("names");
            obj.insert("nameRu".into(), json!("Тест"));
            obj.insert("nameEn".into(), json!("Test"));
            assert!(
                ContentRegistry::parse_pack_v3_json(&doc.to_string())
                    .is_err_and(|e| e.contains("names"))
            );
        }
        Ok(())
    }

    #[test]
    fn names_need_valid_keys_and_at_least_one_translation() {
        let mut doc = custom_pack();
        for names in [
            json!({}),
            json!({"en":" "}),
            json!({"de_DE":"Name"}),
            json!({"":"Name"}),
            json!({"abcdefghijklmnopq":"Name"}),
            (0..33)
                .map(|i| (format!("x-{i}"), json!("Name")))
                .collect::<Value>(),
        ] {
            doc["names"] = names;
            assert!(
                ContentRegistry::parse_pack_v3_json(&doc.to_string())
                    .is_err_and(|e| e.contains("names"))
            );
        }
        doc["names"] = json!({"de":"Name","en":""});
        assert!(ContentRegistry::parse_pack_v3_json(&doc.to_string()).is_ok());
    }

    #[test]
    fn disk_loader_blocks_spoofing_and_caps_warnings() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("seasonify-pack-spoof-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let mut doc = custom_pack();
        doc["packId"] = json!("builtin-spoof");
        doc["builtIn"] = json!(true);
        std::fs::write(dir.join("a.pack.json"), doc.to_string())?;
        for i in 0..20 {
            std::fs::write(dir.join(format!("bad_{i:02}.pack.json")), "{broken json")?;
        }
        let (loaded, warnings) = ContentRegistry::load_with_dir(&dir);
        assert_eq!(warnings.len(), MAX_PACK_WARNINGS);
        assert!(warnings.iter().any(|w| w.contains("reserved")));
        assert!(
            !loaded
                .pack_summaries()
                .iter()
                .any(|p| p.pack_id == "builtin-spoof")
        );
        std::fs::remove_dir_all(dir)
    }
}

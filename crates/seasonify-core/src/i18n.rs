use crate::world::registry::read_bounded_utf8_file;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::BTreeMap, path::Path};

const MAX_LOCALES: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum AppLanguage {
    #[default]
    System,
    Locale(String),
}

pub(crate) fn valid_locale_code(code: &str) -> bool {
    (1..=16).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Serialize for AppLanguage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::System => serializer.serialize_str("system"),
            Self::Locale(code) if valid_locale_code(code) && code != "system" => {
                serializer.serialize_str(code)
            }
            Self::Locale(_) => Err(serde::ser::Error::custom("invalid locale code")),
        }
    }
}

impl<'de> Deserialize<'de> for AppLanguage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?.to_ascii_lowercase();
        match code.as_str() {
            "system" => Ok(Self::System),
            _ if valid_locale_code(&code) => Ok(Self::Locale(code)),
            _ => Err(serde::de::Error::custom("invalid locale code")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocaleOption {
    pub code: String,
    pub native_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayStrings<'a> {
    pub settings: &'a str,
    pub presets: &'a str,
    pub pause: &'a str,
    pub resume: &'a str,
    pub exit: &'a str,
    pub tip_paused: &'a str,
    pub tip_new_year: &'a str,
    pub tip_winter: &'a str,
    pub working_scene: &'a str,
}

type Strings = BTreeMap<String, String>;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Locale {
    #[serde(flatten)]
    option: LocaleOption,
    #[serde(default)]
    tray: Strings,
    #[serde(default)]
    builtin_presets: Strings,
    #[serde(default)]
    ui: Strings,
    #[serde(default)]
    countries: Strings,
}

#[derive(Debug, Clone)]
pub struct LocaleCatalog {
    locales: BTreeMap<String, Locale>,
}

impl LocaleCatalog {
    pub fn builtin() -> Self {
        let mut catalog = Self {
            locales: BTreeMap::new(),
        };
        for raw in [
            include_str!("../../../locales/en.json"),
            include_str!("../../../locales/ru.json"),
        ] {
            catalog.insert(raw);
        }
        catalog
    }

    pub fn load(dir: &Path) -> Self {
        let mut catalog = Self::builtin();
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return catalog;
        }
        let Ok(entries) = dir.read_dir() else {
            return catalog;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("json"))
            })
            .collect();
        files.sort();
        for path in files {
            if let Ok(raw) = read_bounded_utf8_file(&path, 1024 * 1024) {
                catalog.insert(&raw);
            }
        }
        catalog
    }

    fn insert(&mut self, raw: &str) {
        let Ok(mut locale) = serde_json::from_str::<Locale>(raw) else {
            return;
        };
        let code = &locale.option.code;
        let name = &locale.option.native_name;
        if !valid_locale_code(code)
            || code == "system"
            || name.len() > 256
            || name.trim().is_empty()
            || name.chars().count() > 64
        {
            return;
        }
        let start = name.len() - name.trim_start().len();
        let end = name.trim_end().len();
        locale.option.native_name.truncate(end);
        locale.option.native_name.replace_range(..start, "");
        locale.tray.retain(|_, v| !v.trim().is_empty());
        locale.builtin_presets.retain(|_, v| !v.trim().is_empty());
        locale.ui.retain(|_, v| !v.trim().is_empty());
        locale.countries.retain(|_, v| !v.trim().is_empty());
        if let Some(existing) = self.locales.get_mut(code) {
            existing.option = locale.option;
            existing.tray.extend(locale.tray);
            existing.builtin_presets.extend(locale.builtin_presets);
            existing.ui.extend(locale.ui);
            existing.countries.extend(locale.countries);
        } else if self.locales.len() < MAX_LOCALES {
            self.locales.insert(code.clone(), locale);
        }
    }

    pub fn available_locales(&self) -> Vec<LocaleOption> {
        self.locales
            .values()
            .map(|locale| locale.option.clone())
            .collect()
    }

    pub fn resolve(&self, pref: &AppLanguage, os_locale: &str) -> &str {
        let lang = match pref {
            AppLanguage::System => os_locale.trim().replace('_', "-").to_ascii_lowercase(),
            AppLanguage::Locale(code) => code.to_ascii_lowercase(),
        };
        candidates(&lang)
            .into_iter()
            .find_map(|code| self.locales.get(code))
            .map_or("en", |locale| &locale.option.code)
    }

    fn lookup(&self, lang: &str, key: &str, section: fn(&Locale) -> &Strings) -> Option<&str> {
        candidates(lang).into_iter().find_map(|code| {
            section(self.locales.get(code)?)
                .get(key)
                .map(String::as_str)
        })
    }

    fn merge_section(&self, lang: &str, section: fn(&Locale) -> &Strings) -> Strings {
        let mut out = Strings::new();
        let lower = lang.trim().replace('_', "-").to_ascii_lowercase();
        let primary = lower.split_once('-').map_or(lower.as_str(), |(p, _)| p);
        for code in ["en", primary, lower.as_str()] {
            if let Some(loc) = self.locales.get(code) {
                for (k, v) in section(loc) {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        out
    }

    pub fn tray_strings(&self, lang: &str) -> TrayStrings<'_> {
        let get = |key| self.lookup(lang, key, |l| &l.tray).unwrap_or_default();
        TrayStrings {
            settings: get("settings"),
            presets: get("presets"),
            pause: get("pause"),
            resume: get("resume"),
            exit: get("exit"),
            tip_paused: get("tipPaused"),
            tip_new_year: get("tipNewYear"),
            tip_winter: get("tipWinter"),
            working_scene: get("workingScene"),
        }
    }

    pub fn localized_builtin_preset_name(
        &self,
        preset_id: &str,
        fallback: &str,
        lang: &str,
    ) -> String {
        self.lookup(lang, preset_id, |l| &l.builtin_presets)
            .unwrap_or(fallback)
            .to_owned()
    }

    pub fn ui_string(&self, lang: &str, key: &str) -> &str {
        self.lookup(lang, key, |l| &l.ui).unwrap_or_default()
    }

    pub fn ui_format(&self, lang: &str, key: &str, args: &[&str]) -> String {
        let mut out = self.ui_string(lang, key).to_owned();
        for (idx, arg) in args.iter().enumerate() {
            out = out.replace(&format!("{{{idx}}}"), arg);
        }
        out
    }

    pub fn ui_strings(&self, lang: &str) -> Strings {
        self.merge_section(lang, |l| &l.ui)
    }

    pub fn builtin_preset_names(&self, lang: &str) -> Strings {
        self.merge_section(lang, |l| &l.builtin_presets)
    }

    pub fn country_name(&self, lang: &str, code: &str) -> Option<&str> {
        self.lookup(lang, code, |l| &l.countries)
    }
}

fn candidates(lang: &str) -> [&str; 3] {
    [
        lang,
        lang.split_once('-').map_or(lang, |(primary, _)| primary),
        "en",
    ]
}

pub fn resolve_localized_map<'a>(map: &'a BTreeMap<String, String>, lang: &str) -> &'a str {
    let lang = lang.to_ascii_lowercase();
    candidates(&lang)
        .into_iter()
        .filter_map(|code| map.get(code))
        .chain(map.values())
        .find(|value| !value.trim().is_empty())
        .map_or("", String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_native_name_is_rejected_and_catalog_includes_at_most_64_locales() {
        let mut catalog = LocaleCatalog::builtin();
        let builtin = catalog.available_locales();
        for name in ["x".repeat(300 * 1024), "x".repeat(65)] {
            catalog.insert(&format!(r#"{{"code":"de","nativeName":"{name}"}}"#));
            assert_eq!(catalog.available_locales(), builtin);
        }
        for i in 0..70 {
            catalog.insert(&format!(r#"{{"code":"l{i}","nativeName":"Test"}}"#));
        }
        assert_eq!(catalog.available_locales().len(), 64);
    }

    #[test]
    fn resolves_system_locale_and_provides_non_empty_ru_en_strings() {
        let catalog = LocaleCatalog::builtin();
        for (os, expected) in [
            ("ru-RU", "ru"),
            ("RU", "ru"),
            ("en-US", "en"),
            ("de-DE", "en"),
        ] {
            assert_eq!(catalog.resolve(&AppLanguage::System, os), expected);
        }
        for lang in ["ru", "en"] {
            assert_eq!(
                catalog.resolve(&AppLanguage::Locale(lang.into()), "de"),
                lang
            );
            let s = catalog.tray_strings(lang);
            for text in [
                s.settings,
                s.presets,
                s.pause,
                s.resume,
                s.exit,
                s.tip_paused,
                s.tip_new_year,
                s.tip_winter,
                s.working_scene,
            ] {
                assert!(!text.is_empty());
            }
            for id in [
                "builtin-snow-only",
                "builtin-cozy-winter",
                "builtin-quiet-work",
                "builtin-new-year",
            ] {
                assert!(
                    !catalog
                        .localized_builtin_preset_name(id, "", lang)
                        .is_empty()
                );
            }
        }
        assert_ne!(
            catalog.localized_builtin_preset_name("builtin-cozy-winter", "", "ru"),
            catalog.localized_builtin_preset_name("builtin-cozy-winter", "", "en")
        );
    }

    #[test]
    fn dynamic_locale_uses_english_for_missing_keys() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("seasonify-locales-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("de.json"),
            r#"{"code":"de","nativeName":"Deutsch",
            "tray":{"settings":"Einstellungen","workingScene":"Meine Szene"},
            "builtinPresets":{"builtin-new-year":"Neujahr"},
            "ui":{"nav.weather":"Wetter","weather.err.cityNotFound":"Stadt '{0}' nicht gefunden"},
            "countries":{"DE":"Deutschland"}}"#,
        )?;
        std::fs::write(dir.join("bad.json"), "{")?;
        std::fs::write(
            dir.join("large.json"),
            format!(
                r#"{{"code":"ja","nativeName":"{}"}}"#,
                "x".repeat(1024 * 1024)
            ),
        )?;
        let catalog = LocaleCatalog::load(&dir);
        std::fs::remove_dir_all(dir)?;
        assert_eq!(catalog.available_locales().len(), 3);
        let lang = catalog.resolve(&AppLanguage::System, "de-DE");
        assert_eq!(lang, "de");
        assert_eq!(catalog.tray_strings(lang).settings, "Einstellungen");
        assert_eq!(catalog.tray_strings(lang).working_scene, "Meine Szene");
        assert_eq!(catalog.tray_strings(lang).exit, "Exit");
        Ok(())
    }

    #[test]
    fn dynamic_locale_merges_ui_presets_and_countries() {
        let mut catalog = LocaleCatalog::builtin();
        catalog.insert(
            r#"{"code":"de","nativeName":"Deutsch",
            "builtinPresets":{"builtin-new-year":"Neujahr"},
            "ui":{"nav.weather":"Wetter","weather.err.cityNotFound":"Stadt '{0}' nicht gefunden"},
            "countries":{"DE":"Deutschland"}}"#,
        );
        let lang = catalog.resolve(&AppLanguage::System, "de-DE");
        assert_eq!(catalog.ui_string(lang, "nav.weather"), "Wetter");
        assert_eq!(catalog.ui_string(lang, "nav.system"), "System");
        assert_eq!(
            catalog.ui_format(lang, "weather.err.cityNotFound", &["Berlin"]),
            "Stadt 'Berlin' nicht gefunden"
        );
        let merged = catalog.ui_strings(lang);
        assert_eq!(
            merged.get("nav.weather").map(String::as_str),
            Some("Wetter")
        );
        assert_eq!(merged.get("nav.system").map(String::as_str), Some("System"));
        assert_eq!(
            catalog
                .builtin_preset_names(lang)
                .get("builtin-new-year")
                .map(String::as_str),
            Some("Neujahr")
        );
        assert_eq!(catalog.country_name(lang, "DE"), Some("Deutschland"));
        assert_eq!(catalog.country_name(lang, "US"), Some("United States"));
        let names = Strings::from([("de".into(), "Baum".into()), ("en".into(), "Tree".into())]);
        assert_eq!(resolve_localized_map(&names, lang), "Baum");
        assert_eq!(resolve_localized_map(&names, "de-AT"), "Baum");
        assert_eq!(resolve_localized_map(&names, "ja"), "Tree");
    }

    #[test]
    fn language_wire_codes_are_normalized_and_bounded() -> serde_json::Result<()> {
        for code in ["system", "de", "ja", "pt-br"] {
            let pref: AppLanguage = serde_json::from_value(code.to_uppercase().into())?;
            assert_eq!(serde_json::to_value(pref)?, code);
        }
        for invalid in ["", "../de", "a_b", "12345678901234567"] {
            assert!(serde_json::from_value::<AppLanguage>(invalid.into()).is_err());
        }
        Ok(())
    }
}

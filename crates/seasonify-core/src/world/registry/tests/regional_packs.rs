use super::*;

#[test]
fn regional_and_large_48_entity_v3_packs_load_cleanly() {
    let repo_packs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (disk_reg, disk_warn) = ContentRegistry::load_with_dir(&repo_packs);
    assert!(disk_warn.is_empty(), "repo packs warnings: {disk_warn:?}");
    assert!(disk_reg.get_entity("eurasia.bullfinch").is_some());
    assert!(disk_reg.get_entity("jp.shima-enaga").is_some());
    for fname in [
        "builtin/eurasia.pack.json",
        "builtin/europe.pack.json",
        "builtin/japan.pack.json",
        "builtin/north-america.pack.json",
    ] {
        let Ok(rep) = validate_pack_file(&repo_packs.join(fname)) else {
            panic!("shipped regional pack '{fname}' must pass validate_pack_file");
        };
        assert_eq!(rep.format, "pack-v3");
    }

    let mut entities_json = Vec::with_capacity(48);
    for idx in 0..48usize {
        entities_json.push(format!(
            r#"{{
              "id": "author.mass-critter-{idx}",
              "category": "groundCritter",
              "names": {{"en": "Critter {idx}", "ru": "Зверёк {idx}"}},
              "locomotion": {{ "kind": "walker", "walkSpeedDipS": 45.0, "runSpeedDipS": 90.0 }},
              "behaviors": [
                {{ "id": "rest", "priority": 20, "cooldownSec": 1.0, "maxDurationSec": 30.0,
                   "when": {{ "kind": "hostWindowEvent", "event": "closed" }},
                   "action": {{ "kind": "restInPlace", "clip": "core.songbird.idle", "minSec": 1.0, "maxSec": 4.0, "wakeOn": [{{ "kind": "carrying" }}, {{ "kind": "assemblyMissing" }}] }} }},
                {{ "id": "patrol", "priority": 10, "cooldownSec": 0.5, "maxDurationSec": 20.0,
                   "when": {{ "kind": "always" }},
                   "action": {{ "kind": "patrol", "pauseSec": 1.5 }} }}
              ],
              "visual": {{ "kind": "proceduralRig", "rigId": "builtin.meadow-hare" }}
            }}"#
        ));
    }
    let large_pack_raw = format!(
        r#"{{
          "schemaVersion": 3,
          "packId": "author.uncapped-pack",
          "names": {{"en": "Uncapped 48-Entity Pack", "ru": "Большой пак"}},
          "version": "1.0.0",
          "entities": [{}]
        }}"#,
        entities_json.join(",")
    );
    let Ok(large_pack) = ContentRegistry::parse_pack_v3_json(&large_pack_raw) else {
        panic!("48-entity v3 pack must not be capped by an obsolete entity ceiling");
    };
    assert_eq!(large_pack.entities.len(), 48);
}

fn write_tiny_png(path: &Path) -> std::io::Result<()> {
    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, 8, 8);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let Ok(mut writer) = enc.write_header() else {
            panic!("png header");
        };
        let Ok(()) = writer.write_image_data(&vec![180u8; 8 * 8 * 4]) else {
            panic!("png data");
        };
    }
    std::fs::write(path, &png_bytes)
}

#[test]
fn default_english_name_shorthand_and_subfolder_sprite_pack_load_cleanly() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!(
        "seasonify-subfolder-pack-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let sub = root.join("hedgehog");
    std::fs::create_dir_all(&sub)?;
    write_tiny_png(&sub.join("hero.png"))?;

    let pack_json = r#"{
      "schemaVersion": 3,
      "packId": "author.subfolder-hero",
      "name": "Subfolder Hero Pack",
      "version": "1.0.0",
      "toggles": [{ "id": "author.hero-toggle", "name": "Hero Toggle" }],
      "calendarOverlays": [{ "id": "author.hero-day", "name": "Hero Day", "seasons": ["winter"] }],
      "animations": [{
        "id": "author.hero.idle",
        "durationSec": 0.5,
        "loopMode": "loop",
        "spriteFrames": [{ "col": 0, "row": 0, "durationSec": 0.5 }]
      }],
      "entities": [{
        "id": "author.hero",
        "category": "groundCritter",
        "name": "Hero",
        "names": { "ru": "Герой" },
        "visual": { "kind": "spriteSheet", "sheetPath": "hero.png", "frameWPx": 8, "frameHPx": 8 },
        "animMap": { "idle": "author.hero.idle" }
      }]
    }"#;
    std::fs::write(sub.join("hero.pack.json"), pack_json)?;

    let (reg, warnings) = ContentRegistry::load_with_dir(&root);
    std::fs::remove_dir_all(&root)?;
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let Some(meta) = reg
        .pack_details()
        .iter()
        .find(|p| p.pack_id == "author.subfolder-hero")
    else {
        panic!("missing subfolder pack metadata");
    };
    assert_eq!(
        crate::i18n::resolve_localized_map(&meta.names, "de"),
        "Subfolder Hero Pack"
    );
    assert_eq!(
        crate::i18n::resolve_localized_map(&meta.toggles[0].names, "en"),
        "Hero Toggle"
    );

    let Some(ent) = reg.get_entity("author.hero") else {
        panic!("missing author.hero entity");
    };
    assert_eq!(crate::i18n::resolve_localized_map(&ent.names, "en"), "Hero");
    assert_eq!(
        crate::i18n::resolve_localized_map(&ent.names, "ru"),
        "Герой"
    );
    assert_eq!(crate::i18n::resolve_localized_map(&ent.names, "ja"), "Hero");
    assert!(
        reg.compiled_for("author.hero")
            .and_then(|c| c.sprite_sheet_id)
            .is_some()
    );
    assert!(reg.previews.contains_key("author.hero"));

    let bad_name = r#"{"schemaVersion":3,"packId":"author.bad","name":123,"version":"1.0.0"}"#;
    assert!(ContentRegistry::parse_pack_v3_json(bad_name).is_err());
    Ok(())
}

fn step_hedgehog_range(
    world: &mut crate::simulation::SimulationWorld,
    obs: &crate::geometry::DesktopObservation,
    prefs: &crate::config::AppPreferences,
    scene: &crate::config::EditablePreset,
    ticks: std::ops::Range<u64>,
    target_frame: (u16, u16),
) -> (
    HashSet<(u16, u16)>,
    Option<crate::geometry::LocalPointPx>,
    Option<crate::render::EntityVisual>,
) {
    use crate::render::EntityVisualKind;
    use crate::simulation::{FixedTick, SimInput};

    let mut seen = HashSet::new();
    let mut last_pos = None;
    let mut matched = None;
    for tick_idx in ticks {
        let Some(tick) = FixedTick::new(tick_idx, 1.0 / 60.0) else {
            panic!("fixed tick");
        };
        let frames = world.step(
            tick,
            &SimInput {
                observation: obs,
                preferences: prefs,
                active_scene: scene,
            },
        );
        if let Some(ent) = frames[0]
            .entities
            .iter()
            .find(|e| e.entity_id.as_ref() == "critter.woodland-hedgehog")
            && let EntityVisualKind::Sprite { col, row, .. } = &ent.visual
        {
            seen.insert((*col, *row));
            last_pos = Some(ent.pos);
            if (*col, *row) == target_frame {
                matched = Some(ent.clone());
            }
        }
    }
    (seen, last_pos, matched)
}

fn assert_hedgehog_renders(
    mut walk: crate::render::EntityVisual,
    mut curl: crate::render::EntityVisual,
) {
    use crate::geometry::{Dpi, LocalPointPx, MonitorInstanceId};
    use crate::offscreen::SoftwareSurface;
    use crate::painter::WinterScenePainter;
    use crate::render::{MonitorFrame, RenderThemeId};
    use crate::traits::ScenePainter;

    walk.pos = LocalPointPx { x: 64.0, y: 88.0 };
    walk.scale = 0.65;
    walk.facing_right = true;
    curl.pos = LocalPointPx { x: 156.0, y: 88.0 };
    curl.scale = 0.65;
    curl.facing_right = false;

    let frame = MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 220,
        height_px: 110,
        dpi: Dpi::default(),
        theme: RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: Vec::new(),
        decor: Vec::new(),
        atmosphere: Vec::new(),
        particles: Vec::new(),
        entities: vec![walk, curl],
    };
    let mut painter = WinterScenePainter::new();
    let mut surf = SoftwareSurface::new(220, 110);
    assert!(painter.draw(&frame, &mut surf).is_ok());
    let non_zero = surf
        .pixels_bgra()
        .chunks_exact(4)
        .filter(|p| p[3] > 20)
        .count();
    assert!(
        non_zero > 500,
        "rendered hedgehog pixels too low: {non_zero}"
    );
    if let Ok(out_path) = std::env::var("SEASONIFY_DUMP_HEDGEHOG") {
        let _ = std::fs::write(out_path, surf.to_png_over_bg(28, 39, 58));
    }
}

#[test]
fn shipped_hedgehog_pack_spawns_walks_curls_and_renders() {
    use crate::config::{AppPreferences, PresetDefinition};
    use crate::geometry::{
        CursorSample, DesktopObservation, DesktopPointPx, DesktopRectPx, DisplayKey, Dpi,
        MonitorInstanceId, MonitorState,
    };
    use crate::simulation::SimulationWorld;

    let repo_packs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, warnings) = ContentRegistry::load_with_dir(&repo_packs);
    assert!(warnings.is_empty(), "repo packs warnings: {warnings:?}");
    assert!(reg.get_entity("critter.woodland-hedgehog").is_some());
    assert!(reg.previews.contains_key("critter.woodland-hedgehog"));

    let mut world = SimulationWorld::new(42);
    world.set_content_registry(Arc::new(reg));
    let monitor = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("M1".into()),
        friendly_name: "Monitor 1".into(),
        bounds: DesktopRectPx::new(0, 0, 1280, 720),
        work_area: DesktopRectPx::new(0, 0, 1280, 680),
        taskbar_rect: Some(DesktopRectPx::new(0, 680, 1280, 720)),
        dpi: Dpi::default(),
    };
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::cozy_winter().spec;
    let mut obs = DesktopObservation {
        topology_epoch: 1,
        monitors: vec![monitor],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 10, y: 10 },
            observed_ms: 0,
        }),
        ..Default::default()
    };

    let (seen, last_pos, walk_visual) =
        step_hedgehog_range(&mut world, &obs, &prefs, &scene, 0..360, (1, 0));
    assert!(
        seen.contains(&(1, 0)) || seen.contains(&(0, 1)),
        "hedgehog must animate walking frames, saw: {seen:?}"
    );
    let Some(pos) = last_pos else {
        panic!("hedgehog never spawned");
    };
    let Some(walk_visual) = walk_visual else {
        panic!("missing walking sprite visual");
    };

    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx {
            x: pos.x.round() as i32,
            y: (pos.y - 10.0).round() as i32,
        },
        observed_ms: 6000,
    });
    let (_, _, curl_visual) =
        step_hedgehog_range(&mut world, &obs, &prefs, &scene, 360..540, (1, 1));
    let Some(curl_visual) = curl_visual else {
        panic!("hedgehog must curl into frame (1, 1) when cursor approaches");
    };
    assert_hedgehog_renders(walk_visual, curl_visual);
}

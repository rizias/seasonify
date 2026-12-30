use super::*;

const SAMPLE_PREVIEW_PACK_JSON: &str = r#"{
  "schemaVersion": 3,
  "packId": "preview-sprite-pet",
  "version": "1.0.0",
  "names": {"en": "Preview Test", "ru": "Тест превью"},
  "animations": [{
    "id": "preview.pet.walk",
    "durationSec": 0.4,
    "loopMode": "loop",
    "spriteFrames": [
      { "col": 0, "row": 0, "durationSec": 0.2 },
      { "col": 1, "row": 0, "durationSec": 0.2 }
    ]
  }],
  "entities": [{
    "id": "pet.preview-kitten",
    "category": "pet",
    "names": {"en": "Preview Kitten", "ru": "Превью-котёнок"},
    "regionLabels": {"en": "Test", "ru": "Тест"},
    "regions": ["*"],
    "seasons": ["summer"],
    "tags": ["pet"],
    "locomotion": { "kind": "walker", "walkSpeedDipS": 48.0, "runSpeedDipS": 118.0, "maxJumpGapDip": 90.0 },
    "visual": {
      "kind": "spriteSheet",
      "sheetPath": "sprites/pet.png",
      "frameWPx": 16,
      "frameHPx": 16,
      "pixelArt": true
    },
    "animMap": { "move": "preview.pet.walk" },
    "behaviors": []
  }]
}"#;

#[test]
fn configure_preview_pack_loads_pack_and_spawns_preview_entity_in_sandbox_world() {
    let dir = std::env::temp_dir().join(format!(
        "seasonify_sandbox_preview_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sprites")).unwrap();

    let rgba = vec![255u8; 32 * 16 * 4];
    let png = seasonify_core::encode_png_rgba(32, 16, &rgba);
    std::fs::write(dir.join("sprites/pet.png"), png).unwrap();

    let pack_path = dir.join("draft_with_bom.json");
    let with_bom = format!("\u{feff}{SAMPLE_PREVIEW_PACK_JSON}");
    std::fs::write(&pack_path, with_bom).unwrap();

    let mut scene = PresetDefinition::new_year().spec;
    let reg = configure_preview_pack(&pack_path, &mut scene).unwrap();
    assert_eq!(scene.climate_mode, ClimateMode::Sandbox);
    assert!(
        scene
            .pinned_out_of_season
            .contains(&"pet.preview-kitten".to_string())
    );

    let mut world = SimulationWorld::new(2026);
    world.set_content_registry(reg);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("SANDBOX-1".into()),
            friendly_name: "Sandbox".into(),
            bounds: DesktopRectPx::new(0, 0, SANDBOX_W, SANDBOX_H),
            work_area: DesktopRectPx::new(0, 0, SANDBOX_W, TASKBAR_Y),
            taskbar_rect: Some(DesktopRectPx::new(0, TASKBAR_Y, SANDBOX_W, SANDBOX_H)),
            dpi: Dpi::default(),
        }],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let frames = world.step(
        FixedTick {
            tick_index: 1,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );
    assert!(
        frames[0]
            .entities
            .iter()
            .any(|e| Some(e.def) == world.content_registry().def_id_for("pet.preview-kitten")),
        "previewed pack entity MUST spawn & emit in sandbox frames"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

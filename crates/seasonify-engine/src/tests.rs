use super::*;

#[test]
fn parses_valid_sandbox_and_watchdog() {
    let plan = LaunchPlan::parse([
        "Seasonify.exe".into(),
        "--sandbox".into(),
        "--test-run".into(),
        "15s".into(),
    ])
    .unwrap();
    assert_eq!(plan.mode, RunMode::Sandbox);
    assert_eq!(plan.watchdog, Some(Duration::from_secs(15)));
}

#[test]
fn rejects_swallowed_flag_or_invalid_duration() {
    assert_eq!(
        LaunchPlan::parse([
            "Seasonify.exe".into(),
            "--test-run".into(),
            "--sandbox".into()
        ]),
        Err(CliError::MissingValue("--test-run".into()))
    );
    assert!(matches!(
        LaunchPlan::parse(["Seasonify.exe".into(), "--test-run".into(), "15sss".into()]),
        Err(CliError::InvalidDuration(_))
    ));
    assert!(matches!(
        LaunchPlan::parse(["Seasonify.exe".into(), "--test-run".into(), "0s".into()]),
        Err(CliError::InvalidDuration(_))
    ));
    assert!(matches!(
        LaunchPlan::parse(["Seasonify.exe".into(), "--bogus".into()]),
        Err(CliError::UnknownFlag(_))
    ));
}

const SAMPLE_VALIDATE_PACK_JSON: &str = r#"{
  "schemaVersion": 3,
  "packId": "community-sprite-pet",
  "version": "1.0.0",
  "names": {"en": "Test Sprite Pet", "ru": "Тестовый спрайт-питомец"},
  "animations": [{
    "id": "community.pet.walk",
    "durationSec": 0.4,
    "loopMode": "loop",
    "spriteFrames": [
      { "col": 0, "row": 0, "durationSec": 0.2 },
      { "col": 1, "row": 0, "durationSec": 0.2 }
    ]
  }],
  "entities": [{
    "id": "pet.community-sprite",
    "category": "pet",
    "names": {"en": "Sprite Kitten", "ru": "Спрайт-котёнок"},
    "regionLabels": {"en": "Community", "ru": "Комьюнити"},
    "regions": ["*"],
    "seasons": ["winter", "spring", "summer", "autumn"],
    "tags": ["pet", "kitten"],
    "locomotion": { "kind": "walker", "walkSpeedDipS": 48.0, "runSpeedDipS": 118.0, "maxJumpGapDip": 90.0 },
    "visual": {
      "kind": "spriteSheet",
      "sheetPath": "sprites/pet.png",
      "frameWPx": 16,
      "frameHPx": 16,
      "pixelArt": true
    },
    "animMap": { "move": "community.pet.walk" },
    "behaviors": []
  }]
}"#;

#[test]
fn parses_validate_pack_flag_and_validates_real_v3_sprite_pack() {
    let plan = LaunchPlan::parse([
        "Seasonify.exe".into(),
        "--validate-pack".into(),
        "custom.pack.json".into(),
    ])
    .unwrap();
    assert_eq!(
        plan.mode,
        RunMode::ValidatePack(PathBuf::from("custom.pack.json"))
    );
    assert_eq!(
        LaunchPlan::parse(["Seasonify.exe".into(), "--validate-pack".into()]),
        Err(CliError::MissingValue("--validate-pack".into()))
    );

    let dir = std::env::temp_dir().join(format!(
        "seasonify_validate_pack_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sprites")).unwrap();

    let rgba = vec![255u8; 32 * 16 * 4];
    let png = seasonify_core::encode_png_rgba(32, 16, &rgba);
    std::fs::write(dir.join("sprites/pet.png"), png).unwrap();

    let pack_path = dir.join("community-sprite-pet.pack.json");
    std::fs::write(&pack_path, SAMPLE_VALIDATE_PACK_JSON).unwrap();

    let msg = format_pack_validation_report(&pack_path).unwrap();
    assert!(msg.starts_with("PACK VALIDATION PASS:"), "got: {msg}");
    assert!(msg.contains("atlases=1"));

    let bad_frame_path = dir.join("bad-frame.pack.json");
    std::fs::write(
        &bad_frame_path,
        SAMPLE_VALIDATE_PACK_JSON.replace("\"col\": 1", "\"col\": 5"),
    )
    .unwrap();
    let err = format_pack_validation_report(&bad_frame_path).unwrap_err();
    assert!(err.contains("exceeds sprite sheet grid"), "got: {err}");

    let bad_path = dir.join("bad-path.pack.json");
    std::fs::write(
        &bad_path,
        SAMPLE_VALIDATE_PACK_JSON.replace("sprites/pet.png", "../evil.png"),
    )
    .unwrap();
    assert!(format_pack_validation_report(&bad_path).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parses_perf_bench_and_validate_packs_and_runs_bench_fast() {
    let plan = LaunchPlan::parse([
        "Seasonify.exe".into(),
        "--perf-bench".into(),
        "2s".into(),
        "--stress-max".into(),
    ])
    .unwrap();
    assert_eq!(
        plan.mode,
        RunMode::PerfBench {
            duration: Duration::from_secs(2),
            stress_max: true,
        }
    );
    let plan_dir = LaunchPlan::parse(["Seasonify.exe".into(), "--validate-packs".into()]).unwrap();
    assert_eq!(plan_dir.mode, RunMode::ValidatePacksDir);
    let scan_root =
        std::env::temp_dir().join(format!("seasonify_scan_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scan_root);
    std::fs::create_dir_all(scan_root.join("nested")).unwrap();
    std::fs::create_dir_all(scan_root.join("builtin")).unwrap();
    std::fs::create_dir_all(scan_root.join("examples")).unwrap();
    std::fs::write(scan_root.join("root.pack.json"), "{}").unwrap();
    std::fs::write(scan_root.join("nested/child.pack.json"), "{}").unwrap();
    std::fs::write(scan_root.join("builtin/core.pack.json"), "{}").unwrap();
    std::fs::write(scan_root.join("examples/demo.pack.json"), "{}").unwrap();
    let found = collect_external_pack_paths(&scan_root);
    let _ = std::fs::remove_dir_all(&scan_root);
    assert_eq!(found.len(), 2, "expected root + nested packs: {found:?}");
    let json = crate::bench::run_perf_bench(Duration::from_millis(80), true);
    assert!(json.contains("\"stressMax\":true"), "got: {json}");
    assert!(json.contains("\"taskbarOverlapPx\":0"), "got: {json}");
    assert!(json.contains("\"simAvgMs\":"), "got: {json}");
    assert!(json.contains("\"renderAvgMs\":"), "got: {json}");
    assert!(
        !json.contains("\"nonTransparentPx\":0,"),
        "painter must draw visible pixels: {json}"
    );
}

#[test]
fn parses_web_ui_test_server_flag_and_rejects_missing_dir() {
    let plan = LaunchPlan::parse([
        "Seasonify.exe".into(),
        "--web-ui-test-server".into(),
        "tmp_data".into(),
        "--test-run".into(),
        "15s".into(),
    ])
    .unwrap();
    assert_eq!(
        plan.mode,
        RunMode::WebUiTestServer(PathBuf::from("tmp_data"))
    );
    assert_eq!(plan.watchdog, Some(Duration::from_secs(15)));
    assert_eq!(
        LaunchPlan::parse(["Seasonify.exe".into(), "--web-ui-test-server".into()]),
        Err(CliError::MissingValue("--web-ui-test-server".into()))
    );
}

#[test]
fn parses_help_and_version_flags() {
    for flag in ["--help", "-h"] {
        assert_eq!(
            LaunchPlan::parse(["Seasonify.exe".into(), flag.into()])
                .unwrap()
                .mode,
            RunMode::Help
        );
    }
    for flag in ["--version", "-V"] {
        assert_eq!(
            LaunchPlan::parse(["Seasonify.exe".into(), flag.into()])
                .unwrap()
                .mode,
            RunMode::Version
        );
    }
}

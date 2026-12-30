use super::*;
use crate::geometry::{SurfaceKey, VisibleSupport};
use crate::world::systems::particle_system::pool::ParticlePool;
use serde_json::json;
use std::sync::Arc;

#[test]
fn weather_uses_any_matching_mapping_and_keeps_unmapped_layers() -> Result<(), String> {
    let mut layers: Vec<_> = (0..64)
        .map(|i| {
            json!({
                "id":format!("test.tint-{i}"), "kind":"tint", "alpha":1,
                "colorHex":format!("#1234{i:02x}")
            })
        })
        .collect();
    layers[2]["paletteByTheme"] = json!({"pixel":["#1234fe"]});
    layers[3]["seasons"] = json!(["winter"]);
    layers[4]["when"] = json!({"weather":["snow"]});
    let reg = registry_for(
        &json!({
            "schemaVersion":3, "packId":"test.layers", "names": {"en": "A", "ru": "A"},"version":"1",
            "toggles":[{"id":"test.off","names": {"en": "off", "ru": "off"},"default":false}],
            "atmosphere":layers,
            "weather":[
                {"when":{"modes":["snow"]},"atmosphere":["test.tint-0","test.tint-63"]},
                {"when":{"modes":["rain"]},"atmosphere":["test.tint-63","test.tint-63"]},
                {"when":{},"gate":"test.off","atmosphere":["test.tint-0"]}
            ]
        })
        .to_string(),
        false,
    )?;
    assert!(reg.atmosphere_layers().len() > 64);
    let mon = test_mon(1, 0, 640, 480);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    let climate = summer_climate(false);
    let mut arena = WorldArena::new();
    for (mode, first, last) in [
        (PrecipitationMode::Rain, false, true),
        (PrecipitationMode::Off, false, false),
        (PrecipitationMode::Snow, true, true),
    ] {
        scene.precipitation = mode;
        scene.theme = if mode == PrecipitationMode::Rain {
            crate::RenderThemeId::PixelArt
        } else {
            crate::RenderThemeId::CompactCozy
        };
        arena.step_with_context(&context(&reg, &scene, &monitors, &climate));
        let mut visuals = Vec::new();
        arena.atmosphere.emit(mon.id, &mut visuals);
        let visible = |id| {
            visuals.iter().any(|v| {
                matches!(v, AtmosphereVisual::Tint {
                    color_rgba: [0x12, 0x34, n, _], ..
                } if *n == id)
            })
        };
        assert_eq!(visible(0), first);
        assert_eq!(visible(63), last);
        assert!(visible(1));
        assert_eq!(visible(2), mode != PrecipitationMode::Rain);
        assert_eq!(visible(0xfe), mode == PrecipitationMode::Rain);
        assert!(!visible(3) && !visible(4));
    }
    Ok(())
}

#[test]
fn empty_window_media_allocate_heights_only_on_deposit() -> Result<(), String> {
    let media: Vec<_> = (0..32)
        .map(|i| {
            json!({
                "id":format!("test.layer-{i}"),"seasons":[],"maxHeightDip":8,
                "growthMode":"fallingDeposit","renderStyle":"smoothDrift",
                "primaryColor":"#abcdef","highlightColor":"#ffffff","shadowColor":"#123456"
            })
        })
        .collect();
    let reg = Arc::new(registry_for(
        &json!({
            "schemaVersion":3,"packId":"test.cover","names": {"en": "A", "ru": "A"},"version":"1",
            "surfaceMedia":media
        })
        .to_string(),
        false,
    )?);
    let mon = test_mon(1, 0, 1920, 1080);
    let window = make_test_window(1, DesktopRectPx::new(0, 200, 1920, 500), false);
    let surface = SurfaceKey::Window { id: window.id };
    let ledges = [VisibleSupport {
        surface,
        monitor: mon.id,
        x_start: 0,
        x_end: 1920,
        baseline_y: 200,
    }];
    let mut scene = make_summer_scene();
    scene.layers.window_accumulation = true;
    let climate = summer_climate(false);
    let tick = CoverTick {
        monitor: &mon,
        scene: &scene,
        climate: &climate,
        registry: &reg,
        ledges: &ledges,
        dt: crate::FixedTick::HZ_60,
    };
    let mut field = CoverField::default();
    let mut pool = ParticlePool::new(1, reg.clone(), Arc::default());
    let mut sync = |field: &mut CoverField| {
        field.sync_windows(
            &tick,
            &TopologyState::default(),
            std::slice::from_ref(&window),
            &std::collections::HashMap::default(),
            &mut pool,
            &mut WorldCommandBuffer::default(),
        );
    };
    sync(&mut field);
    let span = [0.0, 1920.0];
    let reference = SurfaceRef::WindowTop(window.id);
    let first = reg.medium_id_for("test.layer-0").ok_or("missing medium")?;
    field.deposit(mon.id, surface, first, 30.0, 0.0);
    sync(&mut field);
    for i in 0..32 {
        let id = reg
            .medium_id_for(&format!("test.layer-{i}"))
            .ok_or("missing medium")?;
        assert!(field.heights(&mon, reference, id, span).is_empty());
    }
    field.deposit(mon.id, surface, first, 30.0, 2.0);
    assert_eq!(field.depth_dip(&mon, reference, first, span), 2.0);
    sync(&mut field);
    assert!(field.depth_dip(&mon, reference, first, span) > 0.0);
    Ok(())
}

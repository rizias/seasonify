use crate::world::ContentRegistry;
use crate::{
    AppPreferences, ClimateMode, DesktopObservation, PrecipitationMode, PresetDefinition,
    RenderThemeId, SeasonId, SimulationWorld,
};

use super::{mon_1080p_96dpi, step_n};

#[test]
fn pack_weather_uses_authored_motion_colors_and_impact_during_season_handover() -> Result<(), String>
{
    let pack = ContentRegistry::parse_pack_v3_json(
        r##"{
        "schemaVersion": 3, "packId": "test.handover", "kind": "addon",
        "names": {"en": "Test", "ru": "Test"}, "version": "1",
        "particles": [
            {"id":"test.grain","shape":{"kind":"dot"},"sizeDip":[6,6],"colors":["#A02010"],
             "paletteByTheme":{"fluent":["#123456"]},"velocityYDipS":[400,400],"windFactor":0,
             "onHit":{"emitParticle":"test.bounce","emitCount":2}},
            {"id":"test.bounce","shape":{"kind":"dot"},"velocityYDipS":[-40,-40],
             "sizeDip":[2,2],"lifetimeSec":[1,1],"colors":["#ABCDEF"]}
        ],
        "weather":[{"when":{"seasons":["summer"],"modes":["auto"]},
                    "precipitation":[{"particle":"test.grain","ratePerSecPerKpx":32}]}]
    }"##,
    )?;
    let mut warnings = Vec::new();
    let reg = ContentRegistry::build_from_packs(vec![pack], None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(std::sync::Arc::new(reg));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.precipitation = PrecipitationMode::Auto;
    scene.intensity_pct = 100;
    scene.theme = RenderThemeId::NeutralFluent;
    scene.layers.storm_cloud = false;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    let summer = step_n(&mut world, 60, &obs, &prefs, &scene);
    let grains: Vec<_> = summer[0]
        .particles
        .iter()
        .filter(|p| p.appearance.id == "test.grain")
        .collect();
    assert!(!grains.is_empty());
    assert!(
        grains
            .iter()
            .all(|p| p.color_rgba == [0x12, 0x34, 0x56, 255]
                && p.radius == 3.0
                && p.velocity == [0.0, 400.0])
    );
    assert!(
        summer[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "test.bounce"
                && p.velocity[1] == -40.0
                && p.color_rgba == [0xab, 0xcd, 0xef, 255])
    );

    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Winter,
    };
    let overlap = step_n(&mut world, 1, &obs, &prefs, &scene);
    for id in ["test.grain", "builtin.snowflake"] {
        assert!(overlap[0].particles.iter().any(|p| p.appearance.id == id));
    }
    let winter = step_n(&mut world, 65, &obs, &prefs, &scene);
    assert!(
        winter[0]
            .particles
            .iter()
            .all(|p| p.appearance.id != "test.grain")
    );
    Ok(())
}

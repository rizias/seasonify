use super::*;
use crate::PresetDefinition;

#[test]
fn calm_wind_is_strictly_slower_than_breeze_and_blizzard() {
    let mut world = SimulationWorld::new(7);
    let mut scene = PresetDefinition::snow_only().spec;
    for t in [0.0_f32, 1.5, 4.0, 7.5] {
        world.sim_time_sec = t;
        scene.weather_style = WeatherStyle::Calm;
        let calm = world.compute_tick_wind_vx(&scene, false);
        scene.weather_style = WeatherStyle::Thaw;
        let breeze = world.compute_tick_wind_vx(&scene, false);
        scene.weather_style = WeatherStyle::Blizzard;
        let blizzard = world.compute_tick_wind_vx(&scene, true);
        assert!(
            calm < breeze && breeze < blizzard,
            "at t={t}: expected calm({calm}) < breeze({breeze}) < blizzard({blizzard})"
        );
    }
}

fn single_monitor_obs() -> DesktopObservation {
    use crate::{DisplayKey, Dpi, MonitorState, WindowGeometry, WindowSurface};
    DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("TEST-M1".into()),
            friendly_name: "Primary".into(),
            bounds: DesktopRectPx::new(0, 0, 1920, 1080),
            work_area: DesktopRectPx::new(0, 0, 1920, 1040),
            taskbar_rect: Some(DesktopRectPx::new(0, 1040, 1920, 1080)),
            dpi: Dpi { x: 96, y: 96 },
        }],
        windows_front_to_back: vec![WindowSurface {
            id: WindowInstanceId {
                token: 1,
                generation: 1,
            },
            geometry: WindowGeometry {
                visible_frame: DesktopRectPx::new(200, 200, 1200, 760),
                client_rect: None,
            },
            is_own_overlay: false,
            is_shell_desktop: false,
            is_cloaked: false,
            is_minimized: false,
            is_foreground: true,
            is_maximized_with_chrome: false,
        }],
        cursor: None,
    }
}

#[test]
fn adding_manual_entity_in_composition_preserves_falling_snowflakes() {
    use crate::{AmbientCadence, PackSelection, WeatherSource};
    let mut world = SimulationWorld::new(42);
    let obs = single_monitor_obs();
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::snow_only().spec;
    scene.composition = Some(SceneComposition {
        content: ContentSelection::Mix { packs: Vec::new() },
        weather_source: WeatherSource::BuiltIn,
        style_source: crate::StyleSource::Manual,
        auto_percher_total: 0,
        ambient_cadence: AmbientCadence::Always,
        inactive_frost: InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    let mut frames = Vec::new();
    for i in 1..=60 {
        world.step_into(
            FixedTick {
                tick_index: i,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    let before = world.telemetry().live_particles;
    assert!(before > 0, "expected falling snow particles before edit");

    let mut entities = std::collections::BTreeMap::new();
    entities.insert(
        "eurasia.bullfinch".to_string(),
        PopulationRule::Desktop { count: 1 },
    );
    if let Some(comp) = scene.composition.as_mut() {
        comp.content = ContentSelection::Mix {
            packs: vec![PackSelection {
                pack_id: "builtin-eurasia-winter".to_string(),
                default_population: PopulationRule::Off,
                entities,
                ignore_season: true,
            }],
        };
    }
    for i in 61..=62 {
        world.step_into(
            FixedTick {
                tick_index: i,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    let after = world.telemetry().live_particles;
    assert!(
        after >= before / 2,
        "adding entity must preserve falling snowflakes: before={before}, after={after}"
    );
    let bullfinch_live = world
        .scene_status(&scene)
        .entities
        .iter()
        .find(|e| e.entity_id == "eurasia.bullfinch")
        .map_or(0, |e| e.live_total);
    assert_eq!(bullfinch_live, 1, "expected bullfinch to spawn too");
}

#[test]
fn manual_woodpecker_spawns_on_window_without_tree() {
    use crate::{AmbientCadence, PackSelection, WeatherSource};
    let mut world = SimulationWorld::new(99);
    let obs = single_monitor_obs();
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::snow_only().spec;
    let mut entities = std::collections::BTreeMap::new();
    entities.insert(
        "forest.woodpecker".to_string(),
        PopulationRule::Desktop { count: 1 },
    );
    scene.composition = Some(SceneComposition {
        content: ContentSelection::Mix {
            packs: vec![PackSelection {
                pack_id: "builtin-core".to_string(),
                default_population: PopulationRule::Off,
                entities,
                ignore_season: true,
            }],
        },
        weather_source: WeatherSource::BuiltIn,
        style_source: crate::StyleSource::Manual,
        auto_percher_total: 0,
        ambient_cadence: AmbientCadence::Always,
        inactive_frost: InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    let mut frames = Vec::new();
    for i in 1..=5 {
        world.step_into(
            FixedTick {
                tick_index: i,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    let status = world.scene_status(&scene);
    let live = status
        .entities
        .iter()
        .find(|e| e.entity_id == "forest.woodpecker")
        .map_or(0, |e| e.live_total);
    assert_eq!(
        live, 1,
        "manual woodpecker must spawn even without any tree entity"
    );
}

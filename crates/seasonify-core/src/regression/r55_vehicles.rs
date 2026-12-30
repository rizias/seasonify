use std::sync::Arc;

use crate::config::{AppPreferences, ClimateMode, EditablePreset, PresetDefinition};
use crate::geometry::{
    DesktopObservation, DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState,
};
use crate::packs::SeasonId;
use crate::simulation::SimulationWorld;
use crate::world::{CategorySelection, ContentRegistry, EntityCategory};

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    seed_ground_snow, seed_window_snow, step_n, win_rect,
};

#[test]
fn r_55_snowplow_clears_taskbar_drift_deeply_and_sprays_arcing_snow() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        seed_ground_snow(&mut world, &mon, 16.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_snowplow_scene(true);
        scene.drift_height_px = 16;

        let init = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&init[0]).taskbar_cover_max_height("snow") >= 15.0);

        let (saw_plow, saw_arcing_spray) =
            run_plow_pass_and_observe(&mut world, &obs, &prefs, &scene);
        assert!(saw_plow, "seed {seed}: snowplow must drive across taskbar");
        assert!(
            saw_arcing_spray,
            "seed {seed}: snowplow must spray arcing snow slabs"
        );

        let after = step_n(&mut world, 1, &obs, &prefs, &scene);
        let after_probe = FrameProbe::new(&after[0]);
        assert_eq!(after_probe.entity_count("vehicle.winter-snowplow"), 0);
        assert!(after_probe.taskbar_cover_max_height("snow") <= 0.5);

        scene.layers.taskbar_cleaner = false;
        seed_ground_snow(&mut world, &mon, 16.0);
        let disabled = step_n(&mut world, 180, &obs, &prefs, &scene);
        let disabled_probe = FrameProbe::new(&disabled[0]);
        assert_eq!(disabled_probe.entity_count("vehicle.winter-snowplow"), 0);
        assert!(disabled_probe.taskbar_cover_max_height("snow") >= 15.0);
    }
}

fn run_plow_pass_and_observe(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (bool, bool) {
    let mut saw_plow = false;
    let mut saw_arcing_spray = false;
    for _ in 0..800 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        if let Some(plow) = p.entities_of("vehicle.winter-snowplow").first() {
            assert_eq!(plow.pose_tag, "driving");
            saw_plow = true;
        }
        if p.particles_of("slab").iter().any(|s| s.pos.y < 1028.0) {
            saw_arcing_spray = true;
        }
        if saw_plow && p.entity_count("vehicle.winter-snowplow") == 0 {
            break;
        }
    }
    (saw_plow, saw_arcing_spray)
}

#[test]
fn r_56_single_snowplow_crosses_two_monitors_sequentially() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let dual = dual_4k_125_and_left_1080p_100();
        seed_ground_snow(&mut world, &dual[0], 18.0);
        seed_ground_snow(&mut world, &dual[1], 18.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: dual,
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = calm_snowplow_scene(true);

        let (first_left, first_right) =
            observe_dual_monitor_plow_order(&mut world, &obs, &prefs, &scene);
        assert!(
            first_left < first_right,
            "seed {seed}: left monitor must be plowed before right ({first_left} vs {first_right})"
        );

        let done = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&done[1]).taskbar_cover_max_height("snow") <= 0.5);
        assert!(FrameProbe::new(&done[0]).taskbar_cover_height_at_x("snow", 400.0) <= 0.5);
        assert!(FrameProbe::new(&done[0]).taskbar_cover_height_at_x("snow", 2400.0) <= 0.5);
    }
}

fn observe_dual_monitor_plow_order(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (usize, usize) {
    let mut first_left = usize::MAX;
    let mut first_right = usize::MAX;
    for tick in 0..2400 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p_right = FrameProbe::new(&f[0]);
        let p_left = FrameProbe::new(&f[1]);
        let plows_right = p_right.entities_of("vehicle.winter-snowplow");
        let plows_left = p_left.entities_of("vehicle.winter-snowplow");
        assert!(plows_left.len() <= 1 && plows_right.len() <= 1);
        if let (Some(lp), Some(rp)) = (plows_left.first(), plows_right.first()) {
            let left_world_x = -1920.0 + lp.pos.x;
            let right_world_x = rp.pos.x;
            assert!(
                (left_world_x - right_world_x).abs() < 0.05,
                "both monitors must render the single straddling snowplow"
            );
        }
        if !plows_left.is_empty() && first_left == usize::MAX {
            first_left = tick;
        }
        if plows_right.iter().any(|p| p.pos.x > 80.0) && first_right == usize::MAX {
            first_right = tick;
        }
        if first_right != usize::MAX && plows_left.is_empty() && plows_right.is_empty() {
            break;
        }
    }
    assert_ne!(first_left, usize::MAX);
    assert_ne!(first_right, usize::MAX);
    (first_left, first_right)
}

#[test]
fn r_57_snowplow_triggers_and_clears_small_4px_and_5px_drifts_on_both_monitors() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let left = make_96dpi_monitor(1, -2000);
        let right = make_96dpi_monitor(2, 0);
        seed_ground_snow(&mut world, &left, 4.0);
        seed_ground_snow(&mut world, &right, 5.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![left, right],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_snowplow_scene(true);
        scene.drift_height_px = 4;

        let mut saw_left = false;
        let mut saw_right = false;
        for _ in 0..1800 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let c0 = FrameProbe::new(&f[0]).entity_count("vehicle.winter-snowplow");
            let c1 = FrameProbe::new(&f[1]).entity_count("vehicle.winter-snowplow");
            saw_left |= c0 == 1;
            saw_right |= c1 == 1;
            if saw_right && c0 == 0 && c1 == 0 {
                break;
            }
        }
        assert!(saw_left && saw_right);
        let done = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&done[0]).taskbar_cover_max_height("snow") <= 0.5);
        assert!(FrameProbe::new(&done[1]).taskbar_cover_max_height("snow") <= 0.5);
    }
}

#[test]
fn r_58_snowplow_flings_snow_and_resting_hat_over_taskbar_past_screen_bottom() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 300, 320, 700, 620, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_snowplow_scene(false);
        scene.bird_count = 3;
        scene.layers.snowman_builder = true;

        land_missed_hat_on_taskbar(&mut world, &mut obs, &prefs, &mut scene);

        seed_ground_snow(&mut world, &mon, 14.0);
        scene.layers.taskbar_cleaner = true;
        let (saw_slab_past_tb, saw_hat_flung) =
            observe_snow_and_hat_flung_over_taskbar(&mut world, &obs, &prefs, &scene);
        assert!(
            saw_slab_past_tb,
            "seed {seed}: snow slabs must pass taskbar"
        );
        assert!(
            saw_hat_flung,
            "seed {seed}: resting hat must fling over taskbar"
        );

        let end = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&end[0]).entity_count("prop.falling-hat"), 0);
    }
}

fn land_missed_hat_on_taskbar(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &mut EditablePreset,
) {
    let mut hat_spawned = false;
    for _ in 0..1000 {
        let f = step_n(world, 1, obs, prefs, scene);
        if FrameProbe::new(&f[0])
            .entities_of("prop.falling-hat")
            .iter()
            .any(|h| h.airborne)
        {
            hat_spawned = true;
            break;
        }
    }
    assert!(hat_spawned, "snowman assembly must trigger a falling hat");

    obs.seq += 1;
    obs.windows_front_to_back.clear();
    scene.bird_count = 0;

    let mut landed = false;
    for _ in 0..600 {
        let f = step_n(world, 1, obs, prefs, scene);
        if FrameProbe::new(&f[0])
            .entities_of("prop.falling-hat")
            .iter()
            .any(|h| h.pose_tag == "resting")
        {
            landed = true;
            break;
        }
    }
    assert!(landed, "missed hat must come to rest on taskbar");
}

fn observe_snow_and_hat_flung_over_taskbar(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (bool, bool) {
    let mut saw_slab_below_top = false;
    let mut saw_hat_flung = false;
    for _ in 0..950 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        saw_slab_below_top |= p.particles_of("slab").iter().any(|s| s.pos.y > 1042.0);
        saw_hat_flung |= p
            .entities_of("prop.falling-hat")
            .iter()
            .any(|h| h.airborne && h.pos.y > 1042.0);
        if saw_hat_flung && p.entity_count("prop.falling-hat") == 0 {
            break;
        }
    }
    (saw_slab_below_top, saw_hat_flung)
}

#[test]
fn r_59_seasonal_vehicles_tram_mower_sweeper_blower_clean_media_and_sweep_props() {
    let prop_registry = Arc::new(load_acorn_dropper_registry());
    for seed in REGRESSION_SEEDS {
        verify_spring_tram_and_toggle(seed);
        verify_summer_mower_trims_grass_and_sweeps_prop(seed, Arc::clone(&prop_registry));
        verify_autumn_sweeper_and_blower_clear_leaves(seed);
    }
}

fn verify_spring_tram_and_toggle(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = single_mon_obs();
    let prefs = AppPreferences::default();
    let mut scene = seasonal_vehicle_scene(SeasonId::Spring);

    let mut saw_tram = false;
    for _ in 0..240 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        if let Some(v) = FrameProbe::new(&f[0])
            .entities_of("vehicle.retro-tram")
            .first()
        {
            assert_eq!(v.pose_tag, "driving");
            saw_tram = true;
            break;
        }
    }
    assert!(saw_tram, "seed {seed}: spring must run retro tram");

    scene.layers.taskbar_cleaner = false;
    let off = step_n(&mut world, 2, &obs, &prefs, &scene);
    assert_eq!(
        FrameProbe::new(&off[0]).entity_count("vehicle.retro-tram"),
        0
    );
}

fn verify_summer_mower_trims_grass_and_sweeps_prop(seed: u64, reg: Arc<ContentRegistry>) {
    let mut world = SimulationWorld::new(seed);
    world.set_content_registry(reg);
    let obs = single_mon_obs();
    let prefs = AppPreferences::default();
    let mut scene = seasonal_vehicle_scene(SeasonId::Summer);
    scene.layers.taskbar_cleaner = false;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.acorn-dropper".to_string()],
        },
    );

    let f_drop = step_n(&mut world, 90, &obs, &prefs, &scene);
    let p_drop = FrameProbe::new(&f_drop[0]);
    assert!(
        p_drop.entity_count("prop.acorn") >= 1,
        "seed {seed}: resting acorn prop must sit on taskbar before mower pass"
    );
    let grass_before = p_drop.taskbar_cover_height_at_x("grass", 710.0);
    assert!(grass_before > 7.0);

    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene.layers.taskbar_cleaner = true;

    let (saw_mower, saw_clippings) = run_mower_until_x(&mut world, &obs, &prefs, &scene, 750.0);
    assert!(saw_mower && saw_clippings);

    let f_after = step_n(&mut world, 1, &obs, &prefs, &scene);
    let p_after = FrameProbe::new(&f_after[0]);
    assert!(p_after.taskbar_cover_height_at_x("grass", 710.0) < grass_before - 2.5);
    assert_eq!(
        p_after.entity_count("prop.acorn"),
        0,
        "seed {seed}: lawnmower must sweep resting loose prop"
    );
}

fn run_mower_until_x(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    target_x: f32,
) -> (bool, bool) {
    let mut saw_mower = false;
    let mut saw_clippings = false;
    for _ in 0..650 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        saw_clippings |= p.particle_count("grass_clipping") > 0;
        if let Some(m) = p.entities_of("vehicle.garden-lawnmower").first() {
            assert_eq!(m.pose_tag, "mowing");
            saw_mower = true;
            if m.pos.x >= target_x {
                break;
            }
        }
    }
    (saw_mower, saw_clippings)
}

fn verify_autumn_sweeper_and_blower_clear_leaves(seed: u64) {
    for (manual_id, expected_id, expected_pose) in [
        (None, "vehicle.leaf-sweeper", "sweeping"),
        (
            Some("vehicle.leaf-blower"),
            "vehicle.leaf-blower",
            "blowing",
        ),
    ] {
        let mut world = SimulationWorld::new(seed);
        let obs = single_mon_obs();
        let prefs = AppPreferences::default();
        let mut scene = seasonal_vehicle_scene(SeasonId::Autumn);
        if let Some(id) = manual_id {
            scene.category_selections.insert(
                EntityCategory::Vehicle,
                CategorySelection::Only {
                    ids: vec![id.to_string()],
                },
            );
        }
        scene.layers.taskbar_cleaner = false;
        let base = step_n(&mut world, 5, &obs, &prefs, &scene);
        let leaves_before = FrameProbe::new(&base[0]).taskbar_cover_height_at_x("leaves", 320.0);
        assert!(leaves_before > 3.0);

        scene.layers.taskbar_cleaner = true;
        let (saw_veh, saw_leaf_debris) =
            run_leaf_cleaner(&mut world, &obs, &prefs, &scene, expected_id, expected_pose);
        assert!(saw_veh && saw_leaf_debris);

        let after = step_n(&mut world, 1, &obs, &prefs, &scene);
        let leaves_after = FrameProbe::new(&after[0]).taskbar_cover_height_at_x("leaves", 320.0);
        assert!(leaves_after < leaves_before - 1.2);
    }
}

fn run_leaf_cleaner(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    expected_id: &str,
    expected_pose: &str,
) -> (bool, bool) {
    let mut saw_veh = false;
    let mut saw_leaf_debris = false;
    for _ in 0..420 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        saw_leaf_debris |= p.particle_count("leaf") > 0;
        if let Some(v) = p.entities_of(expected_id).first() {
            assert_eq!(v.pose_tag, expected_pose);
            saw_veh = true;
            if v.pos.x >= 460.0 {
                break;
            }
        }
    }
    (saw_veh, saw_leaf_debris)
}

fn calm_snowplow_scene(cleaner_on: bool) -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = cleaner_on;
    scene
}

fn seasonal_vehicle_scene(season: SeasonId) -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = ClimateMode::Fixed { season };
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = true;
    scene.layers.micro_events = true;
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene
}

fn single_mon_obs() -> DesktopObservation {
    DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    }
}

fn make_96dpi_monitor(id: u32, left: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(format!("MON-{id}")),
        friendly_name: format!("Mon {id}"),
        bounds: DesktopRectPx::new(left, 0, left + 1920, 1080),
        work_area: DesktopRectPx::new(left, 0, left + 1920, 1040),
        taskbar_rect: Some(DesktopRectPx::new(left, 1040, left + 1920, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    }
}

fn load_acorn_dropper_registry() -> ContentRegistry {
    let tmp = std::env::temp_dir().join(format!("seasonify_r59_prop_{}_{}", std::process::id(), 1));
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(std::fs::create_dir_all(&tmp).is_ok());
    let json = r##"{
      "schemaVersion": 3,
      "packId": "r59-prop-dropper-pack",
      "version": "1.0.0",
      "names": {"en": "Prop Dropper Pack", "ru": "Тест предмета"},
      "rigs": [{
        "id": "custom.acorn.rig",
        "defaultPalette": {"primary": "#8F5C34", "cap": "#5A3820"},
        "bones": [{"name": "root", "pivot": [0, 0], "shapes": [
          {"shape": "ellipse", "cx": 0, "cy": -3.5, "rx": 3.2, "ry": 3.6, "colorSlot": "primary"},
          {"shape": "roundedRect", "x": -3.6, "y": -7.4, "w": 7.2, "h": 2.6, "radius": 1.2, "colorSlot": "cap"}
        ]}]
      }],
      "entities": [{
        "id": "critter.acorn-dropper",
        "category": "groundCritter",
        "names": {"en": "Squirrel", "ru": "Белка"},
        "seasons": ["summer"],
        "spawn": {"count": 1, "seasons": ["summer"]},
        "zLayer": 6,
        "locomotion": { "kind": "staticAnchored" },
        "visual": { "kind": "proceduralRig", "rigId": "builtin.meadow-hare" },
        "behaviors": [{
          "id": "drop-acorn-once",
          "priority": 90,
          "cooldownSec": 15.0,
          "maxDurationSec": 3.0,
          "when": { "kind": "always" },
          "action": { "kind": "roamSurface" },
          "onComplete": [{"kind": "spawnChild", "entity": "prop.acorn", "offsetDip": [0, -14], "velocityDipS": [24, -38], "count": 1}]
        }]
      }, {
        "id": "prop.acorn", "category": "prop", "names": {"en": "Acorn", "ru": "Жёлудь"},
        "tags": ["debris:ground", "prop:acorn", "acorn"], "sizeDip": [8, 8], "zLayer": 6,
        "flags": {"evictable": true, "persistent": false, "internal": true},
        "spawn": {"count": 0, "enter": {"kind": "fromParent"}},
        "locomotion": {"kind": "ballistic", "gravityDipS2": 520, "drag": 0.05, "bounce": 0, "spin": 135, "restOnSurface": true},
        "visual": {"kind": "proceduralRig", "rigId": "custom.acorn.rig"}
      }]
    }"##;
    assert!(std::fs::write(tmp.join("dropper.pack.json"), json).is_ok());
    let (reg, warnings) = ContentRegistry::load_with_dir(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(
        warnings.is_empty(),
        "unexpected pack warnings: {warnings:?}"
    );
    reg
}

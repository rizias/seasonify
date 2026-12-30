use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, HolidayPolicy, PresetDefinition, SolarRhythmMode,
};
use crate::geometry::{
    CursorSample, DesktopObservation, DesktopPointPx, DesktopRectPx, DisplayKey, Dpi,
    MonitorInstanceId, MonitorState,
};
use crate::packs::SeasonId;
use crate::simulation::{FixedTick, SimulationWorld};
use crate::world::{CategorySelection, EntityCategory};

use super::probe::{FrameProbe, REGRESSION_SEEDS, mon_1080p_96dpi, step_n, win_rect};

#[test]
fn r_60_goose_waddles_charges_bugs_honks_at_birds_and_evades_vehicles() {
    for seed in REGRESSION_SEEDS {
        verify_goose_waddle_and_bug_charge(seed);
        verify_goose_sneak_and_honk_at_birds(seed);
        verify_goose_evades_approaching_vehicle(seed);
    }
}

fn verify_goose_waddle_and_bug_charge(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = summer_critter_scene();
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.mischief-goose".to_string()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::Insect,
        CategorySelection::Only {
            ids: vec!["insect.meadow-grasshopper".to_string()],
        },
    );
    scene.category_caps.insert(EntityCategory::GroundCritter, 8);

    let mut saw_waddle = false;
    let mut saw_charge = false;
    let mut saw_caught = false;
    let mut saw_missed_hop = false;
    let mut prev_x: Option<f32> = None;

    for _ in 0..900 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        let geese = p.entities_of("critter.mischief-goose");
        let bugs = p.entities_of("insect.meadow-grasshopper");
        if let Some(g) = geese.first() {
            if let Some(px) = prev_x
                && g.pose_tag == "walking"
                && (g.pos.x - px).abs() > 0.1
            {
                saw_waddle = true;
            }
            prev_x = Some(g.pos.x);
        }
        let any_charging = geese.iter().any(|g| g.charging && g.pose_tag == "charging");
        saw_charge |= any_charging;
        saw_caught |= p.particle_count("spark") > 0 || bugs.len() < 4;
        if any_charging && bugs.iter().any(|b| b.airborne) {
            saw_missed_hop = true;
        }
        if saw_waddle && saw_charge && (saw_caught || saw_missed_hop) {
            break;
        }
    }
    assert!(saw_waddle && saw_charge && (saw_caught || saw_missed_hop));

    scene.layers.micro_events = false;
    let calm = step_n(&mut world, 260, &obs, &prefs, &scene);
    assert!(
        FrameProbe::new(&calm[0])
            .entities_of("critter.mischief-goose")
            .iter()
            .all(|g| !g.charging)
    );
}

fn verify_goose_sneak_and_honk_at_birds(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = summer_critter_scene();
    scene.bird_count = 8;
    scene.layers.titmouse_at_cursor = true;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.mischief-goose".to_string()],
        },
    );
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);

    let mut saw_honk_pose = false;
    let mut saw_sound_wave = false;
    let mut saw_scared_bird = false;
    for _ in 0..750 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        let honking = p
            .entities_of("critter.mischief-goose")
            .iter()
            .any(|g| g.pose_tag == "honking");
        saw_honk_pose |= honking;
        saw_sound_wave |= p.sound_wave_count() > 0;
        if honking && p.birds().iter().any(|b| b.airborne) {
            saw_scared_bird = true;
        }
        if saw_honk_pose && saw_sound_wave && saw_scared_bird {
            break;
        }
    }
    assert!(saw_honk_pose && saw_sound_wave && saw_scared_bird);
}

fn verify_goose_evades_approaching_vehicle(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = summer_critter_scene();
    scene.layers.micro_events = false;
    scene.layers.taskbar_cleaner = true;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.mischief-goose".to_string()],
        },
    );
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);

    let mut saw_fast_evasion = false;
    let mut prev_gx: Option<f32> = None;
    for _ in 0..950 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        if let (Some(g), Some(v)) = (
            p.entities_of("critter.mischief-goose").first(),
            p.entities_of("vehicle.garden-lawnmower").first(),
        ) {
            if let Some(px) = prev_gx {
                let speed = (g.pos.x - px).abs() / FixedTick::HZ_60;
                if (g.pos.x - v.pos.x).abs() <= 112.0 && speed > 100.0 {
                    saw_fast_evasion = true;
                    break;
                }
            }
            prev_gx = Some(g.pos.x);
        }
    }
    assert!(
        saw_fast_evasion,
        "seed {seed}: goose must sprint away from mower"
    );
}

#[test]
fn r_61_earthworms_emerge_crawl_and_burrow_from_cursor_and_vehicles() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mut obs = single_obs(None);
        let prefs = AppPreferences::default();
        let mut scene = summer_critter_scene();
        scene.category_selections.insert(
            EntityCategory::GroundCritter,
            CategorySelection::Only {
                ids: vec!["critter.earthworm".to_string()],
            },
        );
        scene
            .category_selections
            .insert(EntityCategory::Insect, CategorySelection::Disabled);

        let f1 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let w1 = FrameProbe::new(&f1[0]).entities_of("critter.earthworm");
        assert!(!w1.is_empty());
        let start_emerge = w1[0].emerge_frac;
        let start_x = w1[0].pos.x;

        let f2 = step_n(&mut world, 30, &obs, &prefs, &scene);
        let w2 = FrameProbe::new(&f2[0]).entities_of("critter.earthworm");
        assert_eq!(w2[0].pose_tag, "crawling");
        assert!(w2[0].emerge_frac > start_emerge);
        assert!((w2[0].pos.x - start_x).abs() > 1.0);

        let full_count = w2.len();
        obs.seq += 1;
        obs.cursor = Some(cursor_at(w2[0].pos.x as i32, 1040));
        let burrowed = step_n(&mut world, 30, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&burrowed[0]).entity_count("critter.earthworm") < full_count);

        obs.seq += 1;
        obs.cursor = None;
        let reemerged = step_n(&mut world, 240, &obs, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&reemerged[0]).entity_count("critter.earthworm"),
            full_count
        );

        scene.layers.taskbar_cleaner = true;
        let mut saw_vehicle_burrow = false;
        for _ in 0..900 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            if FrameProbe::new(&f[0]).entity_count("critter.earthworm") < full_count {
                saw_vehicle_burrow = true;
                break;
            }
        }
        assert!(
            saw_vehicle_burrow,
            "seed {seed}: worms must burrow from mower"
        );
    }
}

#[test]
fn r_62_frog_crouches_and_hops_flees_cursor_and_vehicles_and_crosses_monitors() {
    for seed in REGRESSION_SEEDS {
        verify_frog_crouch_hop_and_threat_flee(seed);
        verify_frog_crosses_adjacent_monitors(seed);
    }
}

fn verify_frog_crouch_hop_and_threat_flee(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mut obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = only_critter_scene("critter.meadow-frog");

    let mut saw_resting = false;
    let mut saw_crouching = false;
    let mut saw_hopping = false;
    for _ in 0..220 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        if let Some(fr) = FrameProbe::new(&f[0])
            .entities_of("critter.meadow-frog")
            .first()
        {
            saw_resting |= fr.pose_tag == "resting" && !fr.airborne;
            saw_crouching |= fr.pose_tag == "crouching";
            saw_hopping |= fr.pose_tag == "hopping" && fr.airborne;
        }
        if saw_resting && saw_crouching && saw_hopping {
            break;
        }
    }
    assert!(saw_resting && saw_crouching && saw_hopping);

    let rest_x = wait_for_resting_entity_x(&mut world, &obs, &prefs, &scene, "critter.meadow-frog");
    obs.seq += 1;
    obs.cursor = Some(cursor_at(rest_x as i32 - 24, 1040));
    let startled = step_n(&mut world, 2, &obs, &prefs, &scene);
    let sf = FrameProbe::new(&startled[0]).entities_of("critter.meadow-frog");
    assert!(sf.iter().any(|f| f.airborne && f.facing_right));

    obs.seq += 1;
    obs.cursor = None;
    let _ = step_n(&mut world, 60, &obs, &prefs, &scene);
    scene.layers.taskbar_cleaner = true;
    let mut saw_mower_flee = false;
    for _ in 0..950 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        if let (Some(fr), Some(v)) = (
            p.entities_of("critter.meadow-frog").first(),
            p.entities_of("vehicle.garden-lawnmower").first(),
        ) && (fr.pos.x - v.pos.x).abs() <= 125.0
            && fr.airborne
        {
            saw_mower_flee = true;
            break;
        }
    }
    assert!(saw_mower_flee, "seed {seed}: frog must hop away from mower");
}

fn verify_frog_crosses_adjacent_monitors(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let left = make_strip_monitor(1, -500, 500);
    let right = make_strip_monitor(2, 0, 500);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![left.clone(), right],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = only_critter_scene("critter.meadow-frog");
    scene.category_caps.insert(EntityCategory::GroundCritter, 1);

    let init = step_n(&mut world, 1, &obs, &prefs, &scene);
    assert_eq!(
        FrameProbe::new(&init[0]).entity_count("critter.meadow-frog"),
        1
    );
    assert_eq!(
        FrameProbe::new(&init[1]).entity_count("critter.meadow-frog"),
        1
    );

    let mut crossed = false;
    for _ in 0..240 {
        let peek = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p_left = FrameProbe::new(&peek[0]);
        let p_right = FrameProbe::new(&peek[1]);
        if p_left.entity_count("critter.meadow-frog") == 0
            && p_right.entity_count("critter.meadow-frog") == 2
        {
            crossed = true;
            break;
        }
        if let Some(fr) = p_left.entities_of("critter.meadow-frog").first() {
            let world_x = left.bounds.left + fr.pos.x as i32;
            obs.seq += 1;
            obs.cursor = Some(cursor_at(world_x - 28, 500));
        }
    }
    assert!(
        crossed,
        "seed {seed}: frog must hop across adjacent monitor seam"
    );
}

#[test]
fn r_63_grasshoppers_hop_flee_threats_and_respawn_after_capture() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mut obs = single_obs(None);
        let prefs = AppPreferences::default();
        let mut scene = summer_critter_scene();
        scene
            .category_selections
            .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
        scene.category_selections.insert(
            EntityCategory::Insect,
            CategorySelection::Only {
                ids: vec!["insect.meadow-grasshopper".to_string()],
            },
        );

        let f0 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let base_count = FrameProbe::new(&f0[0]).entity_count("insect.meadow-grasshopper");
        assert!(base_count >= 4);

        let mut saw_hop = false;
        let mut saw_rest = false;
        for _ in 0..240 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            for gh in FrameProbe::new(&f[0]).entities_of("insect.meadow-grasshopper") {
                saw_hop |= gh.airborne && gh.pose_tag == "hopping";
                saw_rest |= !gh.airborne && gh.pose_tag == "resting";
            }
            if saw_hop && saw_rest {
                break;
            }
        }
        assert!(saw_hop && saw_rest);

        let rx = wait_for_resting_entity_x(
            &mut world,
            &obs,
            &prefs,
            &scene,
            "insect.meadow-grasshopper",
        );
        obs.seq += 1;
        obs.cursor = Some(cursor_at(rx as i32, 1040));
        let startled = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert!(
            FrameProbe::new(&startled[0])
                .entities_of("insect.meadow-grasshopper")
                .iter()
                .any(|g| g.airborne)
        );
        obs.seq += 1;
        obs.cursor = None;

        verify_grasshopper_capture_and_respawn(seed);
    }
}

fn verify_grasshopper_capture_and_respawn(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_strip_monitor(1, 0, 360)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = summer_critter_scene();
    scene.category_selections.insert(
        EntityCategory::Insect,
        CategorySelection::Only {
            ids: vec!["insect.meadow-grasshopper".to_string()],
        },
    );
    scene.category_caps.insert(EntityCategory::Insect, 12);
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.mischief-goose".to_string()],
        },
    );
    scene
        .category_caps
        .insert(EntityCategory::GroundCritter, 12);

    let init = step_n(&mut world, 1, &obs, &prefs, &scene);
    let base_count = FrameProbe::new(&init[0]).entity_count("insect.meadow-grasshopper");
    assert_eq!(base_count, 12);

    let mut caught = false;
    for _ in 0..1200 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        if FrameProbe::new(&f[0]).entity_count("insect.meadow-grasshopper") < base_count {
            caught = true;
            break;
        }
    }
    assert!(
        caught,
        "seed {seed}: goose must catch at least one grasshopper"
    );

    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    let respawned = step_n(&mut world, 520, &obs, &prefs, &scene);
    assert_eq!(
        FrameProbe::new(&respawned[0]).entity_count("insect.meadow-grasshopper"),
        base_count
    );
}

#[test]
fn r_64_hare_hops_shelters_near_vehicle_wears_winter_coat_and_crosses_monitors() {
    for seed in REGRESSION_SEEDS {
        verify_hare_hop_shelter_and_winter_coat(seed);
        verify_hare_crosses_adjacent_monitors(seed);
    }
}

fn verify_hare_hop_shelter_and_winter_coat(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = only_critter_scene("critter.meadow-hare");

    let mut saw_hop = false;
    let mut saw_rest = false;
    for _ in 0..240 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        for h in FrameProbe::new(&f[0]).entities_of("critter.meadow-hare") {
            assert_eq!(h.stage, 0, "summer hare must wear brown coat (stage 0)");
            saw_hop |= h.airborne && h.pose_tag == "hopping";
            saw_rest |= !h.airborne && h.pose_tag == "resting";
        }
        if saw_hop && saw_rest {
            break;
        }
    }
    assert!(saw_hop && saw_rest);

    scene.layers.taskbar_cleaner = true;
    let mut saw_sheltered = false;
    for _ in 0..950 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        if FrameProbe::new(&f[0])
            .entities_of("critter.meadow-hare")
            .iter()
            .any(|h| h.sheltered && h.pose_tag == "sheltered")
        {
            saw_sheltered = true;
            break;
        }
    }
    assert!(
        saw_sheltered,
        "seed {seed}: hare must shelter when mower passes"
    );

    scene.layers.taskbar_cleaner = false;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Winter,
    };
    let winter = step_n(&mut world, 5, &obs, &prefs, &scene);
    let winter_hares = FrameProbe::new(&winter[0]).entities_of("critter.meadow-hare");
    assert!(!winter_hares.is_empty());
    assert!(winter_hares.iter().all(|h| h.stage == 1));
}

fn verify_hare_crosses_adjacent_monitors(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let left = make_strip_monitor(1, -220, 220);
    let right = make_strip_monitor(2, 0, 640);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![left, right],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = only_critter_scene("critter.meadow-hare");
    scene.category_caps.insert(EntityCategory::GroundCritter, 1);

    let init = step_n(&mut world, 1, &obs, &prefs, &scene);
    assert_eq!(
        FrameProbe::new(&init[0]).entity_count("critter.meadow-hare"),
        1
    );
    assert_eq!(
        FrameProbe::new(&init[1]).entity_count("critter.meadow-hare"),
        1
    );

    let mut crossed = false;
    for _ in 0..1400 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        if FrameProbe::new(&f[0]).entity_count("critter.meadow-hare") == 0
            && FrameProbe::new(&f[1]).entity_count("critter.meadow-hare") == 2
        {
            crossed = true;
            break;
        }
    }
    assert!(
        crossed,
        "seed {seed}: hare must hop across adjacent monitor seam"
    );
}

#[test]
fn r_65_butterflies_flutter_and_flee_from_cursor() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = single_obs(None);
        let prefs = AppPreferences::default();
        let mut scene = summer_critter_scene();
        scene
            .category_selections
            .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
        scene.category_selections.insert(
            EntityCategory::Insect,
            CategorySelection::Only {
                ids: vec!["insect.monarch-butterfly".to_string()],
            },
        );
        scene.category_caps.insert(EntityCategory::Insect, 1);

        let f1 = step_n(&mut world, 30, &obs, &prefs, &scene);
        let bfs1 = FrameProbe::new(&f1[0]).entities_of("insect.monarch-butterfly");
        assert!(!bfs1.is_empty());
        assert!(bfs1[0].airborne && bfs1[0].pose_tag == "flying");
        let p0 = bfs1[0].pos;

        let mut world_free = world.clone();
        let f_free = step_n(&mut world_free, 20, &obs, &prefs, &scene);
        let free_pos = FrameProbe::new(&f_free[0]).entities_of("insect.monarch-butterfly")[0].pos;
        assert!((free_pos.x - p0.x).hypot(free_pos.y - p0.y) > 4.0);

        let obs_cursor = single_obs(Some(cursor_at(p0.x as i32 + 10, p0.y as i32)));
        let f_repel = step_n(&mut world, 20, &obs_cursor, &prefs, &scene);
        let repel_pos = FrameProbe::new(&f_repel[0]).entities_of("insect.monarch-butterfly")[0].pos;
        assert!(
            repel_pos.x < free_pos.x - 12.0,
            "seed {seed}: butterfly must deflect away from cursor ({repel_pos:?} vs {free_pos:?})"
        );
    }
}

#[test]
fn r_66_fireflies_appear_only_at_night() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = single_obs(None);
        let prefs = AppPreferences::default();
        let mut scene = summer_critter_scene();
        scene.solar_rhythm = SolarRhythmMode::AlwaysDay;

        let day = step_n(&mut world, 20, &obs, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&day[0]).entity_count("insect.summer-firefly"),
            0
        );

        scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
        let night = step_n(&mut world, 20, &obs, &prefs, &scene);
        let ffs = FrameProbe::new(&night[0]).entities_of("insect.summer-firefly");
        assert!(!ffs.is_empty());
        assert!(ffs.iter().all(|f| f.airborne && f.pose_tag == "flying"));

        scene.solar_rhythm = SolarRhythmMode::AutoSolar;
        world.set_wall_clock(190, 14);
        let auto_day = step_n(&mut world, 5, &obs, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&auto_day[0]).entity_count("insect.summer-firefly"),
            0
        );
        world.set_wall_clock(190, 23);
        let auto_night = step_n(&mut world, 5, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&auto_night[0]).entity_count("insect.summer-firefly") > 0);
    }
}

#[test]
fn r_67_cat_sleeps_wakes_on_cursor_walks_stalks_birds_and_flees_vehicles() {
    for seed in REGRESSION_SEEDS {
        verify_cat_walk_sleep_wake_and_vehicle_flee(seed);
        verify_cat_stalks_and_startles_low_bird(seed);
    }
}

fn verify_cat_walk_sleep_wake_and_vehicle_flee(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mut obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = only_pet_scene("pet.ginger-cat");

    let f1 = step_n(&mut world, 20, &obs, &prefs, &scene);
    let cat1 = &FrameProbe::new(&f1[0]).entities_of("pet.ginger-cat")[0];
    assert_eq!(cat1.pose_tag, "walking");
    let x1 = cat1.pos.x;

    let f2 = step_n(&mut world, 20, &obs, &prefs, &scene);
    let cat2 = &FrameProbe::new(&f2[0]).entities_of("pet.ginger-cat")[0];
    assert!((cat2.pos.x - x1).abs() > 8.0);

    let f_sleep = step_n(&mut world, 420, &obs, &prefs, &scene);
    let sleeping_cat = &FrameProbe::new(&f_sleep[0]).entities_of("pet.ginger-cat")[0];
    assert!(sleeping_cat.sleeping && sleeping_cat.pose_tag == "sleeping");

    obs.seq += 1;
    obs.cursor = Some(cursor_at(sleeping_cat.pos.x as i32, 1030));
    let f_wake = step_n(&mut world, 3, &obs, &prefs, &scene);
    let woke_cat = &FrameProbe::new(&f_wake[0]).entities_of("pet.ginger-cat")[0];
    assert!(!woke_cat.sleeping);

    obs.seq += 1;
    obs.cursor = None;
    scene.layers.taskbar_cleaner = true;
    let mut saw_flee = false;
    let mut prev_cx: Option<f32> = None;
    for _ in 0..1500 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        if let (Some(c), Some(v)) = (
            p.entities_of("pet.ginger-cat").first(),
            p.entities_of("vehicle.garden-lawnmower").first(),
        ) {
            if let Some(px) = prev_cx {
                let speed = (c.pos.x - px).abs() / FixedTick::HZ_60;
                if (c.pos.x - v.pos.x).abs() <= 125.0 && (speed > 100.0 || c.pos.x >= 1884.0) {
                    saw_flee = true;
                    break;
                }
            }
            prev_cx = Some(c.pos.x);
        }
    }
    assert!(saw_flee, "seed {seed}: ginger cat must flee from mower");
}

fn verify_cat_stalks_and_startles_low_bird(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = single_obs(None);
    let prefs = AppPreferences::default();
    let mut scene = only_pet_scene("pet.ginger-cat");
    scene.bird_count = 8;
    scene.layers.titmouse_at_cursor = true;

    let mut saw_stalk_startle = false;
    let mut prev_airborne = 0usize;
    for tick in 0..600 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        let cat = &p.entities_of("pet.ginger-cat")[0];
        let airborne_near = p
            .birds()
            .iter()
            .filter(|b| b.airborne && (b.pos.x - cat.pos.x).abs() <= 135.0)
            .count();
        if tick > 30 && airborne_near > prev_airborne {
            saw_stalk_startle = true;
            break;
        }
        prev_airborne = airborne_near;
    }
    assert!(
        saw_stalk_startle,
        "seed {seed}: cat must stalk and startle low bird"
    );
}

#[test]
fn r_68_corgi_wags_happily_near_cursor_walks_and_flees_vehicles() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mut obs = single_obs(None);
        let prefs = AppPreferences::default();
        let mut scene = only_pet_scene("pet.corgi-dog");

        let f1 = step_n(&mut world, 20, &obs, &prefs, &scene);
        let dog1 = &FrameProbe::new(&f1[0]).entities_of("pet.corgi-dog")[0];
        assert!(!dog1.happy && dog1.pose_tag == "walking");
        let x1 = dog1.pos.x;

        let f2 = step_n(&mut world, 20, &obs, &prefs, &scene);
        let dog2 = &FrameProbe::new(&f2[0]).entities_of("pet.corgi-dog")[0];
        assert!((dog2.pos.x - x1).abs() > 12.0);

        obs.seq += 1;
        obs.cursor = Some(cursor_at(dog2.pos.x as i32 + 20, 1030));
        let f_happy = step_n(&mut world, 3, &obs, &prefs, &scene);
        let happy_dog = &FrameProbe::new(&f_happy[0]).entities_of("pet.corgi-dog")[0];
        assert!(happy_dog.happy && happy_dog.pose_tag == "happy");

        obs.seq += 1;
        obs.cursor = None;
        scene.layers.taskbar_cleaner = true;
        let mut saw_sprint = false;
        let mut prev_dx: Option<f32> = None;
        for _ in 0..950 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            if let (Some(d), Some(v)) = (
                p.entities_of("pet.corgi-dog").first(),
                p.entities_of("vehicle.garden-lawnmower").first(),
            ) {
                if let Some(px) = prev_dx {
                    let speed = (d.pos.x - px).abs() / FixedTick::HZ_60;
                    if (d.pos.x - v.pos.x).abs() <= 118.0 && speed > 110.0 {
                        saw_sprint = true;
                        break;
                    }
                }
                prev_dx = Some(d.pos.x);
            }
        }
        assert!(saw_sprint, "seed {seed}: corgi must flee from mower");
    }
}

#[test]
fn r_69_woodpecker_clings_to_real_tree_not_spruce_drums_chips_flies_off_and_rests() {
    for seed in REGRESSION_SEEDS {
        verify_woodpecker_drums_real_tree_leaves_and_rests(seed);
        verify_woodpecker_ignores_spruce_only_window(seed);
    }
}

fn verify_woodpecker_ignores_spruce_only_window(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: vec![win_rect(1, 160, 260, 1160, 720, true)],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = woodpecker_scene(false);
    scene.layers.spruce_tree = true;

    for _ in 0..180 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        assert_eq!(p.entity_count("flora.spruce-tree"), 1);
        assert_eq!(p.entity_count("flora.seasonal-tree"), 0);
        assert!(
            p.entities_of("forest.woodpecker")
                .iter()
                .all(|w| !matches!(w.pose_tag, "clinging" | "drumming")),
            "seed {seed}: woodpecker must not cling to holiday spruce when no real tree exists"
        );
    }
}

fn verify_woodpecker_drums_real_tree_leaves_and_rests(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: vec![win_rect(1, 160, 260, 1160, 720, true)],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = woodpecker_scene(true);
    scene.layers.spruce_tree = true;

    let mut saw_clinging_on_real_tree = false;
    let mut saw_drumming = false;
    let mut saw_wood_chips = false;
    let mut saw_rest_after_departure = false;

    for _ in 0..700 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        let spruce = p.entities_of("flora.spruce-tree");
        let real_tree = p.entities_of("flora.seasonal-tree");
        let clinging_wps: Vec<_> = p
            .entities_of("forest.woodpecker")
            .into_iter()
            .filter(|w| matches!(w.pose_tag, "clinging" | "drumming"))
            .collect();

        if let (Some(rt), Some(sp), Some(wp)) =
            (real_tree.first(), spruce.first(), clinging_wps.first())
            && (wp.pos.x - rt.pos.x).abs() <= 24.0
        {
            assert!(
                (wp.pos.x - sp.pos.x).abs() > 200.0,
                "woodpecker must dock on seasonal tree trunk, not spruce"
            );
            saw_clinging_on_real_tree = true;
            saw_drumming |= wp.pose_tag == "drumming";
            saw_wood_chips |= p.particle_count("spark") > 0;
        }
        if saw_drumming && saw_wood_chips && clinging_wps.is_empty() {
            let rest_check = step_n(&mut world, 90, &obs, &prefs, &scene);
            let still_resting = FrameProbe::new(&rest_check[0])
                .entities_of("forest.woodpecker")
                .iter()
                .all(|w| !matches!(w.pose_tag, "clinging" | "drumming"));
            saw_rest_after_departure = still_resting;
            break;
        }
    }
    assert!(
        saw_clinging_on_real_tree && saw_drumming && saw_wood_chips && saw_rest_after_departure,
        "seed {seed}: woodpecker lifecycle incomplete"
    );
}

#[test]
fn r_70_pets_spawn_only_when_explicitly_selected() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = single_obs(None);
        let prefs = AppPreferences::default();
        let mut scene = summer_critter_scene();

        let auto_frames = step_n(&mut world, 30, &obs, &prefs, &scene);
        let p_auto = FrameProbe::new(&auto_frames[0]);
        assert_eq!(p_auto.entity_count("pet.ginger-cat"), 0);
        assert_eq!(p_auto.entity_count("pet.corgi-dog"), 0);

        scene
            .category_selections
            .insert(EntityCategory::Pet, CategorySelection::Disabled);
        let dis_frames = step_n(&mut world, 10, &obs, &prefs, &scene);
        let p_dis = FrameProbe::new(&dis_frames[0]);
        assert_eq!(p_dis.entity_count("pet.ginger-cat"), 0);
        assert_eq!(p_dis.entity_count("pet.corgi-dog"), 0);

        scene.category_selections.insert(
            EntityCategory::Pet,
            CategorySelection::Only {
                ids: vec!["pet.ginger-cat".to_string(), "pet.corgi-dog".to_string()],
            },
        );
        let only_frames = step_n(&mut world, 10, &obs, &prefs, &scene);
        let p_only = FrameProbe::new(&only_frames[0]);
        assert!(p_only.entity_count("pet.ginger-cat") >= 1);
        assert!(p_only.entity_count("pet.corgi-dog") >= 1);
    }
}

fn summer_critter_scene() -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = false;
    scene.layers.micro_events = true;
    scene
}

fn only_critter_scene(id: &str) -> EditablePreset {
    let mut scene = summer_critter_scene();
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec![id.to_string()],
        },
    );
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene
}

fn only_pet_scene(pet_id: &str) -> EditablePreset {
    let mut scene = summer_critter_scene();
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene.category_selections.insert(
        EntityCategory::Pet,
        CategorySelection::Only {
            ids: vec![pet_id.to_string()],
        },
    );
    scene
}

fn woodpecker_scene(flora_growth: bool) -> EditablePreset {
    let mut scene = summer_critter_scene();
    scene.holiday_policy = HolidayPolicy::AlwaysOn;
    scene.bird_count = 2;
    scene.layers.titmouse_at_cursor = true;
    scene.layers.flora_growth = flora_growth;
    scene.enabled_creatures = vec!["forest.woodpecker".to_string()];
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene
}

fn single_obs(cursor: Option<CursorSample>) -> DesktopObservation {
    DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor,
    }
}

fn cursor_at(x: i32, y: i32) -> CursorSample {
    CursorSample {
        pos: DesktopPointPx { x, y },
        observed_ms: 16,
    }
}

fn make_strip_monitor(id: u32, left: i32, width: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(format!("STRIP-{id}")),
        friendly_name: format!("Strip {id}"),
        bounds: DesktopRectPx::new(left, 0, left + width, 540),
        work_area: DesktopRectPx::new(left, 0, left + width, 500),
        taskbar_rect: Some(DesktopRectPx::new(left, 500, left + width, 540)),
        dpi: Dpi { x: 96, y: 96 },
    }
}

fn wait_for_resting_entity_x(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    id: &str,
) -> f32 {
    for _ in 0..240 {
        let f = step_n(world, 1, obs, prefs, scene);
        if let Some(ent) = FrameProbe::new(&f[0])
            .entities_of(id)
            .into_iter()
            .find(|e| !e.airborne && e.pose_tag == "resting")
        {
            return ent.pos.x;
        }
    }
    panic!("expected at least one resting {id}");
}

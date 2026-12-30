use std::collections::BTreeSet;

use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, HolidayPolicy, PrecipitationMode, PresetDefinition,
};
use crate::geometry::{CursorSample, DesktopObservation, DesktopPointPx, LocalPointPx};
use crate::packs::SeasonId;
use crate::simulation::SimulationWorld;
use crate::world::{CategorySelection, EntityCategory};

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    seed_ground_snow, step_n, win_minimized, win_rect,
};

#[test]
fn r_29_bird_flock_respects_count_and_changes_species_by_season() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 150, 240, 850, 560, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_bird_scene(3);
        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Winter,
        };

        let wf = step_n(&mut world, 2, &obs, &prefs, &scene);
        let winter_ids: Vec<String> = FrameProbe::new(&wf[0])
            .birds()
            .into_iter()
            .map(|b| b.catalog_id)
            .collect();
        assert_eq!(winter_ids.len(), 3);
        assert!(winter_ids.iter().any(|id| id == "eurasia.bullfinch"));

        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Summer,
        };
        let sf = step_n(&mut world, 2, &obs, &prefs, &scene);
        let summer_ids: Vec<String> = FrameProbe::new(&sf[0])
            .birds()
            .into_iter()
            .map(|b| b.catalog_id)
            .collect();
        assert_eq!(summer_ids.len(), 3);
        assert!(!summer_ids.iter().any(|id| id == "eurasia.bullfinch"));
        assert_ne!(winter_ids, summer_ids);

        scene.bird_count = 0;
        let zf = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&zf[0]).bird_count(), 0);
    }
}

#[test]
fn r_30_manual_regional_bird_selection_up_to_ten_and_stable_spruce_anchor() {
    for seed in REGRESSION_SEEDS {
        verify_regional_rosters_and_spruce_anchor(seed);
        verify_manual_bird_selection_up_to_ten(seed);
    }
}

fn verify_regional_rosters_and_spruce_anchor(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let mut prefs = AppPreferences {
        region_code: "US".to_string(),
        ..AppPreferences::default()
    };
    let mut scene = calm_bird_scene(4);
    scene.holiday_policy = HolidayPolicy::AlwaysOn;
    scene.layers.spruce_tree = true;

    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            win_rect(1, 100, 260, 520, 620, true),
            win_rect(2, 720, 300, 1180, 660, false),
        ],
        cursor: None,
    };
    let f_us = step_n(&mut world, 1, &obs1, &prefs, &scene);
    let p_us = FrameProbe::new(&f_us[0]);
    let us_ids: Vec<String> = p_us.birds().into_iter().map(|b| b.catalog_id).collect();
    assert_eq!(us_ids.len(), 4);
    assert!(us_ids.iter().any(|id| id == "na.cardinal"));
    assert!(us_ids.iter().any(|id| id == "na.blue-jay"));
    assert!((p_us.entities_of("flora.spruce-tree")[0].pos.y - 260.0).abs() < 1.5);

    prefs.region_code = "JP".to_string();
    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            win_rect(2, 720, 300, 1180, 660, true),
            win_rect(1, 100, 260, 520, 620, false),
        ],
        cursor: None,
    };
    let f_jp = step_n(&mut world, 1, &obs2, &prefs, &scene);
    let p_jp = FrameProbe::new(&f_jp[0]);
    assert!(
        p_jp.birds()
            .iter()
            .any(|b| b.catalog_id == "jp.shima-enaga")
    );
    assert!((p_jp.entities_of("flora.spruce-tree")[0].pos.y - 260.0).abs() < 1.5);

    let obs3 = DesktopObservation {
        seq: 3,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win_rect(2, 720, 300, 1180, 660, true)],
        cursor: None,
    };
    let f_moved = step_n(&mut world, 1, &obs3, &prefs, &scene);
    let p_moved = FrameProbe::new(&f_moved[0]);
    assert!((p_moved.entities_of("flora.spruce-tree")[0].pos.y - 300.0).abs() < 1.5);
}

fn verify_manual_bird_selection_up_to_ten(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: vec![win_rect(1, 100, 260, 1500, 720, true)],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = calm_bird_scene(10);
    let ten_species = vec![
        "eurasia.bullfinch".to_string(),
        "eurasia.titmouse".to_string(),
        "eurasia.waxwing".to_string(),
        "europe.robin".to_string(),
        "global.sparrow".to_string(),
        "global.barn-swallow".to_string(),
        "jp.shima-enaga".to_string(),
        "na.blue-jay".to_string(),
        "na.cardinal".to_string(),
        "forest.pygmy-owl".to_string(),
    ];
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: ten_species.clone(),
        },
    );

    let f10 = step_n(&mut world, 2, &obs, &prefs, &scene);
    let p10 = FrameProbe::new(&f10[0]);
    assert_eq!(p10.bird_count(), 10);
    let distinct: BTreeSet<String> = p10.birds().into_iter().map(|b| b.catalog_id).collect();
    assert_eq!(distinct.len(), 10);

    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["europe.robin".to_string(), "jp.shima-enaga".to_string()],
        },
    );
    let f2 = step_n(&mut world, 2, &obs, &prefs, &scene);
    let birds2 = FrameProbe::new(&f2[0]).birds();
    assert_eq!(birds2.len(), 10);
    assert!(
        birds2
            .iter()
            .all(|b| matches!(b.catalog_id.as_str(), "europe.robin" | "jp.shima-enaga"))
    );
}

#[test]
fn r_31_sandbox_supports_twenty_five_bird_flock() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 160, 260, 1620, 760, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_bird_scene(25);
        scene.climate_mode = ClimateMode::Sandbox;

        let frames = step_n(&mut world, 120, &obs, &prefs, &scene);
        let probe = FrameProbe::new(&frames[0]);
        let birds = probe.birds();
        assert_eq!(birds.len(), 25);
        assert!(
            birds
                .iter()
                .all(|b| (0.0..=1920.0).contains(&b.pos.x) && (0.0..=1080.0).contains(&b.pos.y))
        );
    }
}

#[test]
fn r_32_bird_hops_to_cursor_and_pecks_with_toggle() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 100, 200, 820, 520, true)],
            cursor: Some(CursorSample {
                pos: DesktopPointPx { x: 360, y: 200 },
                observed_ms: 10,
            }),
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_bird_scene(1);
        scene.layers.titmouse_at_cursor = true;

        let mut saw_pecking_at_cursor = false;
        for _ in 0..420 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let birds = FrameProbe::new(&f[0]).birds();
            if let Some(b) = birds.first()
                && b.pose_tag == "pecking"
                && (b.pos.x - 360.0).abs() <= 36.0
            {
                saw_pecking_at_cursor = true;
                break;
            }
        }
        assert!(saw_pecking_at_cursor);

        scene.layers.titmouse_at_cursor = false;
        let off = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&off[0]).bird_count(), 0);
    }
}

#[test]
fn r_33_birds_never_stack_on_same_point_after_window_minimize() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(4);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![
                win_rect(1, 200, 260, 700, 560, true),
                win_rect(2, 820, 300, 1420, 620, false),
            ],
            cursor: None,
        };
        let _ = step_n(&mut world, 10, &obs, &prefs, &scene);

        obs.seq = 2;
        obs.windows_front_to_back.clear();
        let mut max_landed = 0usize;
        for _ in 0..360 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let landed_xs: Vec<f32> = FrameProbe::new(&f[0])
                .birds()
                .into_iter()
                .filter(|b| b.pose_tag != "flying")
                .map(|b| b.pos.x)
                .collect();
            max_landed = max_landed.max(landed_xs.len());
            for i in 0..landed_xs.len() {
                for j in (i + 1)..landed_xs.len() {
                    assert!((landed_xs[i] - landed_xs[j]).abs() >= 24.0);
                }
            }
        }
        assert!(max_landed >= 3);
    }
}

#[test]
fn r_34_birds_preserve_spacing_across_flights_and_wide_ledges() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![
                win_rect(1, 60, 260, 1260, 620, true),
                win_rect(2, 100, 660, 1100, 920, false),
            ],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(5);

        let mut saw_flight = false;
        for _ in 0..900 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let birds = FrameProbe::new(&f[0]).birds();
            saw_flight |= birds.iter().any(|b| b.pose_tag == "flying");
            assert_perched_birds_spaced(&birds, 12.0);
        }
        assert!(saw_flight);
    }
}

fn assert_perched_birds_spaced(birds: &[super::probe::ObservedEntity], min_dx: f32) {
    let perched: Vec<LocalPointPx> = birds
        .iter()
        .filter(|b| b.pose_tag == "perched")
        .map(|b| b.pos)
        .collect();
    for i in 0..perched.len() {
        for j in (i + 1)..perched.len() {
            if (perched[i].y - perched[j].y).abs() < 4.0 {
                assert!((perched[i].x - perched[j].x).abs() >= min_dx);
            }
        }
    }
}

#[test]
fn r_35_bird_natural_hop_pauses_on_crouch_and_moves_only_while_airborne() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 200, 260, 900, 620, true)],
            cursor: Some(CursorSample {
                pos: DesktopPointPx { x: 760, y: 260 },
                observed_ms: 1,
            }),
        };
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(1);

        let mut stationary_crouch_ticks = 0usize;
        let mut airborne_moving_ticks = 0usize;
        let mut prev_x: Option<f32> = None;
        for _ in 0..95 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let birds = FrameProbe::new(&f[0]).birds();
            if let Some(b) = birds.first() {
                if let Some(px) = prev_x {
                    let dx = (b.pos.x - px).abs();
                    if b.pose_tag == "crouching" {
                        assert!(dx < 0.01);
                        stationary_crouch_ticks += 1;
                    } else if b.pose_tag == "hopping" && b.airborne && dx > 0.05 {
                        airborne_moving_ticks += 1;
                    }
                }
                prev_x = Some(b.pos.x);
            }
        }
        assert!(stationary_crouch_ticks >= 6);
        assert!(airborne_moving_ticks >= 15);
    }
}

#[test]
fn r_36_midair_flight_retarget_curves_smoothly_without_velocity_snap() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win_left = win_rect(1, 100, 300, 420, 620, true);
        let win_right = win_rect(2, 1150, 300, 1550, 620, false);
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(1);

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win_left, win_right],
            cursor: None,
        };
        let _ = step_n(&mut world, 1, &obs1, &prefs, &scene);

        let obs_to_right = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![
                win_rect(2, 1150, 300, 1550, 620, true),
                win_rect(1, 100, 300, 420, 620, false),
            ],
            cursor: None,
        };
        let (mid_pos, prev_dx) =
            fly_until_midscreen_rightward(&mut world, &obs_to_right, &prefs, &scene);
        assert!(prev_dx > 2.0);

        let obs_retarget_left = DesktopObservation {
            seq: 3,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win_rect(1, 100, 300, 420, 620, true)],
            cursor: None,
        };
        verify_smooth_uturn_landing(
            &mut world,
            &obs_retarget_left,
            &prefs,
            &scene,
            mid_pos,
            prev_dx,
        );
    }
}

fn fly_until_midscreen_rightward(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (LocalPointPx, f32) {
    let mut prev_pos: Option<LocalPointPx> = None;
    for _ in 0..180 {
        let f = step_n(world, 1, obs, prefs, scene);
        let birds = FrameProbe::new(&f[0]).birds();
        if let Some(b) = birds.first() {
            if let Some(prev) = prev_pos {
                let dx = b.pos.x - prev.x;
                if b.airborne && b.pos.x >= 560.0 && dx > 2.0 {
                    return (b.pos, dx);
                }
            }
            prev_pos = Some(b.pos);
        }
    }
    (LocalPointPx { x: 0.0, y: 0.0 }, 0.0)
}

fn verify_smooth_uturn_landing(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    mid_pos: LocalPointPx,
    prev_dx: f32,
) {
    let f1 = step_n(world, 1, obs, prefs, scene);
    let b1 = FrameProbe::new(&f1[0]).birds()[0].clone();
    let dx1 = b1.pos.x - mid_pos.x;
    let dy1 = b1.pos.y - mid_pos.y;
    assert!(dx1 > 0.0);
    assert!((dx1 - prev_dx).abs() < 2.5);
    assert!(dx1.hypot(dy1) < 15.0);

    let mut last_pos = b1.pos;
    let mut turned_left = false;
    let mut landed_left = false;
    for _ in 0..420 {
        let f = step_n(world, 1, obs, prefs, scene);
        let b = FrameProbe::new(&f[0]).birds()[0].clone();
        let step_dist = (b.pos.x - last_pos.x).hypot(b.pos.y - last_pos.y);
        assert!(step_dist < 20.0);
        if b.pos.x - last_pos.x < -1.0 {
            turned_left = true;
        }
        last_pos = b.pos;
        if !b.airborne && (100.0..=420.0).contains(&b.pos.x) {
            landed_left = true;
            break;
        }
    }
    assert!(turned_left && landed_left);
}

#[test]
fn r_37_bird_stays_on_visible_span_and_replans_without_teleport() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![
                win_rect(1, -900, 240, 100, 520, true),
                win_rect(2, 300, 300, 620, 580, false),
            ],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(1);

        let mut prev_pos: Option<LocalPointPx> = None;
        let mut moved_dest = false;
        for _ in 0..900 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let birds = FrameProbe::new(&f[0]).birds();
            assert_eq!(birds.len(), 1);
            let b = &birds[0];
            assert!((0.0..=1920.0).contains(&b.pos.x));
            assert!((0.0..=1080.0).contains(&b.pos.y));
            if let Some(prev) = prev_pos {
                assert!((b.pos.x - prev.x).hypot(b.pos.y - prev.y) < 45.0);
            }
            prev_pos = Some(b.pos);

            if b.pose_tag == "flying" && !moved_dest {
                obs.seq += 1;
                obs.windows_front_to_back[1] = win_rect(2, 1100, 300, 1420, 580, false);
                moved_dest = true;
            }
        }
        assert!(moved_dest);
    }
}

#[test]
fn r_38_foreground_window_switch_makes_bird_fly_to_new_window() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(1);

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![
                win_rect(1, 150, 240, 550, 520, true),
                win_rect(2, 850, 320, 1300, 620, false),
            ],
            cursor: None,
        };
        let f1 = step_n(&mut world, 1, &obs1, &prefs, &scene);
        let b1 = &FrameProbe::new(&f1[0]).birds()[0];
        assert!((150.0..=550.0).contains(&b1.pos.x));

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![
                win_rect(2, 850, 320, 1300, 620, true),
                win_rect(1, 150, 240, 550, 520, false),
            ],
            cursor: None,
        };
        let f2 = step_n(&mut world, 1, &obs2, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f2[0]).birds()[0].pose_tag, "flying");

        let mut landed_on_win2 = false;
        for _ in 0..320 {
            let f = step_n(&mut world, 1, &obs2, &prefs, &scene);
            let bl = &FrameProbe::new(&f[0]).birds()[0];
            if bl.pose_tag != "flying" && (850.0..=1300.0).contains(&bl.pos.x) {
                landed_on_win2 = true;
                break;
            }
        }
        assert!(landed_on_win2);
    }
}

#[test]
fn r_39_minimizing_window_makes_bird_fly_away() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(1);

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![
                win_rect(1, 200, 260, 600, 520, true),
                win_rect(2, 900, 420, 1400, 700, false),
            ],
            cursor: None,
        };
        let _ = step_n(&mut world, 1, &obs1, &prefs, &scene);

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![
                win_minimized(1, 200, 260, 600, 520),
                win_rect(2, 900, 420, 1400, 700, true),
            ],
            cursor: None,
        };
        let f2 = step_n(&mut world, 1, &obs2, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f2[0]).birds()[0].pose_tag, "flying");

        let mut landed_on_win2 = false;
        for _ in 0..320 {
            let f = step_n(&mut world, 1, &obs2, &prefs, &scene);
            let bl = &FrameProbe::new(&f[0]).birds()[0];
            if bl.pose_tag != "flying" && (900.0..=1400.0).contains(&bl.pos.x) {
                landed_on_win2 = true;
                break;
            }
        }
        assert!(landed_on_win2);

        let obs3 = DesktopObservation {
            seq: 3,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let f3 = step_n(&mut world, 1, &obs3, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f3[0]).birds()[0].pose_tag, "flying");
    }
}

#[test]
fn r_40_bird_walks_flies_and_pecks() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![
                win_rect(1, 100, 240, 860, 560, true),
                win_rect(2, 960, 320, 1720, 640, false),
            ],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(3);

        let mut saw_walk = false;
        let mut saw_fly = false;
        for _ in 0..700 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            for b in FrameProbe::new(&f[0]).birds() {
                saw_walk |= matches!(b.pose_tag, "crouching" | "hopping" | "walking");
                saw_fly |= b.pose_tag == "flying";
            }
            if saw_walk && saw_fly {
                break;
            }
        }

        obs.seq = 2;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 420, y: 240 },
            observed_ms: 100,
        });
        let mut saw_peck = false;
        for _ in 0..240 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            for b in FrameProbe::new(&f[0]).birds() {
                saw_walk |= matches!(b.pose_tag, "crouching" | "hopping" | "walking");
                saw_peck |= b.pose_tag == "pecking";
            }
            if saw_walk && saw_peck {
                break;
            }
        }
        assert!(saw_walk && saw_fly && saw_peck);
    }
}

#[test]
fn r_41_two_active_monitors_do_not_double_bird_speed() {
    for seed in REGRESSION_SEEDS {
        let mon_right = mon_1080p_96dpi();
        let mon_left = dual_4k_125_and_left_1080p_100()[1].clone();
        let win = win_rect(1, 100, 200, 620, 520, true);
        let cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 500, y: 200 },
            observed_ms: 16,
        });
        let prefs = AppPreferences::default();
        let scene = calm_bird_scene(1);

        let obs_one = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_right.clone()],
            windows_front_to_back: vec![win.clone()],
            cursor,
        };
        let obs_two = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_right, mon_left],
            windows_front_to_back: vec![win],
            cursor,
        };

        let mut w_one = SimulationWorld::new(seed);
        let mut w_two = SimulationWorld::new(seed);
        let f_init = step_n(&mut w_one, 1, &obs_one, &prefs, &scene);
        let _ = step_n(&mut w_two, 1, &obs_two, &prefs, &scene);
        let start_x = FrameProbe::new(&f_init[0]).birds()[0].pos.x;

        let f_one = step_n(&mut w_one, 45, &obs_one, &prefs, &scene);
        let f_two = step_n(&mut w_two, 45, &obs_two, &prefs, &scene);
        let x_one = FrameProbe::new(&f_one[0]).birds()[0].pos.x;
        let x_two = FrameProbe::new(&f_two[0]).birds()[0].pos.x;
        assert!((x_one - start_x).abs() > 15.0);
        assert!((x_one - x_two).abs() < 0.01);
    }
}

#[test]
fn r_42_birds_evade_approaching_snowplow() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        seed_ground_snow(&mut world, &mon, 8.5);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = calm_bird_scene(2);
        scene.layers.taskbar_cleaner = true;
        scene.layers.taskbar_accumulation = true;

        let mut saw_plow = false;
        let mut saw_evade = false;
        for _ in 0..700 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let probe = FrameProbe::new(&f[0]);
            if probe.entity_count("vehicle.winter-snowplow") > 0 {
                saw_plow = true;
                saw_evade |= probe.birds().iter().any(|b| b.pose_tag == "flying");
            }
            if saw_plow && saw_evade {
                break;
            }
        }
        assert!(saw_plow && saw_evade);
    }
}

#[test]
fn r_43_birds_hunt_emerged_worms_and_pluck_berries() {
    for seed in REGRESSION_SEEDS {
        verify_birds_hunt_emerged_worms(seed);
        verify_birds_pluck_bush_berries(seed);
    }
}

fn verify_birds_hunt_emerged_worms(seed: u64) {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene_on = calm_bird_scene(10);
    scene_on.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    scene_on.precipitation = PrecipitationMode::Off;
    scene_on.layers.micro_events = true;
    scene_on
        .category_selections
        .insert(EntityCategory::Flora, CategorySelection::Disabled);
    scene_on
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene_on.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.earthworm".to_string()],
        },
    );
    scene_on
        .category_caps
        .insert(EntityCategory::GroundCritter, 10);

    let mut scene_off = scene_on.clone();
    scene_off.layers.micro_events = false;

    let mut w_on = SimulationWorld::new(seed);
    let mut w_off = SimulationWorld::new(seed);
    let mut peak_worms = 0usize;
    let mut worm_dropped = false;
    let mut saw_peck_on = false;
    for _ in 0..360 {
        let f_on = step_n(&mut w_on, 1, &obs, &prefs, &scene_on);
        let f_off = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
        let p_on = FrameProbe::new(&f_on[0]);
        let p_off = FrameProbe::new(&f_off[0]);
        let worms_now = p_on.entity_count("critter.earthworm");
        peak_worms = peak_worms.max(worms_now);
        worm_dropped |= peak_worms > 0 && worms_now < peak_worms;
        saw_peck_on |= p_on.birds().iter().any(|b| b.pose_tag == "pecking");
        assert!(!p_off.birds().iter().any(|b| b.pose_tag == "pecking"));
    }
    assert!(peak_worms > 0 && worm_dropped && saw_peck_on);
}

fn verify_birds_pluck_bush_berries(seed: u64) {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene_on = calm_bird_scene(3);
    scene_on.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    scene_on.precipitation = PrecipitationMode::Off;
    scene_on.layers.flora_growth = true;
    scene_on.layers.micro_events = true;
    scene_on
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene_on
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene_on.category_selections.insert(
        EntityCategory::Flora,
        CategorySelection::Only {
            ids: vec!["flora.berry-bush".to_string()],
        },
    );

    let mut scene_off = scene_on.clone();
    scene_off.layers.micro_events = false;

    let mut w_on = SimulationWorld::new(seed);
    let mut w_off = SimulationWorld::new(seed);
    let mut saw_peck = false;
    let mut min_berries_on = 6usize;
    for _ in 0..120 {
        let f_on = step_n(&mut w_on, 1, &obs, &prefs, &scene_on);
        let f_off = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
        let p_on = FrameProbe::new(&f_on[0]);
        let p_off = FrameProbe::new(&f_off[0]);
        saw_peck |= p_on.birds().iter().any(|b| b.pose_tag == "pecking");
        if let Some(bush) = p_on.entities_of("flora.berry-bush").first() {
            min_berries_on = min_berries_on.min(bush.part_count);
        }
        if let Some(bush_off) = p_off.entities_of("flora.berry-bush").first() {
            assert_eq!(bush_off.part_count, 6);
        }
    }
    assert!(saw_peck && min_berries_on < 6);
}

#[test]
fn r_44_goose_honk_and_cat_stalk_startle_perched_bird_into_flight() {
    for seed in REGRESSION_SEEDS {
        verify_goose_honk_startles_bird(seed);
        verify_cat_stalk_startles_bird(seed);
    }
}

fn verify_goose_honk_startles_bird(seed: u64) {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene_on = calm_bird_scene(8);
    scene_on.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    scene_on.precipitation = PrecipitationMode::Off;
    scene_on
        .category_selections
        .insert(EntityCategory::Flora, CategorySelection::Disabled);
    scene_on
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene_on.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.mischief-goose".to_string()],
        },
    );

    let mut scene_off = scene_on.clone();
    scene_off.layers.micro_events = false;
    scene_on.layers.micro_events = true;

    let mut w_on = SimulationWorld::new(seed);
    let mut w_off = SimulationWorld::new(seed);
    let init = step_n(&mut w_on, 1, &obs, &prefs, &scene_off);
    let _ = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
    let mut prev_airborne_near = 0usize;
    assert!(
        FrameProbe::new(&init[0])
            .birds()
            .iter()
            .all(|b| !b.airborne)
    );

    let mut saw_honk_startle = false;
    for _ in 0..600 {
        let f_on = step_n(&mut w_on, 1, &obs, &prefs, &scene_on);
        let f_off = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
        let p_on = FrameProbe::new(&f_on[0]);
        let p_off = FrameProbe::new(&f_off[0]);
        assert_eq!(p_off.sound_wave_count(), 0);
        if let Some(goose) = p_on.entities_of("critter.mischief-goose").first() {
            let airborne_near = count_airborne_birds_near(&p_on, goose.pos.x, 165.0);
            if goose.pose_tag == "honking"
                && p_on.sound_wave_count() > 0
                && airborne_near > prev_airborne_near
            {
                saw_honk_startle = true;
            }
            prev_airborne_near = airborne_near;
        }
    }
    assert!(saw_honk_startle);
}

fn verify_cat_stalk_startles_bird(seed: u64) {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene_on = calm_bird_scene(8);
    scene_on.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    scene_on.precipitation = PrecipitationMode::Off;
    scene_on
        .category_selections
        .insert(EntityCategory::Flora, CategorySelection::Disabled);
    scene_on
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene_on
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene_on.category_selections.insert(
        EntityCategory::Pet,
        CategorySelection::Only {
            ids: vec!["pet.ginger-cat".to_string()],
        },
    );

    let mut scene_off = scene_on.clone();
    scene_off.layers.micro_events = false;
    scene_on.layers.micro_events = true;

    let mut w_on = SimulationWorld::new(seed);
    let mut w_off = SimulationWorld::new(seed);
    let init = step_n(&mut w_on, 1, &obs, &prefs, &scene_off);
    let _ = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
    assert!(
        FrameProbe::new(&init[0])
            .birds()
            .iter()
            .all(|b| !b.airborne)
    );

    let mut prev_airborne_near = 0usize;
    let mut saw_cat_startle = false;
    for tick_idx in 0..320 {
        let f_on = step_n(&mut w_on, 1, &obs, &prefs, &scene_on);
        let f_off = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
        let p_on = FrameProbe::new(&f_on[0]);
        let p_off = FrameProbe::new(&f_off[0]);
        if tick_idx < 100 {
            assert!(p_off.birds().iter().all(|b| !b.airborne));
        }
        if let Some(cat) = p_on.entities_of("pet.ginger-cat").first() {
            let airborne_near = count_airborne_birds_near(&p_on, cat.pos.x, 150.0);
            if !cat.sleeping && airborne_near > prev_airborne_near {
                saw_cat_startle = true;
            }
            prev_airborne_near = airborne_near;
        }
    }
    assert!(saw_cat_startle);
}

fn count_airborne_birds_near(probe: &FrameProbe<'_>, x_center: f32, radius: f32) -> usize {
    probe
        .birds()
        .into_iter()
        .filter(|b| b.airborne && (b.pos.x - x_center).abs() <= radius)
        .count()
}

fn calm_bird_scene(bird_count: u8) -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = bird_count;
    scene.holiday_policy = HolidayPolicy::Off;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.storm_cloud = false;
    scene.layers.flora_growth = false;
    scene
}

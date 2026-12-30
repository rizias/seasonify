use super::*;

fn woodpecker_roster_scene(id: &str) -> EditablePreset {
    use crate::world::{CategorySelection, EntityCategory};
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = crate::config::ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.layers.titmouse_at_cursor = true;
    scene.layers.flora_growth = true;
    scene.layers.spruce_tree = true;
    scene.bird_count = 1;
    scene.enabled_creatures = vec!["europe.robin".into()];
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec![id.into()],
        },
    );
    scene
}

fn assert_woodpecker_frame_invariants(world: &SimulationWorld, frame: &MonitorFrame, id: &str) {
    assert!(world.world_arena().entities().iter().all(|(_, ent)| {
        !matches!(ent.loco, crate::world::LocomotionState::Perching(_))
            || world
                .content_registry()
                .entity_by_id(ent.def)
                .is_none_or(|def| def.id != id)
    }));
    assert!(
        frame
            .entities
            .iter()
            .filter(|e| e.entity_id.as_ref() == id)
            .count()
            <= 1
    );
}

#[test]
fn selected_rig_bird_returns_from_offscreen_and_obeys_live_roster_changes() {
    use crate::world::EntityCategory;

    let id = "forest.woodpecker";
    let mut scene = woodpecker_roster_scene(id);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(160, 260, 1160, 720), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(707);
    let prefs = AppPreferences::default();
    let (mut approached, mut docked, mut departed, mut returned) = (false, false, false, false);
    let (mut rest_ticks, mut tick) = (0, 0);
    while tick < 1800 && !returned {
        tick += 1;
        let frame = &step_once(&mut world, tick, &obs, &prefs, &scene)[0];
        assert_woodpecker_frame_invariants(&world, frame, id);
        let Some(bird) = frame.entities.iter().find(|e| e.entity_id.as_ref() == id) else {
            continue;
        };
        assert_has_live_visual(&bird.visual);
        match bird.state.pose_tag.as_deref() {
            Some("flying") if docked => departed = true,
            Some("flying") => approached = true,
            Some("drumming") => {
                assert!(approached, "bird must fly in to reach the trunk");
                docked = true;
                if departed {
                    assert!(
                        rest_ticks >= 90,
                        "bird must rest offscreen before returning"
                    );
                    returned = true;
                }
            }
            Some("resting") if departed => {
                assert!(bird.pos.x < 0.0 || bird.pos.x >= frame.width_px as f32);
                rest_ticks += 1;
            }
            _ => {}
        }
    }
    assert!(
        returned,
        "bird must leave the monitor and return to bark after resting"
    );

    scene.layers.titmouse_at_cursor = false;
    let gated = step_once(&mut world, tick + 1, &obs, &prefs, &scene);
    assert!(gated[0].entities.iter().all(|e| e.entity_id.as_ref() != id));
    scene.layers.titmouse_at_cursor = true;
    scene.category_selections.remove(&EntityCategory::Bird);
    let legacy_selection = step_once(&mut world, tick + 2, &obs, &prefs, &scene);
    assert!(
        legacy_selection[0]
            .entities
            .iter()
            .all(|e| e.entity_id.as_ref() != id)
    );
    assert!(
        legacy_selection[0]
            .entities
            .iter()
            .any(|a| a.entity_id.as_ref() == "europe.robin")
    );
}

fn assert_manual_10_birds_and_custom_pack(
    world: &mut SimulationWorld,
    obs3: &DesktopObservation,
    prefs: &mut AppPreferences,
    scene: &mut EditablePreset,
) {
    scene.bird_count = 10;
    scene.enabled_creatures = vec!["europe.robin".into(), "jp.shima-enaga".into()];
    let f_manual = world.step(
        FixedTick {
            tick_index: 3,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: obs3,
            preferences: prefs,
            active_scene: scene,
        },
    );
    let manual_birds: Vec<String> = f_manual[0]
        .entities
        .iter()
        .filter(|a| a.category == crate::world::EntityCategory::Bird)
        .map(|a| a.entity_id.to_string())
        .collect();
    assert_eq!(manual_birds.len(), 10);
    assert!(
        manual_birds
            .iter()
            .all(|id| matches!(id.as_str(), "europe.robin" | "jp.shima-enaga"))
    );
    let tree_y3 = f_manual[0]
        .entities
        .iter()
        .find(|entity| entity.entity_id.as_ref() == "flora.spruce-tree")
        .expect("spruce tree moves to win2 once win1 closes")
        .pos
        .y;
    assert!((tree_y3 - 300.0).abs() < 1.0);

    register_test_kookaburra_pack(world);
    prefs.region_code = "AU".into();
    scene.enabled_creatures.clear();
    scene.bird_count = 2;
    let f_au = world.step(
        FixedTick {
            tick_index: 4,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: obs3,
            preferences: prefs,
            active_scene: scene,
        },
    );
    let au_bird = f_au[0]
        .entities
        .iter()
        .find(|a| a.category == crate::world::EntityCategory::Bird)
        .expect("custom AU bird");
    assert_eq!(au_bird.entity_id.as_ref(), "custom.kookaburra");
    assert_eq!(
        match &au_bird.visual {
            EntityVisualKind::Rig { palette, .. } => palette.get("wingBar").copied(),
            EntityVisualKind::Sprite { .. } => None,
        },
        Some(crate::ColorRgba::from_u8(0x8C, 0xC6, 0xE8, 255))
    );
}

fn assert_alt_tab_keeps_spruce_and_switches_to_jp(
    world: &mut SimulationWorld,
    mon: MonitorState,
    win1: crate::geometry::WindowSurface,
    win2: crate::geometry::WindowSurface,
    prefs: &mut AppPreferences,
    scene: &EditablePreset,
) -> crate::geometry::WindowSurface {
    let mut win1_bg = win1;
    win1_bg.is_foreground = false;
    let mut win2_fg = win2;
    win2_fg.is_foreground = true;
    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win2_fg.clone(), win1_bg],
        cursor: None,
    };
    prefs.region_code = "JP".into();
    let f_jp = step_once(world, 2, &obs2, prefs, scene);
    let tree_y2 = f_jp[0]
        .entities
        .iter()
        .find(|entity| entity.entity_id.as_ref() == "flora.spruce-tree")
        .expect("spruce tree must stay on win1 after Alt-Tab")
        .pos
        .y;
    assert!(
        (tree_y2 - 260.0).abs() < 1.0,
        "spruce tree must NOT jump to newly focused win2 (got y={tree_y2})"
    );
    assert_eq!(
        f_jp[0]
            .entities
            .iter()
            .find(|a| a.category == crate::world::EntityCategory::Bird)
            .map(|a| a.entity_id.as_ref()),
        Some("jp.shima-enaga"),
        "JP region must feature Shima-enaga snow fairy"
    );
    win2_fg
}

#[test]
fn v07_regional_birds_manual_selection_up_to_10_and_stable_spruce_anchor() {
    let mon = make_monitor(1, "M1", 0);
    let win1 = make_win(1, DesktopRectPx::new(100, 260, 520, 620), true);
    let win2 = make_win(2, DesktopRectPx::new(720, 300, 1180, 660), false);

    let mut prefs = AppPreferences {
        region_code: "US".into(),
        ..Default::default()
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 4;
    scene.enabled_creatures.clear();
    scene.layers.spruce_tree = true;

    let mut world = SimulationWorld::new(701);
    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win1.clone(), win2.clone()],
        cursor: None,
    };
    let f_us = step_once(&mut world, 1, &obs1, &prefs, &scene);
    let us_species: Vec<String> = f_us[0]
        .entities
        .iter()
        .filter(|a| a.category == crate::world::EntityCategory::Bird)
        .map(|a| a.entity_id.to_string())
        .collect();
    assert_eq!(us_species.len(), 4);
    assert!(
        us_species.contains(&"na.cardinal".to_string())
            && us_species.contains(&"na.blue-jay".to_string()),
        "US flock must include Cardinal & Blue Jay from North America pack, got {us_species:?}"
    );
    let tree_y1 = f_us[0]
        .entities
        .iter()
        .find(|entity| entity.entity_id.as_ref() == "flora.spruce-tree")
        .expect("spruce tree on win1")
        .pos
        .y;
    assert!((tree_y1 - 260.0).abs() < 1.0);

    let win2_fg = assert_alt_tab_keeps_spruce_and_switches_to_jp(
        &mut world,
        mon.clone(),
        win1,
        win2,
        &mut prefs,
        &scene,
    );
    let obs3 = DesktopObservation {
        seq: 3,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win2_fg],
        cursor: None,
    };
    assert_manual_10_birds_and_custom_pack(&mut world, &obs3, &mut prefs, &mut scene);
}

fn make_v20_sandbox_obs_and_scene() -> (DesktopObservation, EditablePreset) {
    let mut mon = make_monitor(1, "M1", 0);
    mon.friendly_name = "Monitor 1".into();
    let win = make_win(11, DesktopRectPx::new(200, 260, 1100, 760), true);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 25;
    scene.climate_mode = crate::ClimateMode::Sandbox;
    scene.holiday_policy = crate::HolidayPolicy::AutoNewYear;
    scene.layers.spruce_tree = true;
    scene.layers.holiday_garlands = true;
    scene.layers.storm_cloud = true;
    scene.layers.soft_lightning = true;
    scene.layers.flora_growth = true;
    (obs, scene)
}

fn observe_summer_sandbox_frames(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (MonitorFrame, bool, bool) {
    let mut saw_sakura = false;
    let mut saw_storm = false;
    let mut last_frame = None;
    for t in 1..=240u64 {
        let frames = world.step(
            FixedTick {
                tick_index: t,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: obs,
                preferences: prefs,
                active_scene: scene,
            },
        );
        let f = &frames[0];
        assert!(
            !f.entities
                .iter()
                .any(|entity| entity.entity_id.as_ref() == "flora.spruce-tree"),
            "Holiday spruce must NOT render in July under AutoNewYear"
        );
        assert!(
            !f.decor.iter().any(|item| item.kind == DecorKind::Strand),
            "Holiday garlands must NOT render in July under AutoNewYear"
        );
        saw_sakura |= f
            .entities
            .iter()
            .any(|e| e.entity_id.as_ref() == "flora.sakura-tree");
        for layer in &f.atmosphere {
            if let AtmosphereVisual::StormCloud(c) = layer {
                saw_storm = true;
                assert!(
                    c.lightning_alpha <= 0.121,
                    "Soft lightning alpha must stay <= 0.12"
                );
            }
        }
        last_frame = Some(frames.into_iter().next().unwrap());
    }
    (last_frame.unwrap(), saw_sakura, saw_storm)
}

#[test]
fn v20_flock_25_birds_sandbox_sakura_in_snow_and_holiday_calendar_gate() {
    let mut world = SimulationWorld::new(2026);
    let (obs, scene) = make_v20_sandbox_obs_and_scene();
    let prefs = AppPreferences::default();

    world.set_wall_clock(182, 14);
    let (f, saw_sakura, saw_storm) =
        observe_summer_sandbox_frames(&mut world, &obs, &prefs, &scene);
    let bird_n = f
        .entities
        .iter()
        .filter(|a| a.category == crate::world::EntityCategory::Bird)
        .count();
    assert_eq!(bird_n, 25, "v2.0 flock cap must support 25 birds");
    assert!(
        saw_sakura,
        "Sandbox mode must allow Sakura tree in winter snow"
    );
    assert!(saw_storm, "Sandbox mode must spawn drifting storm cloud");

    world.set_wall_clock(360, 14);
    let f_dec = world.step(
        FixedTick {
            tick_index: 241,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );
    assert!(
        f_dec[0]
            .entities
            .iter()
            .any(|entity| entity.entity_id.as_ref() == "flora.spruce-tree"),
        "Dec 26 under AutoNewYear must enable holiday spruce"
    );
    assert!(
        f_dec[0]
            .entities
            .iter()
            .any(|e| e.entity_id.as_ref() == "holiday.cornice-lights"),
        "Dec 26 under AutoNewYear must enable under-cornice corner lights"
    );
}

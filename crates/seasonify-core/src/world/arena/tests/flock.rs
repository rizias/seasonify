use super::*;
use crate::simulation::{FixedTick, SimInput, SimulationWorld};
use std::sync::Arc;

const FLOCK: &str = r#"{
    "schemaVersion": 3, "packId": "test.flock", "names": {"en": "Test", "ru": "Test"}, "version": "1",
    "toggles":[{"id":"test.show","names": {"en": "Show", "ru": "Show"},"default":false,"legacyLayerField":"spruceTree"}],
    "entities":[
        {"id":"test.first","category":"bird","names": {"en": "First", "ru": "First"},
         "tags":["flocking","bird"],"regions":["XX"],"seasons":["winter"],"gate":"test.show",
         "spawn":{"count":1,"timeOfDay":"day"},
         "locomotion":{"kind":"percher","hopSpeedDipS":100,"flightSpeedDipS":200},
         "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}},
        {"id":"test.second","category":"bird","names": {"en": "Second", "ru": "Second"},
         "tags":["flocking","bird"],"regions":["XX"],"seasons":["winter"],"gate":"test.show",
         "spawn":{"count":1,"timeOfDay":"day"},
         "locomotion":{"kind":"percher","hopSpeedDipS":100,"flightSpeedDipS":200},
         "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}}
    ]
}"#;

fn step(world: &mut SimulationWorld, scene: &EditablePreset) -> Vec<(EntityInstanceId, String)> {
    let tick_index = world.ticks_simulated() + 1;
    let frames = world.step(
        FixedTick {
            tick_index,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &crate::geometry::DesktopObservation {
                seq: tick_index,
                topology_epoch: 1,
                monitors: vec![test_mon(1, 0, 1920, 1080)],
                windows_front_to_back: vec![make_test_window(
                    1,
                    DesktopRectPx::new(100, 200, 1500, 800),
                    false,
                )],
                cursor: None,
            },
            preferences: &crate::AppPreferences {
                region_code: "XX".into(),
                ..Default::default()
            },
            active_scene: scene,
        },
    );
    frames[0]
        .entities
        .iter()
        .filter(|entity| entity.category == EntityCategory::Bird)
        .map(|entity| (entity.id, entity.entity_id.to_string()))
        .collect()
}

#[test]
fn explicit_flock_counts_replace_the_automatic_distribution() -> Result<(), String> {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, false)?));
    world.set_wall_clock(10, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.spruce_tree = true;
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["test.first".into(), "test.second".into()],
        },
    );
    scene.entity_counts.insert("test.first".into(), 30);
    scene.entity_counts.insert("test.second".into(), 0);
    let birds = step(&mut world, &scene);
    assert_eq!(birds.len(), 30);
    assert!(birds.iter().all(|(_, id)| id == "test.first"));
    scene.entity_counts.insert("test.first".into(), 1);
    assert_eq!(step(&mut world, &scene).len(), 1);
    scene.entity_counts.clear();
    assert_eq!(
        step(&mut world, &scene).len(),
        usize::from(scene.bird_count)
    );
    Ok(())
}

#[test]
fn manual_flock_obeys_supplied_solar_hour_in_live_weather() -> Result<(), String> {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, false)?));
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.spruce_tree = true;
    scene.bird_count = 2;
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["test.first".into(), "forest.pygmy-owl".into()],
        },
    );
    for (hour, visible) in [
        (12, "test.first"),
        (23, "forest.pygmy-owl"),
        (13, "test.first"),
    ] {
        world.set_wall_clock(10, hour);
        let birds = step(&mut world, &scene);
        assert_eq!(birds.len(), 2);
        assert!(birds.iter().all(|(_, name)| name == visible), "{birds:?}");
    }
    Ok(())
}

#[test]
fn independent_external_gate_keeps_flock_when_builtin_toggle_is_off() -> Result<(), String> {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, false)?));
    world.set_wall_clock(10, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.titmouse_at_cursor = false;
    scene.layers.spruce_tree = true;
    scene.bird_count = 2;
    scene.enabled_creatures = vec!["eurasia.bullfinch".into(), "test.first".into()];
    let birds = step(&mut world, &scene);
    assert_eq!(birds.len(), 2);
    assert!(birds.iter().all(|(_, name)| name == "test.first"));
    scene.layers.spruce_tree = false;
    assert!(step(&mut world, &scene).is_empty());
    Ok(())
}

#[test]
fn reversing_two_species_preserves_all_three_live_flock_handles() -> Result<(), String> {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, false)?));
    world.set_wall_clock(10, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.spruce_tree = true;
    scene.layers.titmouse_at_cursor = false;
    scene.bird_count = 3;
    let before = step(&mut world, &scene);
    assert_eq!(before.len(), 3);
    assert_eq!(before.iter().filter(|(_, s)| s == "test.first").count(), 2);
    assert_eq!(before.iter().filter(|(_, s)| s == "test.second").count(), 1);
    let mut expanded: serde_json::Value = serde_json::from_str(FLOCK).map_err(|e| e.to_string())?;
    let entities = expanded["entities"]
        .as_array_mut()
        .ok_or("missing roster")?;
    let mut extra = entities[0].clone();
    extra["id"] = "test.third".into();
    entities.push(extra);
    for roster in [FLOCK, &expanded.to_string()] {
        world.set_content_registry(Arc::new(interactions::registry_for(roster, true)?));
        for _ in 0..2 {
            let after = step(&mut world, &scene);
            assert_eq!(after.len(), 3);
            for pair in &before {
                assert!(after.contains(pair), "{pair:?} missing in {after:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn reordering_auto_roster_preserves_canonical_identity_of_each_handle() -> Result<(), String> {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, false)?));
    world.set_wall_clock(10, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.spruce_tree = true;
    scene.bird_count = 2;
    let before = step(&mut world, &scene);
    assert_eq!(before.len(), 2);
    assert!(before.iter().any(|(_, name)| name == "test.first"));
    assert!(before.iter().any(|(_, name)| name == "test.second"));
    world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, true)?));
    let after = step(&mut world, &scene);
    assert_eq!(after.len(), before.len());
    for pair in before {
        assert!(after.contains(&pair), "{pair:?} missing in {after:?}");
    }
    scene.bird_count = 1;
    let remaining = step(&mut world, &scene);
    assert_eq!(remaining.len(), 1);
    for reverse in [false, true] {
        world.set_content_registry(Arc::new(interactions::registry_for(FLOCK, reverse)?));
        assert_eq!(step(&mut world, &scene), remaining);
    }
    Ok(())
}

fn assert_bird_pose_matches_activity(
    tick: u64,
    ent: &crate::render::EntityVisual,
    saw_flying: &mut bool,
    saw_perched_after_flight: &mut bool,
) {
    let tag = ent.state.pose_tag.as_deref();
    if tag == Some("flying") {
        *saw_flying = true;
    } else if tag == Some("perched") {
        *saw_perched_after_flight |= *saw_flying;
    }
    match &ent.visual {
        crate::render::EntityVisualKind::Sprite { row, .. } => {
            if tag == Some("flying") {
                assert_eq!(
                    *row, 1,
                    "tick {tick}: flying sprite bird must use fly row 1"
                );
            } else if tag == Some("perched") {
                assert_eq!(
                    *row, 0,
                    "tick {tick}: perched sprite bird {} stuck on non-idle row {row}",
                    ent.entity_id
                );
            }
        }
        crate::render::EntityVisualKind::Rig { rig, pose, .. } => {
            let bone = |name: &str| {
                let idx = rig.bone_index(name)?;
                pose.bones.iter().find(|b| b.bone_index == idx)
            };
            if tag == Some("flying")
                && let Some(fw) = bone("front-wing")
            {
                assert!(fw.alpha > 0.5, "tick {tick}: flying bird front-wing hidden");
            }
            if tag == Some("perched")
                && let Some(fw) = bone("front-wing")
            {
                assert!(
                    fw.alpha < 0.05,
                    "tick {tick}: perched bird {} stuck flapping front-wing (alpha={})",
                    ent.entity_id,
                    fw.alpha
                );
            }
        }
    }
}

#[test]
fn perched_birds_return_to_idle_clip_after_landing_during_delivery() {
    let mut world = SimulationWorld::new(42);
    world.set_wall_clock(1, 12);
    let scene = PresetDefinition::cozy_winter().spec;
    let mut saw_flying = false;
    let mut saw_perched_after_flight = false;
    for tick in 1..=540 {
        let frames = world.step(
            FixedTick {
                tick_index: tick,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &crate::geometry::DesktopObservation {
                    seq: tick,
                    topology_epoch: 1,
                    monitors: vec![test_mon(1, 0, 1280, 720)],
                    windows_front_to_back: vec![make_test_window(
                        1,
                        DesktopRectPx::new(160, 180, 740, 560),
                        false,
                    )],
                    cursor: None,
                },
                preferences: &crate::AppPreferences {
                    region_code: "RU".into(),
                    ..Default::default()
                },
                active_scene: &scene,
            },
        );
        for ent in frames[0]
            .entities
            .iter()
            .filter(|e| e.category == EntityCategory::Bird)
        {
            assert_bird_pose_matches_activity(
                tick,
                ent,
                &mut saw_flying,
                &mut saw_perched_after_flight,
            );
        }
    }
    assert!(saw_flying, "expected birds to fly during winter scene");
    assert!(
        saw_perched_after_flight,
        "expected birds to land and perch after flying"
    );
}

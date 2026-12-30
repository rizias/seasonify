use super::*;

struct TeaFixture {
    world: SimulationWorld,
    scene: EditablePreset,
    obs: DesktopObservation,
    hog_id: crate::world::EntityInstanceId,
    bear_id: crate::world::EntityInstanceId,
    tag: usize,
    join_rule: u8,
    walk_cid: crate::world::ClipId,
}

fn pin_ground_x(ent: &mut crate::world::EntityInstance, x: f32) {
    if let Anchor::Surface { offset_x, .. } = &mut ent.anchor {
        *offset_x = x;
    }
    ent.kin.pos = [x, 1040.0];
    ent.kin.grounded = true;
}

fn setup_tea_approach() -> TeaFixture {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/hedgehog-tale");
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let reg = std::sync::Arc::new(reg);
    let (Some((lie_cid, _)), Some((walk_cid, _))) = (
        reg.clip_by_name("tale.hedgehog.lie_stars"),
        reg.clip_by_name("tale.hedgehog.walk"),
    ) else {
        panic!("missing tale.hedgehog clips");
    };
    let (Some(tea_host), Some(hog_def), Some(bear_def)) = (
        reg.tags().lookup("tea-host"),
        reg.def_id_for("tale.hedgehog"),
        reg.def_id_for("tale.bear-cub"),
    ) else {
        panic!("missing hedgehog-tale registry entries");
    };
    let rule_idx = |name: &str| {
        reg.entity_by_id(hog_def)
            .and_then(|d| d.behaviors.iter().position(|b| b.id == name))
            .map_or_else(|| panic!("missing {name}"), |i| i as u8)
    };
    let (lie_rule, join_rule) = (
        rule_idx("lie-back-watch-stars"),
        rule_idx("join-bear-for-tea"),
    );
    let mut world = SimulationWorld::new(91);
    world.set_content_registry(reg);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only {
            ids: vec!["tale.hedgehog".into(), "tale.bear-cub".into()],
        },
    );
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1920, 1080)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let tag = usize::from(tea_host.0);
    let (hog_id, bear_id) = place_tea_actors(&mut world, hog_def, bear_def, lie_cid, lie_rule, tag);
    TeaFixture {
        world,
        scene,
        obs,
        hog_id,
        bear_id,
        tag,
        join_rule,
        walk_cid,
    }
}

fn place_tea_actors(
    world: &mut SimulationWorld,
    hog_def: crate::world::EntityDefId,
    bear_def: crate::world::EntityDefId,
    lie_cid: crate::world::ClipId,
    lie_rule: u8,
    tag: usize,
) -> (
    crate::world::EntityInstanceId,
    crate::world::EntityInstanceId,
) {
    let (mut hog_id, mut bear_id) = (None, None);
    for (id, ent) in world.world_arena_mut().entities_mut().iter_mut() {
        if ent.def == hog_def {
            pin_ground_x(ent, 400.0);
            ent.anim.clip = lie_cid;
            ent.brain.active = Some(crate::world::ActiveEvent {
                rule: lie_rule,
                phase: crate::world::EventPhase::Perform,
                elapsed: 0.2,
                target: None,
                socket: None,
                intent: crate::world::MotionIntent::HoldInPlace,
            });
            hog_id = Some(id);
        } else if ent.def == bear_def {
            pin_ground_x(ent, 640.0);
            ent.tags.insert(tag);
            bear_id = Some(id);
        }
    }
    let (Some(hog_id), Some(bear_id)) = (hog_id, bear_id) else {
        panic!("expected both hedgehog and bear cub to spawn");
    };
    (hog_id, bear_id)
}

#[test]
fn hedgehog_switches_from_lie_stars_to_walk_when_approaching_tea() {
    let mut f = setup_tea_approach();
    let prefs = AppPreferences::default();
    let mut saw_moving_approach = false;
    for tick in 2..=120 {
        if let Some(bear) = f.world.world_arena_mut().entities_mut().get_mut(f.bear_id) {
            pin_ground_x(bear, 640.0);
            bear.kin.vel = [0.0, 0.0];
            bear.brain.active = None;
            bear.tags.insert(f.tag);
        }
        let mut step_obs = f.obs.clone();
        step_obs.seq = tick;
        let _ = step_world(
            &mut f.world,
            tick,
            FixedTick::HZ_60,
            &step_obs,
            &prefs,
            &f.scene,
        );
        let Some(hog) = f.world.world_arena().entities().get(f.hog_id) else {
            panic!("hedgehog disappeared");
        };
        let approaching = hog.brain.active.is_some_and(|a| {
            a.rule == f.join_rule && a.phase == crate::world::EventPhase::Approach
        });
        if hog.kin.vel[0].abs() > 2.0 && approaching {
            saw_moving_approach = true;
            assert_eq!(
                hog.anim.clip, f.walk_cid,
                "hedgehog must walk during approach"
            );
        }
    }
    assert!(
        saw_moving_approach,
        "expected join-bear-for-tea to approach bear"
    );
}

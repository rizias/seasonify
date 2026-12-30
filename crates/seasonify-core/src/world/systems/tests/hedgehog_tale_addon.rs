use super::*;

#[test]
fn hedgehog_tale_addon_spawns_all_selected_ground_critters_in_normal_winter() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs")
        .join("hedgehog-tale");
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let mut world = SimulationWorld::new(77);
    world.set_content_registry(std::sync::Arc::new(reg));
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only {
            ids: vec![
                "tale.hedgehog".into(),
                "tale.bear-cub".into(),
                "tale.white-horse".into(),
                "tale.big-filin".into(),
            ],
        },
    );
    let prefs = AppPreferences::default();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1920, 1080)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let frames = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    for expected in [
        "tale.hedgehog",
        "tale.bear-cub",
        "tale.white-horse",
        "tale.big-filin",
    ] {
        assert!(
            frames[0]
                .entities
                .iter()
                .any(|e| e.entity_id.as_ref() == expected),
            "expected '{expected}' to spawn in normal winter when selected"
        );
    }
}

pub(super) fn spawn_falling_hat(
    world: &mut SimulationWorld,
    reg: &ContentRegistry,
    pos: [f32; 2],
    seed: u64,
) {
    let Some(hat_compiled) = reg.compiled_for("prop.falling-festive-hat") else {
        panic!("missing prop.falling-festive-hat");
    };
    let mut hat = world.world_arena_mut().entities_mut().spawn_instance(
        hat_compiled,
        MonitorInstanceId(1),
        seed,
        crate::world::EntityFlags::NONE,
    );
    hat.anchor = Anchor::Free;
    hat.kin.pos = pos;
    hat.kin.grounded = false;
    world.world_arena_mut().entities_mut().insert_entity(hat);
}

#[test]
fn owl_stare_locks_locomotion_and_walk_gait_disables_squash_distortion() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs")
        .join("owls");
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty());
    let reg = std::sync::Arc::new(reg);
    let Some((stare_cid, _)) = reg.clip_by_name("owls.stare") else {
        panic!("missing owls.stare");
    };
    let mut world = SimulationWorld::new(88);
    world.set_content_registry(reg);
    world.set_wall_clock(14, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.enabled_creatures = vec!["owls.snowy-owl".into()];
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(200, 260, 860, 560));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: vec![w1],
        cursor: None,
    };
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let Some(eid) = world
        .world_arena_mut()
        .entities_mut()
        .iter_mut()
        .find_map(|(id, e)| {
            matches!(e.loco, crate::world::LocomotionState::Perching(_)).then(|| {
                if let crate::world::LocomotionState::Perching(m) = &mut e.loco {
                    m.flight = None;
                    m.window_id = crate::geometry::WindowInstanceId {
                        token: 1,
                        generation: 1,
                    };
                }
                id
            })
        })
    else {
        panic!("expected spawned snowy owl");
    };
    let Ok(stare_tick) =
        wait_until_autonomous_stare(&mut world, &mut obs, &prefs, &scene, eid, stare_cid)
    else {
        panic!("expected owl to enter owls.stare");
    };
    let mut locked_pos = None;
    for tick in stare_tick..=(stare_tick + 60) {
        obs.seq = tick;
        let frames = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        let Some(ent) = world.world_arena().entities().get(eid) else {
            panic!("missing owl entity");
        };
        if ent.anim.clip == stare_cid {
            let prev = *locked_pos.get_or_insert(ent.kin.pos);
            assert!(
                (ent.kin.pos[0] - prev[0]).abs() < 0.01 && (ent.kin.pos[1] - prev[1]).abs() < 0.01,
                "owl must not move while staring at monitor"
            );
        }
        for vis in frames[0]
            .entities
            .iter()
            .filter(|v| v.entity_id.as_ref() == "owls.snowy-owl")
        {
            if let crate::render::EntityVisualKind::Sprite { squash, .. } = vis.visual {
                assert_eq!(squash, [1.0, 1.0], "walking owl must never squash/stretch");
            }
        }
    }
}

fn assert_curious_row4_sequence(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    eid: crate::world::EntityInstanceId,
    curious_cid: crate::world::ClipId,
) -> Result<(), String> {
    obs.cursor = Some(crate::geometry::CursorSample {
        pos: crate::geometry::DesktopPointPx { x: 392, y: 224 },
        observed_ms: 32,
    });
    let mut row4_cols = [false; 4];
    for tick in 2..=220u64 {
        obs.seq = tick;
        if let Some(c) = &mut obs.cursor {
            c.observed_ms = tick * 16;
        }
        let frames = step_world(world, tick, FixedTick::HZ_60, obs, prefs, scene);
        let ent = world.world_arena().entities().get(eid).ok_or("missing")?;
        for vis in frames[0]
            .entities
            .iter()
            .filter(|v| v.entity_id.as_ref() == "owls.snowy-owl")
        {
            if let crate::render::EntityVisualKind::Sprite {
                row, col, squash, ..
            } = vis.visual
            {
                assert_eq!(squash, [1.0, 1.0], "owl must never squash");
                if ent.anim.clip == curious_cid && row == 4 && usize::from(col) < 4 {
                    assert!(
                        vis.rotation_rad.abs() < 1e-4,
                        "curious owl must not tilt whole body by 16 deg"
                    );
                    row4_cols[usize::from(col)] = true;
                }
            }
        }
    }
    assert_eq!(
        row4_cols, [true; 4],
        "expected all 4 curious Row 4 frames to play: {row4_cols:?}"
    );
    Ok(())
}

#[test]
fn owl_cursor_reaction_plays_curious_row4_with_zero_tilt_and_squash() -> Result<(), String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs")
        .join("owls");
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty());
    let reg = std::sync::Arc::new(reg);
    let (_, curious_cid) = (
        reg.clip_by_name("owls.idle").ok_or("missing owls.idle")?.0,
        reg.clip_by_name("owls.curious")
            .ok_or("missing owls.curious")?
            .0,
    );
    let mut world = SimulationWorld::new(55);
    world.set_content_registry(reg);
    world.set_wall_clock(14, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.enabled_creatures = vec!["owls.snowy-owl".into()];
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(160, 260, 860, 560));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: vec![w1],
        cursor: None,
    };
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let eid = world
        .world_arena_mut()
        .entities_mut()
        .iter_mut()
        .find_map(|(id, e)| {
            matches!(e.loco, crate::world::LocomotionState::Perching(_)).then(|| {
                if let crate::world::LocomotionState::Perching(m) = &mut e.loco {
                    m.flight = None;
                    m.window_id = crate::geometry::WindowInstanceId {
                        token: 1,
                        generation: 1,
                    };
                    m.offset_x = 180.0;
                }
                e.kin.pos = [340.0, 260.0];
                id
            })
        })
        .ok_or("expected snowy owl")?;

    assert_curious_row4_sequence(&mut world, &mut obs, &prefs, &scene, eid, curious_cid)
}

fn spawn_bear_and_cat_hats(
    world: &mut SimulationWorld,
    reg: &ContentRegistry,
    frame: &MonitorFrame,
) {
    let Some(bear) = frame
        .entities
        .iter()
        .find(|e| e.entity_id.as_ref() == "tale.bear-cub")
    else {
        panic!("missing spawned bear cub");
    };
    let Some(cat) = frame
        .entities
        .iter()
        .find(|e| e.entity_id.as_ref() == "pet.ginger-cat")
    else {
        panic!("missing spawned ginger cat");
    };
    spawn_falling_hat(world, reg, [bear.pos.x, (bear.pos.y - 82.0).max(8.0)], 101);
    spawn_falling_hat(world, reg, [cat.pos.x, (cat.pos.y - 24.0).max(8.0)], 103);
}

fn wait_for_bear_hat_visual(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> bool {
    for tick in 2..=180u64 {
        let frames = step_world(world, tick, FixedTick::HZ_60, obs, prefs, scene);
        if let Some(b) = frames[0]
            .entities
            .iter()
            .find(|e| e.entity_id.as_ref() == "tale.bear-cub")
            && let crate::render::EntityVisualKind::Sprite {
                worn_head: Some(wh),
                attachment_rig,
                ..
            } = &b.visual
        {
            assert!(attachment_rig.is_none());
            assert!(wh.atlas.is_some());
            assert!((0.15..=0.38).contains(&wh.head_uv[1]));
            return true;
        }
    }
    false
}

#[test]
fn modular_head_wearable_works_on_ground_critter_and_skips_unmarked_entities() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs")
        .join("hedgehog-tale");
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty());
    let reg = std::sync::Arc::new(reg);
    let mut world = SimulationWorld::new(55);
    world.set_content_registry(reg.clone());
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 0;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only {
            ids: vec!["tale.bear-cub".into()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::Pet,
        crate::world::CategorySelection::Only {
            ids: vec!["pet.ginger-cat".into()],
        },
    );
    let prefs = AppPreferences::default();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let frames0 = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    spawn_bear_and_cat_hats(&mut world, &reg, &frames0[0]);
    let caught_with_head_visual = wait_for_bear_hat_visual(&mut world, &obs, &prefs, &scene);
    assert!(caught_with_head_visual, "marked Bear Cub must catch hat");
    let Some(cat_def) = reg.compiled_for("pet.ginger-cat").map(|c| c.def_id) else {
        panic!("missing ginger-cat def");
    };
    let Some(cat_ent) = world
        .world_arena()
        .entities()
        .iter()
        .find_map(|(_, e)| (e.def == cat_def).then_some(e))
    else {
        panic!("missing live ginger cat");
    };
    assert!(
        cat_ent.worn_def.is_none(),
        "unmarked cat must not catch hat"
    );
}

pub(super) fn dump_bgra_frame(
    painter: &mut crate::painter::WinterScenePainter,
    frame: &crate::render::MonitorFrame,
    w: u32,
    h: u32,
    out_path: &std::path::Path,
) {
    use crate::ScenePainter;
    let mut surface = crate::offscreen::SoftwareSurface::new(w, h);
    let _ = painter.draw(frame, &mut surface);
    if let Err(err) = std::fs::write(out_path, surface.pixels_bgra()) {
        panic!("failed writing raw frame: {err}");
    }
}

use super::*;

#[test]
fn two_hundred_birds_keep_stable_ids_and_scales_without_stacking_thrash() {
    let mon = percher_motion(1, 0, 1920, 1080);
    let mut world = SimulationWorld::new(91);
    world.set_wall_clock(12, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = false;
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["eurasia.bullfinch".to_string()],
        },
    );
    scene
        .entity_counts
        .insert("eurasia.bullfinch".to_string(), 200);
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(80, 260, 1840, 880));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1],
        cursor: None,
    };
    let first = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let baseline: std::collections::BTreeMap<_, _> = first[0]
        .entities
        .iter()
        .filter(|e| e.entity_id.as_ref() == "eurasia.bullfinch")
        .map(|e| (e.id, e.scale))
        .collect();
    assert_eq!(baseline.len(), 200);
    let unique_x: std::collections::BTreeSet<i32> = first[0]
        .entities
        .iter()
        .filter(|e| e.entity_id.as_ref() == "eurasia.bullfinch")
        .map(|e| e.pos.x.round() as i32)
        .collect();
    assert!(
        unique_x.len() >= 120,
        "200 birds must spread across ledge instead of piling onto 10 pixels (unique_x={})",
        unique_x.len()
    );
    for t in 2..=120u64 {
        let frames = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
        let now: std::collections::BTreeMap<_, _> = frames[0]
            .entities
            .iter()
            .filter(|e| e.entity_id.as_ref() == "eurasia.bullfinch")
            .map(|e| (e.id, e.scale))
            .collect();
        assert_eq!(
            now, baseline,
            "tick {t}: 200 birds must keep identical IDs and scales without thrash/pulsing"
        );
    }
}

#[test]
fn falling_wearable_prop_equips_onto_bird_head_and_stays_in_flight() {
    let mon = percher_motion(1, 0, 1280, 720);
    let mut world = SimulationWorld::new(33);
    world.set_wall_clock(14, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = false;
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(160, 260, 1080, 600));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1],
        cursor: None,
    };
    let f1 = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let bird = f1[0]
        .entities
        .iter()
        .find(|e| e.category == EntityCategory::Bird)
        .cloned();
    let Some(bird) = bird else {
        panic!("expected a perched bird");
    };
    assert!(bird.attachment.is_none());

    let reg = world.registry_arc();
    let Some(compiled) = reg.compiled_for("prop.falling-festive-hat") else {
        panic!("prop.falling-festive-hat must exist in builtin core pack");
    };
    let mut hat = world.world_arena_mut().entities_mut().spawn_instance(
        compiled,
        MonitorInstanceId(1),
        99,
        crate::world::EntityFlags::EVICTABLE,
    );
    hat.anchor = Anchor::Free;
    hat.kin.pos = [bird.pos.x, (bird.pos.y - 60.0).max(4.0)];
    hat.kin.grounded = false;
    world.world_arena_mut().entities_mut().insert_entity(hat);

    let mut equipped = false;
    for t in 2..=180u64 {
        let frames = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
        if frames[0].entities.iter().any(|e| {
            e.category == EntityCategory::Bird && e.attachment.as_deref() == Some("festive_hat")
        }) {
            equipped = true;
            break;
        }
    }
    assert!(
        equipped,
        "falling wearable prop must attach onto the bird's head"
    );
}

#[test]
fn owls_and_hedgehog_tale_packs_validate_cleanly_with_zero_warnings() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs");
    for sub in ["owls", "hedgehog-tale"] {
        let dir = root.join(sub);
        let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
        assert!(
            warnings.is_empty(),
            "pack '{sub}' must load with zero warnings, got: {warnings:?}"
        );
        if sub == "owls" {
            assert!(reg.get_entity("owls.snowy-owl").is_some());
            assert!(reg.get_entity("owls.long-eared-owl").is_some());
        } else {
            assert!(reg.get_entity("tale.hedgehog").is_some());
            assert!(reg.get_entity("tale.bear-cub").is_some());
            assert!(reg.get_entity("tale.white-horse").is_some());
            assert!(reg.get_entity("tale.mist-owl").is_some());
        }
    }
}

pub(super) fn wait_until_autonomous_stare(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &crate::config::EditablePreset,
    eid: crate::world::EntityInstanceId,
    stare_cid: crate::world::ClipId,
) -> Result<u64, &'static str> {
    for tick in 2..=12000u64 {
        obs.seq = tick;
        if let Some(ent) = world.world_arena_mut().entities_mut().get_mut(eid) {
            ent.brain.idle_sec = 3.0;
            if let crate::world::LocomotionState::Perching(m) = &mut ent.loco
                && m.flight.is_none()
                && m.stroll_target_x.is_none()
            {
                m.idle_timer = m.idle_timer.max(1.5);
            }
        }
        let _ = step_world(world, tick, FixedTick::HZ_60, obs, prefs, scene);
        if world
            .world_arena()
            .entities()
            .get(eid)
            .is_some_and(|e| e.anim.clip == stare_cid)
        {
            return Ok(tick);
        }
    }
    Err("expected owl to enter autonomous stare")
}

#[test]
fn percher_plays_in_place_clip_autonomously_and_aborts_on_takeoff() -> Result<(), &'static str> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs")
        .join("owls");
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty());
    let reg = std::sync::Arc::new(reg);
    let (stare_cid, _) = reg
        .clip_by_name("owls.stare")
        .ok_or("owls.stare clip must exist")?;
    let mon = percher_motion(1, 0, 1280, 720);
    let mut world = SimulationWorld::new(33);
    world.set_content_registry(reg);
    world.set_wall_clock(14, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.enabled_creatures = vec!["owls.snowy-owl".to_string()];
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = false;
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(200, 260, 760, 560));
    let w2 = make_window(2, DesktopRectPx::new(820, 380, 1220, 620));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1, w2],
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
                }
                id
            })
        })
        .ok_or("expected a spawned perched snowy owl")?;
    let stare_tick =
        wait_until_autonomous_stare(&mut world, &mut obs, &prefs, &scene, eid, stare_cid)?;
    let after = world
        .world_arena()
        .entities()
        .get(eid)
        .ok_or("missing entity")?;
    assert_eq!(after.anim.clip, stare_cid);
    assert!(matches!(
        after.brain.active.map(|a| a.phase),
        Some(crate::world::EventPhase::Perform)
    ));

    obs.windows_front_to_back[0].is_minimized = true;
    for tick in (stare_tick + 1)..=(stare_tick + 4) {
        obs.seq = tick;
        let _ = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    let flying = world
        .world_arena()
        .entities()
        .get(eid)
        .ok_or("missing entity")?;
    assert_ne!(flying.anim.clip, stare_cid);
    Ok(())
}

fn assert_owl_stare_configs(
    owl_reg: &ContentRegistry,
    ht_reg: &ContentRegistry,
) -> Result<(), String> {
    for (reg, eid) in [
        (owl_reg, "owls.snowy-owl"),
        (owl_reg, "owls.long-eared-owl"),
        (owl_reg, "owls.forest-owl"),
        (ht_reg, "tale.mist-owl"),
    ] {
        let def = reg
            .get_entity(eid)
            .ok_or_else(|| format!("missing {eid}"))?;
        let stare = def
            .behaviors
            .iter()
            .find(|b| b.id == "stare-at-monitor")
            .ok_or_else(|| format!("{eid}: missing stare-at-monitor"))?;
        assert!(
            stare.cooldown_sec >= 45.0,
            "{eid}: stare cooldown {} < 45s",
            stare.cooldown_sec
        );
        assert!(
            !format!("{:?}", stare.when).contains("CursorWithin"),
            "{eid}: stare-at-monitor must be decoupled from CursorWithin"
        );
        if let crate::world::BehaviorAction::PlayClipInPlace { clip } = &stare.action {
            let (_, c) = reg.clip_by_name(clip).ok_or("missing stare clip")?;
            assert!(
                (2.5..=3.5).contains(&c.duration_sec),
                "{eid}: stare duration {} not in 2.5..=3.5s",
                c.duration_sec
            );
        }
    }
    Ok(())
}

fn count_held_stare_ticks(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    eid: crate::world::EntityInstanceId,
    stare_cid: crate::world::ClipId,
    start_tick: u64,
) -> u32 {
    let mut stare_ticks = 1u32;
    for tick in (start_tick + 1)..=(start_tick + 250) {
        obs.seq = tick;
        obs.cursor = Some(crate::geometry::CursorSample {
            pos: crate::geometry::DesktopPointPx { x: 980, y: 320 },
            observed_ms: tick * 16,
        });
        let _ = step_world(world, tick, FixedTick::HZ_60, obs, prefs, scene);
        let is_staring = world
            .world_arena()
            .entities()
            .get(eid)
            .is_some_and(|e| e.anim.clip == stare_cid);
        if is_staring {
            stare_ticks += 1;
        } else {
            break;
        }
    }
    stare_ticks
}

fn first_perched_owl_on_window_one(
    world: &mut SimulationWorld,
) -> Result<crate::world::EntityInstanceId, String> {
    world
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
        .ok_or_else(|| "expected snowy owl".into())
}

#[test]
fn owl_stare_is_rare_and_holds_full_three_seconds_despite_cursor_hovering_other_ledge()
-> Result<(), String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs");
    let (owl_reg, w1_err) = ContentRegistry::load_with_dir(&root.join("owls"));
    assert!(w1_err.is_empty());
    let (ht_reg, w2_err) = ContentRegistry::load_with_dir(&root.join("hedgehog-tale"));
    assert!(w2_err.is_empty());
    assert_owl_stare_configs(&owl_reg, &ht_reg)?;

    let reg = std::sync::Arc::new(owl_reg);
    let Some((stare_cid, _)) = reg.clip_by_name("owls.stare") else {
        return Err("missing owls.stare".into());
    };
    let mut world = SimulationWorld::new(88);
    world.set_content_registry(reg);
    world.set_wall_clock(14, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.enabled_creatures = vec!["owls.snowy-owl".into()];
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(160, 260, 720, 560));
    let w2 = make_window(2, DesktopRectPx::new(780, 320, 1200, 620));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: vec![w1, w2],
        cursor: None,
    };
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let eid = first_perched_owl_on_window_one(&mut world)?;
    let start_tick =
        wait_until_autonomous_stare(&mut world, &mut obs, &prefs, &scene, eid, stare_cid)
            .map_err(str::to_string)?;
    let stare_ticks = count_held_stare_ticks(
        &mut world, &mut obs, &prefs, &scene, eid, stare_cid, start_tick,
    );
    assert!(
        stare_ticks >= 165,
        "stare aborted too early: held only {stare_ticks} ticks (~{:.2}s)",
        f32::from(u16::try_from(stare_ticks).unwrap_or(0)) / 60.0
    );
    let finished = world
        .world_arena()
        .entities()
        .get(eid)
        .ok_or("missing owl")?;
    assert_ne!(finished.anim.clip, stare_cid);
    Ok(())
}

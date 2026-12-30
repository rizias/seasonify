use super::*;

#[test]
fn saturated_first_monitor_does_not_change_second_monitor_emitter_rng() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = serde_json::json!([{"id":"test.dot","shape":{"kind":"dot"}}]);
    pack["entities"][2]["emitters"] = serde_json::json!([{"particle":"test.dot","burst":24}]);
    let reg = registry_for(&pack.to_string(), false)?;
    let left = test_mon(1, 0, 1920, 1080);
    let right = test_mon(2, 1920, 1920, 1080);
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let cover = CoverField::default();
    let sample = |emitters| -> Result<_, String> {
        let mut world = WorldArena::with_seed(42);
        let mut monitors = Vec::new();
        if emitters > 0 {
            monitors.push(&left);
            for _ in 0..emitters {
                add(&mut world, &reg, "test.pulse", 1, 90.0)?;
            }
        }
        monitors.push(&right);
        let id = add(&mut world, &reg, "test.pulse", 2, 100.0)?;
        let ctx = context(&reg, &scene, &monitors, &climate);
        let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
        world.side_effects.particles.begin_frame(&monitors);
        particle_system(
            &sys,
            &mut world.entities,
            &world.spatial_grid,
            &world.topology,
            &mut world.side_effects,
        );
        let particles = world.side_effects.particles.emitted_particles;
        assert_eq!(
            particles.iter().filter(|(mid, _)| *mid == left.id).count(),
            if emitters > 0 { 1200 } else { 0 }
        );
        let right_particles: Vec<_> = particles
            .into_iter()
            .filter(|(mid, _)| *mid == right.id)
            .collect();
        assert_eq!(right_particles.len(), 24);
        Ok((
            world.entities.get(id).ok_or("lost emitter")?.rng.state(),
            right_particles,
        ))
    };
    let baseline = sample(0)?;
    assert_eq!(baseline, sample(50)?);
    assert_eq!(baseline, sample(51)?);
    Ok(())
}

#[test]
fn saturated_left_emitters_leave_the_right_frame_pixel_identical() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = serde_json::json!([{"id":"test.dot","shape":{"kind":"dot"},
        "colors":["#eab153","#fbead9"],"sizeDip":[2,4]}]);
    pack["entities"][2]["emitters"] = serde_json::json!([{"particle":"test.dot","burst":24}]);
    let reg = std::sync::Arc::new(registry_for(&pack.to_string(), false)?);
    let obs = crate::DesktopObservation {
        monitors: vec![test_mon(1, 0, 320, 200), test_mon(2, 320, 320, 200)],
        ..Default::default()
    };
    let mut scene = make_summer_scene();
    scene.precipitation = PrecipitationMode::Off;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    let input = crate::SimInput {
        observation: &obs,
        preferences: &crate::AppPreferences::default(),
        active_scene: &scene,
    };
    let sample = |left| -> Result<_, String> {
        let mut world = crate::SimulationWorld::new(42);
        world.set_content_registry(reg.clone());
        for mid in std::iter::repeat_n(1, left).chain([2]) {
            let arena = world.world_arena_mut();
            let id = add(arena, &reg, "test.pulse", mid, 120.0)?;
            arena.entities.get_mut(id).ok_or("lost emitter")?.kin.pos[1] = 100.0;
        }
        let frames = world.step(
            crate::FixedTick {
                tick_index: 1,
                dt_sec: crate::FixedTick::HZ_60,
            },
            &input,
        );
        let count = |frame: &MonitorFrame| {
            frame
                .particles
                .iter()
                .filter(|p| p.appearance.id == "test.dot")
                .count()
        };
        assert_eq!(count(&frames[0]), left * 24);
        assert_eq!(count(&frames[1]), 24);
        let mut surface = SoftwareSurface::new(320, 200);
        let _ = WinterScenePainter::new().draw(&frames[1], &mut surface);
        assert!(surface.non_transparent_count(110, 84, 130, 100) > 0);
        Ok((frames[1].particles.clone(), surface.pixels_bgra().to_vec()))
    };
    let (quiet, quiet_pixels) = sample(0)?;
    let (busy, busy_pixels) = sample(50)?;
    assert_eq!(quiet, busy);
    assert!(quiet_pixels == busy_pixels);
    Ok(())
}

#[test]
fn pickup_and_delivery_cannot_both_claim_one_part() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    for pickup_first in [true, false] {
        let mut world = WorldArena::new();
        let host = add(&mut world, &reg, "prop.snowman", 1, 90.0)?;
        let carrier = add(&mut world, &reg, "test.consumer", 1, 10.0)?;
        let part = add(&mut world, &reg, "test.food", 1, 50.0)?;
        let pickup = WorldCommand::PickUp {
            carrier,
            target: part,
            socket: 0,
        };
        let deliver = WorldCommand::DeliverPart {
            source: Some(carrier),
            host,
            part_entity: part,
            part_index: 0,
        };
        let batch = if pickup_first {
            [pickup, deliver]
        } else {
            [deliver, pickup]
        };
        for cmd in batch {
            assert!(world.commands.push(carrier.slot, cmd));
        }
        apply(&mut world, &sys);
        let prop = world.entities.get(part).ok_or("lost part")?;
        let actor = world.entities.get(carrier).ok_or("lost carrier")?;
        let assembly = &world.entities.get(host).ok_or("lost host")?.assembly;
        assert_eq!(actor.carry, pickup_first.then_some(part));
        assert_eq!(prop.assembly.parent, (!pickup_first).then_some(host));
        assert_eq!(assembly.filled.contains(0), !pickup_first);
        let owner = if pickup_first { carrier } else { host };
        assert_eq!(
            prop.anchor,
            Anchor::Socket {
                host: owner,
                socket: 0
            }
        );
        assert!(actor.brain.last_command_failed);
        if !pickup_first {
            world.entities.get_mut(part).ok_or("lost part")?.anchor = Anchor::Free;
            world.commands.push(carrier.slot, pickup);
            apply(&mut world, &sys);
            assert!(
                world
                    .entities
                    .get(carrier)
                    .ok_or("lost carrier")?
                    .carry
                    .is_none()
            );
        }
    }
    Ok(())
}

#[test]
fn gated_spawn_child_cannot_evict_before_toggle_is_enabled() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["toggles"] = serde_json::json!([{
        "id":"test.child", "names": {"en": "test", "ru": "test"}, "legacyLayerField":"floraGrowth"
    }]);
    pack["entities"][0]["gate"] = serde_json::json!("test.child");
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    let climate = summer_climate(false);
    let cover = CoverField::default();
    let mut world = WorldArena::new();
    world.set_entity_capacity(16);
    let parent = add(&mut world, &reg, "test.pulse", 1, 100.0)?;
    let victim = add(&mut world, &reg, "test.food", 1, 120.0)?;
    world
        .entities
        .get_mut(victim)
        .ok_or("missing victim")?
        .flags
        .insert(EntityFlags::EVICTABLE);
    while !world.entities.is_full() {
        add(&mut world, &reg, "test.pulse", 1, 110.0)?;
    }
    let child = reg.def_id_for("test.consumer").ok_or("missing child")?;
    for enabled in [false, true] {
        scene.layers.flora_growth = enabled;
        world.topology.sync_toggle_gates(&reg, &scene);
        let ctx = context(&reg, &scene, &monitors, &climate);
        let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
        world.commands.push(
            parent.slot,
            WorldCommand::SpawnChild {
                source: Some(parent),
                blueprint_slot: None,
                def: child,
                monitor: mon.id,
                pos: [105.0, 1030.0],
                vel: [0.0; 2],
            },
        );
        apply(&mut world, &sys);
        assert!(world.entities.is_full());
        assert_eq!(world.entities.get(victim).is_some(), !enabled);
        assert_eq!(world.entities.iter().any(|(_, e)| e.def == child), enabled);
    }
    Ok(())
}

pub(crate) fn socket_registry(priority: u8) -> Result<ContentRegistry, String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["entities"][1]["sockets"] = serde_json::json!([{"id":"pin","kind":"perch"}]);
    pack["entities"][0]["behaviors"][0]["priority"] = priority.into();
    pack["entities"][0]["behaviors"][0]["onComplete"] = serde_json::json!([]);
    pack["entities"][0]["behaviors"][0]["action"] = serde_json::json!({
        "kind":"useSocket", "targetTag":"test:food", "socketKind":"perch",
        "maxTravelSec":1, "dwellSec":0.1, "performClip":"builtin.meadow-frog.rest"
    });
    registry_for(&pack.to_string(), false)
}

#[test]
fn saturated_command_queue_still_releases_docked_guest() -> Result<(), String> {
    let reg = socket_registry(120)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let mut sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    world.set_entity_capacity(16);
    let host = add(&mut world, &reg, "test.food", 1, 100.0)?;
    let guest = add(&mut world, &reg, "test.consumer", 1, 101.0)?;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    assert_eq!(
        world
            .entities
            .get(host)
            .ok_or("lost host")?
            .assembly
            .socket_occupancy[0],
        1
    );
    for _ in 0..4 {
        sys.tick_index += 1;
        world.commands.begin_tick();
        for _ in 0..=(world.commands.max_commands() * 3) {
            world.commands.push_for(
                mon.id,
                WorldCommand::Startle {
                    source: None,
                    target: host,
                },
            );
        }
        assert!(world.commands.dropped_overflow_count() > 0);
        think(&mut world, &sys);
        apply(&mut world, &sys);
    }
    let released = world.entities.get(guest).ok_or("lost guest")?;
    assert_eq!(released.anchor, Anchor::Free);
    assert!(!released.kin.grounded);
    assert_eq!(
        world
            .entities
            .get(host)
            .ok_or("lost host")?
            .assembly
            .socket_occupancy[0],
        0
    );
    Ok(())
}

#[test]
fn startle_during_dwell_frees_the_only_socket_for_another_guest() -> Result<(), String> {
    let reg = socket_registry(40)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let host = add(&mut world, &reg, "test.food", 1, 100.0)?;
    let first = add(&mut world, &reg, "test.consumer", 1, 101.0)?;
    let occupancy = |world: &WorldArena| {
        world
            .entities
            .get(host)
            .map(|h| h.assembly.socket_occupancy[0])
    };
    think(&mut world, &sys);
    apply(&mut world, &sys);
    let guest = world.entities.get(first).ok_or("lost first guest")?;
    assert_eq!(occupancy(&world), Some(1));
    assert_eq!(guest.anchor, Anchor::Socket { host, socket: 0 });
    assert_eq!(
        guest.brain.active.map(|event| event.phase),
        Some(crate::world::entity::EventPhase::Perform)
    );
    world.commands.push(
        host.slot,
        WorldCommand::Startle {
            source: Some(host),
            target: first,
        },
    );
    apply(&mut world, &sys);
    let guest = world.entities.get(first).ok_or("lost startled guest")?;
    assert!(guest.brain.active.is_none());
    assert_eq!(guest.anchor, Anchor::Free);
    assert!(!guest.kin.grounded);
    assert_eq!(occupancy(&world), Some(0));
    world
        .entities
        .get_mut(first)
        .ok_or("lost first guest")?
        .kin
        .pos[0] = 300.0;
    let second = add(&mut world, &reg, "test.consumer", 1, 102.0)?;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    assert_eq!(occupancy(&world), Some(1));
    assert_eq!(
        world
            .entities
            .get(second)
            .ok_or("lost second guest")?
            .anchor,
        Anchor::Socket { host, socket: 0 }
    );
    Ok(())
}

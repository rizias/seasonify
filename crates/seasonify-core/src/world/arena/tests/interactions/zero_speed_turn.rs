use super::*;

#[test]
fn zero_speed_turn_rate_and_gravity_are_respected_by_locomotion() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    for (index, speed) in [(0usize, 0), (1, 8)] {
        pack["entities"][index]["locomotion"] = serde_json::json!({
            "kind":"freeFlyer", "maxSpeedDipS":speed, "turnRateDegS":0,
            "altitudeBandDip":[20,140], "altitudeFrom":"screenTop"
        });
    }
    pack["entities"][2]["locomotion"] = serde_json::json!({"kind":"ballistic", "gravityDipS2":0});
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let still = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let straight = add(&mut world, &reg, "test.food", 1, 200.0)?;
    let floating = add(&mut world, &reg, "test.pulse", 1, 300.0)?;
    for (_, ent) in world.entities.iter_mut() {
        ent.kin.pos[1] = 22.0;
        ent.kin.grounded = false;
        ent.genome = crate::world::Genome::UNIT;
    }
    world
        .entities
        .get_mut(straight)
        .ok_or("missing flyer")?
        .loco = LocomotionState::FreeFlying {
        heading_rad: 0.0,
        wander_t: 1.0,
    };
    locomotion_system(
        &sys,
        &mut world.entities,
        &world.spatial_grid,
        &world.topology,
        &mut world.commands,
        &mut world.side_effects,
    );
    assert_eq!(
        world.entities.get(still).ok_or("lost flyer")?.kin.pos,
        [100.0, 22.0]
    );
    assert_eq!(
        world.entities.get(straight).ok_or("lost flyer")?.kin.vel,
        [8.0, 0.0]
    );
    let body = world.entities.get(floating).ok_or("lost ballistic")?;
    assert_eq!(body.kin.vel[1], 0.0);
    assert_eq!(body.kin.pos[1], 22.0);
    Ok(())
}

#[test]
fn two_completed_consumers_only_loser_emits_on_fail_next_tick() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let mut sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let winner = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let loser = add(&mut world, &reg, "test.consumer", 1, 104.0)?;
    let food = add(&mut world, &reg, "test.food", 1, 102.0)?;
    think(&mut world, &sys);
    assert_eq!(world.commands.len(), 2);
    for id in [winner, loser] {
        assert!(
            world
                .entities
                .get(id)
                .is_some_and(|e| e.brain.active.is_none())
        );
    }
    apply(&mut world, &sys);
    assert!(world.entities.get(food).is_none());
    assert!(world.side_effects.visual_waves.is_empty());
    sys.tick_index += 1;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    assert_eq!(world.side_effects.visual_waves.len(), 1);
    let wave = world.side_effects.visual_waves[0];
    assert_eq!(wave.rings, 2);
    assert_eq!(wave.pos, [104.0, 1018.0]);
    assert!(
        !world
            .entities
            .get(loser)
            .ok_or("missing loser")?
            .brain
            .last_command_failed
    );
    world.side_effects.begin_tick(&monitors);
    sys.tick_index += 1;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    assert!(world.side_effects.visual_waves.is_empty());
    Ok(())
}

#[test]
fn set_stage_applies_entry_tags_effects_and_despawn() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let source = add(&mut world, &reg, "test.food", 1, 200.0)?;
    world
        .commands
        .push(source.slot, WorldCommand::SetStage { source, stage: 1 });
    apply(&mut world, &sys);
    let ent = world.entities.get(source).ok_or("missing entity")?;
    assert_eq!(ent.life.stage, 1);
    assert!(
        ent.tags
            .contains_tag(reg.tags().lookup(" TEST:EMPTY ").ok_or("missing tag")?)
    );
    assert!(
        !ent.tags
            .contains_tag(reg.tags().lookup("test:food").ok_or("missing food tag")?)
    );
    assert_eq!(world.side_effects.visual_waves[0].rings, 3);
    world
        .commands
        .push(source.slot, WorldCommand::SetStage { source, stage: 2 });
    apply(&mut world, &sys);
    assert!(world.entities.get(source).is_none());
    assert_eq!(world.side_effects.visual_waves[1].rings, 1);
    Ok(())
}

#[test]
fn explicit_startle_takes_off_but_decorative_waves_leave_perchers_alone() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    place_perched_guest(&mut world, &reg, &mon)?;
    let bird = world.entities.iter().next().ok_or("no percher")?.0;
    let pulse = add(&mut world, &reg, "test.pulse", 1, 770.0)?;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    assert_eq!(world.side_effects.visual_waves.len(), 1);
    let flying = |w: &WorldArena| {
        w.entities
            .get(bird)
            .is_some_and(|e| matches!(e.loco, LocomotionState::Perching(m) if m.flight.is_some()))
    };
    assert!(!flying(&world));
    world.commands.push(
        pulse.slot,
        WorldCommand::Startle {
            source: Some(pulse),
            target: bird,
        },
    );
    apply(&mut world, &sys);
    assert!(flying(&world));
    let food = add(&mut world, &reg, "test.food", 1, 780.0)?;
    let percher = world.entities.get_mut(bird).ok_or("missing percher")?;
    let consumer = reg.compiled_for("test.consumer").ok_or("no consumer")?;
    percher.def = consumer.def_id;
    percher.brain = crate::world::entity::BrainState::default();
    think(&mut world, &sys);
    apply(&mut world, &sys);
    assert!(
        world.entities.get(food).is_some(),
        "takeoff must prevent an in-flight peck"
    );
    assert_eq!(
        world.side_effects.visual_waves.last().map(|w| w.pos[0]),
        Some(780.0)
    );
    Ok(())
}

#[test]
fn grid_only_handle_cannot_be_a_live_target() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let source = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let target = EntityInstanceId {
        slot: crate::world::MAX_ARENA_CAPACITY as u32,
        generation: 1,
    };
    let tag = reg.tags().lookup("Test:Food").ok_or("no tag")?;
    world
        .spatial_grid
        .insert(target, mon.id, 105.0, 1030.0, u32::from(tag.0), 1.0);
    world
        .entities
        .get_mut(source)
        .ok_or("missing source")?
        .brain
        .active = Some(crate::world::ActiveEvent {
        rule: 0,
        phase: crate::world::EventPhase::Approach,
        elapsed: 0.1,
        target: Some(target),
        socket: None,
        intent: crate::world::MotionIntent::None,
    });
    brain_system(
        &sys,
        &mut world.entities,
        &world.spatial_grid,
        &world.topology,
        &mut world.commands,
        &mut world.side_effects,
    );
    world.commands.push(
        source.slot,
        WorldCommand::Startle {
            source: Some(source),
            target,
        },
    );
    apply(&mut world, &sys);
    assert_eq!(world.side_effects.visual_waves.len(), 1);
    assert!(
        world
            .entities
            .get(source)
            .ok_or("missing source")?
            .brain
            .last_command_failed
    );
    Ok(())
}

#[test]
fn two_hosts_cannot_take_the_same_loose_part() -> Result<(), String> {
    let reg = ContentRegistry::with_built_ins();
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let first = add(&mut world, &reg, "prop.snowman", 1, 10.0)?;
    let second = add(&mut world, &reg, "prop.snowman", 1, 90.0)?;
    let part_entity = add(&mut world, &reg, "prop.falling-branch", 1, 50.0)?;
    for host in [second, first] {
        world.commands.push(
            host.slot,
            WorldCommand::DeliverPart {
                source: Some(host),
                host,
                part_entity,
                part_index: 0,
            },
        );
    }
    apply(&mut world, &sys);
    assert_eq!(
        world
            .entities
            .get(part_entity)
            .ok_or("missing part")?
            .assembly
            .parent,
        Some(first)
    );
    assert!(
        world
            .entities
            .get(first)
            .ok_or("winner")?
            .assembly
            .filled
            .contains(0)
    );
    let loser = world.entities.get(second).ok_or("loser")?;
    assert!(loser.assembly.filled.is_empty());
    assert!(loser.brain.last_command_failed);
    Ok(())
}

#[test]
fn reversing_pack_order_and_churning_other_monitor_preserve_local_streams() -> Result<(), String> {
    let standard = registry(false)?;
    let reversed = registry(true)?;
    let sample = |seed, reverse| -> Result<_, String> {
        let reg = if reverse { &reversed } else { &standard };
        let mut world = WorldArena::with_seed(seed);
        let mut samples = Vec::new();
        for n in 0..4 {
            if reverse {
                let other = add(&mut world, reg, "test.consumer", 2, 30.0)?;
                add(&mut world, reg, "test.food", 2, 0.0)?;
                world.entities.remove(other);
            }
            let id = add(&mut world, reg, "test.consumer", 1, 50.0)?;
            let ent = world.entities.get_mut(id).ok_or("no actor")?;
            samples.push((
                ent.genome,
                ent.kin.facing_right,
                ent.brain.think_phase,
                ent.rng.next_u64(),
            ));
            if n == 1 {
                world.entities.remove(id);
            }
        }
        Ok(samples)
    };
    for seed in [1, 42, 9001] {
        let solo = sample(seed, false)?;
        assert_ne!(solo[0], solo[1]);
        assert_eq!(solo, sample(seed, true)?);
    }
    assert_ne!(sample(1, false)?, sample(42, false)?);
    Ok(())
}

#[test]
fn shrink_prefers_evictable_then_true_newest_even_in_reused_low_slot() -> Result<(), String> {
    let reg = ContentRegistry::with_built_ins();
    for evictable in [false, true] {
        let mut world = WorldArena::new();
        let old = add(&mut world, &reg, "flora.berry-bush", 1, 0.0)?;
        for n in 1..=16 {
            let id = add(&mut world, &reg, "flora.berry-bush", 1, n as f32)?;
            if evictable && n == 4 {
                world
                    .entities
                    .get_mut(id)
                    .ok_or("missing victim")?
                    .flags
                    .insert(EntityFlags::EVICTABLE);
            }
        }
        world.entities.remove(old);
        let fresh = add(&mut world, &reg, "flora.berry-bush", 1, 17.0)?;
        assert_eq!(fresh.slot, old.slot);
        world.set_entity_capacity(16);
        let has = |x| world.entities.iter().any(|(_, ent)| ent.kin.pos[0] == x);
        assert!(has(16.0));
        assert_eq!(has(4.0), !evictable);
        assert_eq!(has(17.0), evictable);
    }
    Ok(())
}

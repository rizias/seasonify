use super::*;

#[test]
fn dropped_ballistic_part_survives_reconciliation_and_falls() -> Result<(), String> {
    use crate::world::entity::ConstructionMotion as Motion;
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    scene.layers.snowman_builder = true;
    scene
        .category_selections
        .insert(EntityCategory::Part, CategorySelection::Auto);
    let climate = summer_climate(false);
    let cover = CoverField::default();
    let fragile = Motion::Loose { fragile: true };
    let loose = Motion::Loose { fragile: false };
    for (motion, carried, released) in [
        (fragile, fragile, fragile),
        (Motion::Swept, loose, loose),
        (Motion::None, Motion::None, loose),
    ] {
        let mut ctx = context(&reg, &scene, &monitors, &climate);
        ctx.dt_sec = crate::FixedTick::HZ_60;
        let sys = build_sys_tick_ctx(&ctx, ctx.dt_sec, 42, &cover);
        let mut world = WorldArena::new();
        let carrier = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
        let twig = add(&mut world, &reg, "prop.falling-branch", 1, 100.0)?;
        let part = world.entities.get_mut(twig).ok_or("missing twig")?;
        part.kin.pos[1] = 300.0;
        part.assembly.motion = motion;
        world.commands.push(
            carrier.slot,
            WorldCommand::PickUp {
                carrier,
                target: twig,
                socket: 0,
            },
        );
        apply(&mut world, &sys);
        let held = world.entities.get(twig).ok_or("lost carried twig")?;
        assert_eq!(held.carried_by, Some((carrier, 0)));
        let carried_motion = held.assembly.motion;
        world.commands.push(
            carrier.slot,
            WorldCommand::Drop {
                carrier,
                release_vel: [0.0; 2],
            },
        );
        apply(&mut world, &sys);
        let dropped = world.entities.get(twig).ok_or("lost dropped twig")?;
        assert_eq!(dropped.anchor, Anchor::Free);
        assert!(dropped.carried_by.is_none());
        let mut y = dropped.kin.pos[1];
        let mut vy = 0.0;
        for tick in 1..=4 {
            ctx.tick_index = tick;
            world.step_with_context(&ctx);
            let part = world.entities.get(twig).ok_or("dropped twig despawned")?;
            assert!(part.kin.pos[1] > y && part.kin.vel[1] > vy);
            y = part.kin.pos[1];
            vy = part.kin.vel[1];
        }
        assert_eq!(carried_motion, carried);
        assert_eq!(
            world.entities.get(twig).ok_or("lost twig")?.assembly.motion,
            released
        );
    }
    Ok(())
}

#[test]
fn cleaner_sweeps_unclaimed_debris_but_carried_part_stays_with_carrier() -> Result<(), String> {
    use crate::world::entity::ConstructionMotion;
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let mut sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let host = add(&mut world, &reg, "prop.snowman", 1, 102.0)?;
    let carrier = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let part = add(&mut world, &reg, "prop.snowball-large", 1, 100.0)?;
    let control = add(&mut world, &reg, "prop.snowball-large", 1, 100.0)?;
    let cleaner = add(&mut world, &reg, "vehicle.retro-tram", 1, 60.0)?;
    let loose = ConstructionMotion::Loose { fragile: false };
    for id in [part, control] {
        let piece = world.entities.get_mut(id).ok_or("missing piece")?;
        piece.assembly.motion = loose;
        piece.loco = LocomotionState::RESTING;
    }
    world.commands.push(
        carrier.slot,
        WorldCommand::PickUp {
            carrier,
            target: part,
            socket: 0,
        },
    );
    apply(&mut world, &sys);
    for x in [60.0, 100.0, 140.0] {
        sys.tick_index += 1;
        world.commands.begin_tick();
        world
            .entities
            .get_mut(cleaner)
            .ok_or("lost cleaner")?
            .kin
            .pos[0] = x;
        crate::world::systems::assembly_system::step(
            &sys,
            &mut world.entities,
            &world.topology,
            &mut world.commands,
            &mut world.side_effects,
        );
        world.commands.push(
            host.slot,
            WorldCommand::DeliverPart {
                source: Some(host),
                host,
                part_entity: part,
                part_index: 0,
            },
        );
        apply(&mut world, &sys);
        assert_carried_part_held(&world, carrier, host, part, loose)?;
    }
    assert_eq!(
        world
            .entities
            .get(control)
            .ok_or("lost control")?
            .assembly
            .motion,
        ConstructionMotion::Swept
    );
    Ok(())
}

fn assert_carried_part_held(
    world: &WorldArena,
    carrier: EntityInstanceId,
    host: EntityInstanceId,
    part: EntityInstanceId,
    loose: crate::world::entity::ConstructionMotion,
) -> Result<(), String> {
    let piece = world.entities.get(part).ok_or("lost part")?;
    assert_eq!(piece.assembly.motion, loose);
    assert_eq!(
        piece.anchor,
        Anchor::Socket {
            host: carrier,
            socket: 0
        }
    );
    assert!(piece.assembly.parent.is_none());
    assert_eq!(
        world.entities.get(carrier).ok_or("lost carrier")?.carry,
        Some(part)
    );
    assert!(
        world
            .entities
            .get(host)
            .ok_or("lost host")?
            .assembly
            .filled
            .is_empty()
    );
    Ok(())
}

#[test]
fn disabled_roll_part_consumes_no_cover_until_enabled() -> Result<(), String> {
    use crate::geometry::{SurfaceKey, VisibleSupport};
    let pack = serde_json::json!({
        "schemaVersion": 3, "packId": "test.roll", "version":"1", "names": {"en": "test", "ru": "test"},
        "toggles":[{"id":"test.child", "names": {"en": "test", "ru": "test"}, "legacyLayerField":"floraGrowth"}],
        "blueprints":[{"id":"test.stack", "parts":[
            {"id":"base","acceptsTags":["test:base"],"acquire":"roll","required":true}
        ]}],
        "entities":[
            {"id":"test.host","category":"structure","names": {"en": "host", "ru": "host"},
             "blueprint":"test.stack","spawn":{"count":0,"explicitOnly":true,
                "enter":{"kind":"fromCover","medium":"builtin.snow","minDepthDip":1}},
             "locomotion":{"kind":"staticAnchored"},
             "visual":{"kind":"proceduralRig","rigId":"builtin.stacked-figure"}},
            {"id":"test.part","category":"part","names": {"en": "part", "ru": "part"},
             "gate":"test.child","tags":["test:base"], "spawn":{"count":0,"explicitOnly":true},
             "locomotion":{"kind":"ballistic","gravityDipS2":100},
             "visual":{"kind":"proceduralRig","rigId":"builtin.rolling-large"}}
        ]
    });
    let reg = registry_for(&pack.to_string(), false)?;
    let host = reg.def_id_for("test.host").ok_or("missing host")?;
    let part = reg.def_id_for("test.part").ok_or("missing part")?;
    let medium = reg.medium_id_for("builtin.snow").ok_or("missing medium")?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let windows = [make_test_window(
        1,
        DesktopRectPx::new(0, 200, 600, 500),
        false,
    )];
    let id = windows[0].id;
    let surface = SurfaceKey::Window { id };
    let ledges = [VisibleSupport {
        surface,
        monitor: mon.id,
        x_start: 0,
        x_end: 600,
        baseline_y: 200,
    }];
    let mut scene = make_summer_scene();
    scene.layers.snowman_builder = false;
    let climate = summer_climate(false);
    let mut world = WorldArena::new();
    world.cover.seed(
        (mon.id, surface, medium),
        WorldPointPx { x: 0.0, y: 200.0 },
        600.0,
        6.0,
    );
    let total = |world: &WorldArena| {
        world
            .cover
            .heights(&mon, SurfaceRef::WindowTop(id), medium, [0.0, 600.0])
            .iter()
            .sum::<f32>()
    };
    let initial = total(&world);
    assert!(initial > 0.0);
    for tick in 1..=5 {
        let enabled = tick == 5;
        scene.layers.flora_growth = enabled;
        let mut ctx = context(&reg, &scene, &monitors, &climate);
        ctx.tick_index = tick;
        ctx.windows = &windows;
        ctx.visible_ledges = &ledges;
        world.step_with_context(&ctx);
        assert!(world.entities.iter().any(|(_, e)| e.def == host));
        assert_eq!(world.entities.iter().any(|(_, e)| e.def == part), enabled);
        let consumed = initial - total(&world);
        if enabled {
            assert!(consumed > 0.0);
        } else {
            assert_eq!(consumed, 0.0);
        }
    }
    Ok(())
}

#[test]
fn recursive_stage_entries_cannot_reenter_the_active_batch() -> Result<(), String> {
    let mut reg = registry(false)?;
    let def = reg.def_id_for("test.food").ok_or("missing food")?;
    let life = reg.entities[usize::from(def.0)]
        .lifecycle
        .as_mut()
        .ok_or("missing lifecycle")?;
    for stage in &mut life.stages[..2] {
        for name in ["spent", "fresh"] {
            stage
                .on_enter
                .push(crate::world::BehaviorEffect::SetStage { stage: name.into() });
        }
    }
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
    assert_eq!(world.entities.get(source).ok_or("lost food")?.life.stage, 1);
    assert_eq!(world.side_effects.visual_waves.len(), 1);
    assert_eq!(world.commands.deferred_count(), 2);
    assert_eq!(world.commands.dropped_overflow_count(), 0);
    world.commands.begin_tick();
    apply(&mut world, &sys);
    assert_eq!(world.entities.get(source).ok_or("lost food")?.life.stage, 0);
    assert_eq!(world.commands.deferred_count(), 2);
    Ok(())
}

#[test]
fn pending_terminal_stage_despawns_the_relocated_entity_on_the_next_tick() -> Result<(), String> {
    let reg = registry(false)?;
    let mut world = WorldArena::new();
    world.set_entity_capacity(32);
    let mut filler = Vec::new();
    for _ in 0..16 {
        filler.push(add(&mut world, &reg, "test.pulse", 1, 100.0)?);
    }
    let source = add(&mut world, &reg, "test.food", 1, 200.0)?;
    assert!(source.slot >= 16);
    world
        .commands
        .push(source.slot, WorldCommand::SetStage { source, stage: 2 });
    for id in filler {
        remove_entity_cleanly(&mut world.entities, id);
    }
    world.set_entity_capacity(16);
    let (relocated, ent) = world.entities.iter().next().ok_or("lost survivor")?;
    assert!(relocated.slot < 16);
    assert_eq!(Some(ent.def), reg.def_id_for("test.food"));
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    world.step_with_context(&context(&reg, &scene, &monitors, &climate));
    assert!(world.entities.get(relocated).is_none());
    assert!(
        world
            .side_effects
            .visual_waves
            .iter()
            .any(|e| e.rings == 1 && e.pos[0] == 200.0)
    );
    Ok(())
}

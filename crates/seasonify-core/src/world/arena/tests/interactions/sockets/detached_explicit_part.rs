use super::*;

#[test]
fn detached_explicit_part_falls_with_its_retained_child() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["blueprints"] = serde_json::json!([{"id":"test.frame", "parts":[
        {"id":"arm", "acceptsTags":["twig"], "fragile":false, "socket":{"offsetDip":[6,-12]}},
        {"id":"tip", "acceptsTags":["twig"], "parent":"arm", "socket":{"offsetDip":[16,-12]}}
    ]}]);
    pack["entities"][0]["behaviors"] = serde_json::json!([]);
    pack["entities"][2]["blueprint"] = "test.frame".into();
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    scene.creature_scale_pct = 100;
    scene.layers.snowman_builder = true;
    scene
        .category_selections
        .insert(EntityCategory::Part, CategorySelection::Auto);
    let climate = summer_climate(false);
    let mut ctx = context(&reg, &scene, &monitors, &climate);
    ctx.dt_sec = crate::FixedTick::HZ_60;
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, ctx.dt_sec, ctx.world_seed, &cover);
    let (mut world, host, part) = deliver_dropped_part(&ctx, "prop.falling-branch")?;
    let tip = add(&mut world, &reg, "prop.falling-branch", 1, 102.0)?;
    assert!(world.commands.push(
        host.slot,
        WorldCommand::DeliverPart {
            source: Some(host),
            host,
            part_entity: tip,
            part_index: 1,
        },
    ));
    apply(&mut world, &sys);
    world.step_with_context(&ctx);
    let delivered = world.entities.get(part).ok_or("lost part")?;
    assert_eq!(delivered.anchor, Anchor::Socket { host, socket: 0 });
    assert_eq!(delivered.assembly.motion, ConstructionMotion::None);
    assert_eq!(delivered.kin.pos, [226.0, 888.0]);
    assert_eq!(
        world.entities.get(tip).ok_or("lost tip")?.kin.pos,
        [236.0, 888.0]
    );

    assert!(world.commands.push(
        host.slot,
        WorldCommand::DetachPart {
            source: Some(host),
            host,
            part_index: Some(0),
            impulse: [0.0; 2],
            cascade: false,
        },
    ));
    apply(&mut world, &sys);
    let detached = world.entities.get(part).ok_or("lost detached part")?;
    assert_eq!(detached.anchor, Anchor::Free);
    assert_eq!(detached.assembly.parent, None);
    let motion = detached.assembly.motion;
    let mut y = detached.kin.pos[1];
    let mut vy = 0.0;
    for _ in 0..4 {
        ctx.tick_index += 1;
        world.step_with_context(&ctx);
        let arm = world.entities.get(part).ok_or("detached part despawned")?;
        assert!(arm.kin.pos[1] > y && arm.kin.vel[1] > vy);
        y = arm.kin.pos[1];
        vy = arm.kin.vel[1];
        let child = world.entities.get(tip).ok_or("retained child despawned")?;
        assert_eq!(child.assembly.parent, Some(part));
        assert_eq!(
            child.anchor,
            Anchor::Socket {
                host: part,
                socket: 1
            }
        );
        let (sin, cos) = arm.kin.rotation_rad.sin_cos();
        assert_eq!(child.kin.pos, [arm.kin.pos[0] + 10.0 * cos, y + 10.0 * sin]);
    }
    assert_eq!(motion, ConstructionMotion::Loose { fragile: false });
    Ok(())
}

fn cleaner_pack() -> Result<serde_json::Value, String> {
    let mut pack = carry_pack()?;
    let pickup = &mut pack["entities"][0]["behaviors"][0];
    pickup["when"] = serde_json::json!({"kind":"always"});
    pickup["action"]["targetTags"] = serde_json::json!(["twig"]);
    pack["entities"][2]["behaviors"][0]["action"] = serde_json::json!({
        "kind":"traverseAndClearMedium", "targetMedia":[], "sprayParticle":"builtin.dust-puff",
        "sweepDebrisTags":["debris:ground", "twig"]
    });
    pack["entities"][2]["behaviors"][0]["maxDurationSec"] = 10.into();
    Ok(pack)
}

#[test]
fn pickup_stops_a_same_tick_assembly_sweep_and_keeps_the_twig_on_its_socket() -> Result<(), String>
{
    let mut pack = cleaner_pack()?;
    pack["entities"][0]["locomotion"] = serde_json::json!({"kind":"staticAnchored"});
    pack["entities"][2]["tags"] = serde_json::json!(["hazard:ground"]);
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let mut ctx = context(&reg, &scene, &monitors, &climate);
    ctx.dt_sec = crate::FixedTick::HZ_60;
    let mut world = WorldArena::new();
    let host = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let twig = add(&mut world, &reg, "prop.falling-branch", 1, 101.0)?;
    let control = add(&mut world, &reg, "prop.falling-branch", 1, 130.0)?;
    add(&mut world, &reg, "test.pulse", 1, 120.0)?;
    for id in [twig, control] {
        let piece = world.entities.get_mut(id).ok_or("missing twig")?;
        piece.assembly.motion = ConstructionMotion::Loose { fragile: false };
        piece.loco = LocomotionState::RESTING;
        piece.life.stage_t = 6.1;
    }
    world.step_with_context(&ctx);
    assert_eq!(
        world
            .entities
            .get(control)
            .ok_or("lost control")?
            .assembly
            .motion,
        ConstructionMotion::Swept
    );
    let socket = Anchor::Socket { host, socket: 0 };
    assert_eq!(world.entities.get(twig).ok_or("lost twig")?.anchor, socket);
    for _ in 0..60 {
        ctx.tick_index += 1;
        world.entities.get_mut(host).ok_or("lost carrier")?.kin.pos[0] += 1.0;
        world.step_with_context(&ctx);
        let carrier = world.entities.get(host).ok_or("lost carrier")?;
        let piece = world.entities.get(twig).ok_or("swept carried twig")?;
        assert_eq!(carrier.carry, Some(twig));
        assert_eq!(piece.anchor, socket);
        assert_eq!(
            piece.assembly.motion,
            ConstructionMotion::Loose { fragile: false }
        );
        assert_eq!(piece.kin.pos, carrier.kin.pos);
        assert_eq!(piece.kin.vel, [0.0; 2]);
    }
    assert!(world.entities.get(control).is_none());
    let piece = world.entities.get_mut(twig).ok_or("lost twig")?;
    piece.assembly.motion = ConstructionMotion::Swept;
    piece.kin.pos[1] = 1200.0;
    ctx.tick_index += 1;
    world.step_with_context(&ctx);
    assert_eq!(
        world.entities.get(twig).ok_or("swept socket guest")?.anchor,
        socket
    );
    Ok(())
}

#[test]
fn carried_prop_cannot_leap_and_cleanup_survives_a_changed_anchor() -> Result<(), String> {
    let mut pack = carry_pack()?;
    pack["entities"][1]["behaviors"] = serde_json::json!([{
        "id":"jump", "priority":100, "cooldownSec":0.1, "maxDurationSec":0.1,
        "when":{"kind":"always"}, "action":{"kind":"leapToNearbyLedge"}
    }]);
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let windows = [make_test_window(
        1,
        DesktopRectPx::new(0, 200, 600, 500),
        false,
    )];
    let mut ctx = context(&reg, &scene, &monitors, &climate);
    ctx.windows = &windows;
    let cover = CoverField::default();
    let mut sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let host = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let cargo = add(&mut world, &reg, "test.food", 1, 101.0)?;
    let control = add(&mut world, &reg, "test.food", 1, 500.0)?;
    for tick in 1..=4 {
        sys.tick_index = tick;
        world.commands.begin_tick();
        think(&mut world, &sys);
        apply(&mut world, &sys);
        let carrier = world.entities.get(host).ok_or("lost carrier")?;
        assert_eq!(
            (carrier.carry, carrier.assembly.socket_occupancy[0]),
            (Some(cargo), 1)
        );
        assert_eq!(
            world.entities.get(cargo).ok_or("lost cargo")?.anchor,
            Anchor::Socket { host, socket: 0 }
        );
    }
    let ledge = world.entities.get(control).ok_or("lost control")?.anchor;
    assert!(matches!(
        ledge,
        Anchor::Surface {
            surface: SurfaceRef::WindowTop(_),
            ..
        }
    ));
    for remove in [false, true] {
        let mut branch = world.clone();
        branch.entities.get_mut(cargo).ok_or("lost cargo")?.anchor = ledge;
        if remove {
            remove_entity_cleanly(&mut branch.entities, cargo).ok_or("missing cargo")?;
        } else {
            assert!(branch.commands.push(
                host.slot,
                WorldCommand::Drop {
                    carrier: host,
                    release_vel: [0.0; 2],
                }
            ));
            apply(&mut branch, &sys);
        }
        let carrier = branch.entities.get(host).ok_or("lost carrier")?;
        assert_eq!(
            (carrier.carry, carrier.assembly.socket_occupancy[0]),
            (None, 0)
        );
    }
    Ok(())
}

#[test]
fn cleaner_cannot_sweep_a_resting_branch_during_or_after_pickup() -> Result<(), String> {
    let reg = registry_for(&cleaner_pack()?.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let mut sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let host = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let branch = add(&mut world, &reg, "prop.falling-branch", 1, 101.0)?;
    let control = add(&mut world, &reg, "prop.falling-branch", 1, 109.0)?;
    let cleaner = add(&mut world, &reg, "test.pulse", 1, 120.0)?;
    for id in [branch, control] {
        let piece = world.entities.get_mut(id).ok_or("missing branch")?;
        piece.assembly.motion = ConstructionMotion::Loose { fragile: false };
        piece.loco = LocomotionState::RESTING;
        piece.life.stage_t = 6.1;
    }
    for tick in 1..=4 {
        sys.tick_index = tick;
        world.commands.begin_tick();
        think(&mut world, &sys);
        let nearby = |world: &mut WorldArena, tag: &str| {
            eval_entity_predicate(
                &sys,
                &mut world.entities,
                &world.spatial_grid,
                &world.topology,
                cleaner,
                &TriggerPredicate::NearEntityWithTag {
                    tag: tag.into(),
                    radius_dip: 32.0,
                    requires_free_socket: None,
                },
            )
        };
        assert_eq!(nearby(&mut world, "debris:ground"), tick == 1);
        assert!(nearby(&mut world, "twig"));
        assert_eq!(world.commands.len(), if tick == 1 { 3 } else { 0 });
        apply(&mut world, &sys);
        assert!(world.entities.get(control).is_none());
        assert_eq!(
            world.entities.get(host).ok_or("lost host")?.carry,
            Some(branch)
        );
        assert_eq!(
            world
                .entities
                .get(branch)
                .ok_or("swept carried branch")?
                .anchor,
            Anchor::Socket { host, socket: 0 }
        );
    }
    Ok(())
}

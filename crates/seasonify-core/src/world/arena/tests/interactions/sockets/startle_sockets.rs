use super::*;

#[test]
fn startle_cancels_a_later_docking_in_the_same_batch() -> Result<(), String> {
    let reg = commands::socket_registry(40)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let host = add(&mut world, &reg, "test.food", 1, 100.0)?;
    let guest = add(&mut world, &reg, "test.consumer", 1, 102.0)?;
    assert!(host.slot < guest.slot);
    think(&mut world, &sys);
    assert_eq!(
        world.commands.queued(0).map(|q| q.cmd),
        Some(WorldCommand::OccupySocket {
            guest,
            host,
            socket: 0
        })
    );
    assert!(world.commands.push(
        host.slot,
        WorldCommand::Startle {
            source: Some(host),
            target: guest
        }
    ));
    apply(&mut world, &sys);
    let live = world.entities.get(guest).ok_or("lost guest")?;
    assert!(live.brain.active.is_none());
    assert!(!live.brain.last_command_failed);
    assert_eq!(live.anchor, Anchor::Free);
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

pub(super) fn carry_pack() -> Result<serde_json::Value, String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    let host = &mut pack["entities"][0];
    host["tags"] = serde_json::json!(["test:carrier"]);
    host["behaviors"][0]["action"] = serde_json::json!({
        "kind":"carry", "targetTags":["test:food"], "stopDistDip":16
    });
    host["behaviors"][0]["onComplete"] = serde_json::json!([]);
    pack["entities"][2]["behaviors"][0]["action"] = serde_json::json!({
        "kind":"useSocket", "targetTag":"test:carrier", "socketKind":"carry",
        "maxTravelSec":1, "dwellSec":1, "performClip":"builtin.meadow-frog.rest"
    });
    Ok(pack)
}

#[test]
fn carry_and_dock_share_one_slot_in_both_command_orders() -> Result<(), String> {
    let reg = registry_for(&carry_pack()?.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    for pickup_first in [true, false] {
        let mut world = WorldArena::new();
        let mut spawn = |name| add(&mut world, &reg, name, 1, 100.0);
        let (host, guest) = if pickup_first {
            (spawn("test.consumer")?, spawn("test.pulse")?)
        } else {
            let guest = spawn("test.pulse")?;
            (spawn("test.consumer")?, guest)
        };
        let prop = spawn("test.food")?;
        think(&mut world, &sys);
        assert_eq!(world.commands.len(), 2);
        apply(&mut world, &sys);
        let (winner, loser) = if pickup_first {
            (prop, guest)
        } else {
            (guest, prop)
        };
        let owner = |w: &WorldArena| {
            w.entities
                .get(host)
                .map(|e| (e.carry, e.assembly.socket_occupancy[0]))
        };
        let attached = Some((pickup_first.then_some(prop), 1));
        assert_eq!(owner(&world), attached);
        assert_eq!(
            world.entities.get(winner).ok_or("lost winner")?.anchor,
            Anchor::Socket { host, socket: 0 }
        );
        assert_eq!(
            world.entities.get(loser).ok_or("lost loser")?.anchor,
            Anchor::Free
        );
        remove_entity_cleanly(&mut world.entities, loser).ok_or("missing loser")?;
        assert_eq!(owner(&world), attached);
        remove_entity_cleanly(&mut world.entities, winner).ok_or("missing winner")?;
        assert_eq!(owner(&world), Some((None, 0)));
    }
    Ok(())
}

#[test]
fn pickup_skips_full_socket_and_drop_frees_only_its_own_slot() -> Result<(), String> {
    let mut pack = carry_pack()?;
    pack["entities"][0]["sockets"] = serde_json::json!([
        {"id":"grip","kind":"carry"},{"id":"spare","kind":"carry"}
    ]);
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
    let mut world = WorldArena::new();
    let carrier = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let guest = add(&mut world, &reg, "test.pulse", 1, 102.0)?;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    let prop = add(&mut world, &reg, "test.food", 1, 100.0)?;
    think(&mut world, &sys);
    apply(&mut world, &sys);
    let sockets = |w: &WorldArena| w.entities.get(carrier).map(|e| e.assembly.socket_occupancy);
    assert_eq!(&sockets(&world).ok_or("lost carrier")?[..2], &[1, 1]);
    world.commands.push(
        carrier.slot,
        WorldCommand::Drop {
            carrier,
            release_vel: [0.0; 2],
        },
    );
    apply(&mut world, &sys);
    assert_eq!(&sockets(&world).ok_or("lost carrier")?[..2], &[1, 0]);
    assert_eq!(
        world.entities.get(prop).ok_or("lost prop")?.anchor,
        Anchor::Free
    );
    assert_eq!(
        world.entities.get(guest).ok_or("lost guest")?.anchor,
        Anchor::Socket {
            host: carrier,
            socket: 0
        }
    );
    Ok(())
}

#[test]
fn dropped_part_follows_the_blueprint_socket_after_delivery() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["blueprints"] = serde_json::json!([{"id":"test.frame", "parts":[
        {"id":"arm", "acceptsTags":["test:food"], "socket":{"offsetDip":[6,-12]}}
    ]}]);
    pack["entities"][0]["behaviors"] = serde_json::json!([]);
    pack["entities"][1]["category"] = "part".into();
    pack["entities"][1]["locomotion"] = serde_json::json!({"kind":"ballistic", "gravityDipS2":200});
    pack["entities"][2]["blueprint"] = "test.frame".into();
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    scene.creature_scale_pct = 100;
    let climate = summer_climate(false);
    let ctx = context(&reg, &scene, &monitors, &climate);
    let (mut world, host, part) = deliver_dropped_part(&ctx, "test.food")?;
    world.step_with_context(&ctx);
    let delivered = world.entities.get(part).ok_or("lost part")?;
    assert_eq!(delivered.anchor, Anchor::Socket { host, socket: 0 });
    assert_eq!(delivered.kin.pos, [226.0, 888.0]);
    Ok(())
}

pub(super) fn deliver_dropped_part(
    ctx: &ArenaStepContext<'_>,
    name: &str,
) -> Result<(WorldArena, EntityInstanceId, EntityInstanceId), String> {
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(ctx, ctx.dt_sec, ctx.world_seed, &cover);
    let mut world = WorldArena::new();
    let carrier = add(&mut world, ctx.registry, "test.consumer", 1, 100.0)?;
    let part = add(&mut world, ctx.registry, name, 1, 101.0)?;
    let host = add(&mut world, ctx.registry, "test.pulse", 1, 110.0)?;

    assert!(world.commands.push(
        carrier.slot,
        WorldCommand::PickUp {
            carrier,
            target: part,
            socket: 0,
        },
    ));
    apply(&mut world, &sys);
    assert_eq!(
        world.entities.get(carrier).ok_or("lost carrier")?.carry,
        Some(part)
    );
    assert!(world.commands.push(
        carrier.slot,
        WorldCommand::Drop {
            carrier,
            release_vel: [0.0; 2],
        },
    ));
    apply(&mut world, &sys);
    let dropped = world.entities.get(part).ok_or("lost part")?;
    assert_eq!(dropped.anchor, Anchor::Free);
    assert!(matches!(
        dropped.assembly.motion,
        ConstructionMotion::Loose { .. }
    ));

    assert!(world.commands.push(
        carrier.slot,
        WorldCommand::DeliverPart {
            source: Some(carrier),
            host,
            part_entity: part,
            part_index: 0,
        },
    ));
    apply(&mut world, &sys);
    let frame = world.entities.get_mut(host).ok_or("lost host")?;
    assert_eq!(frame.assembly.motion, ConstructionMotion::None);
    frame.genome.size_mul = 1.0;
    frame.kin.facing_right = true;
    frame.kin.pos = [220.0, 900.0];
    Ok((world, host, part))
}

#[test]
fn detached_part_uses_fallback_gravity_but_preserves_authored_zero() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["blueprints"] = serde_json::json!([{"id":"test.frame", "parts":[
        {"id":"arm", "acceptsTags":["test:food"], "fragile":false, "socket":{"offsetDip":[6,-12]}}
    ]}]);
    pack["entities"][1]["category"] = "part".into();
    pack["entities"][2]["blueprint"] = "test.frame".into();
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let cover = CoverField::default();
    for (locomotion, gravity) in [
        (serde_json::json!({"kind":"staticAnchored"}), 520.0),
        (
            serde_json::json!({"kind":"ballistic", "gravityDipS2":0.0}),
            0.0,
        ),
    ] {
        pack["entities"][1]["locomotion"] = locomotion;
        let reg = registry_for(&pack.to_string(), false)?;
        let mut ctx = context(&reg, &scene, &monitors, &climate);
        ctx.dt_sec = crate::FixedTick::HZ_60;
        let sys = build_sys_tick_ctx(&ctx, ctx.dt_sec, ctx.world_seed, &cover);
        let mut world = WorldArena::new();
        let host = add(&mut world, &reg, "test.pulse", 1, 100.0)?;
        let part = add(&mut world, &reg, "test.food", 1, 101.0)?;
        assert!(world.commands.push(
            host.slot,
            WorldCommand::DeliverPart {
                source: Some(host),
                host,
                part_entity: part,
                part_index: 0,
            },
        ));
        apply(&mut world, &sys);
        assert_eq!(
            world.entities.get(part).ok_or("lost part")?.anchor,
            Anchor::Socket { host, socket: 0 }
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
        assert_eq!(
            detached.assembly.motion,
            ConstructionMotion::Loose { fragile: false }
        );
        assert_eq!(detached.kin.vel, [0.0; 2]);
        world.step_with_context(&ctx);
        let moved = world.entities.get(part).ok_or("detached part despawned")?;
        assert_eq!(moved.kin.vel[1], gravity * ctx.dt_sec);
    }
    Ok(())
}

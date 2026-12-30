use super::*;

#[test]
fn lethal_damage_releases_the_passenger_to_fall_and_resume_its_route() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.5);
    airborne(&mut owner);
    owner["behaviors"][0]["action"]["stopDistDip"] = 130.into();
    let mut scene = Scene::new(&[owner, passenger("test.rider", 0.5, "team:red")])?;
    scene.run(3);
    let victim = scene.get("test.owner")?.0;
    let id = scene.get("test.rider")?.0;
    assert!(scene.tagged("test.rider", "carried")?);
    let arena = scene.sim.world_arena_mut();
    assert!(arena.commands.push_for(
        MonitorInstanceId(1),
        WorldCommand::Damage {
            source: None,
            target: victim,
            amount: 10.0
        }
    ));
    scene.step();
    assert!(scene.sim.world_arena().entities().get(victim).is_none());
    let released = scene.get("test.rider")?.1;
    assert_eq!(released.anchor, Anchor::Free);
    assert!(released.carried_by.is_none() && released.life.hp > 0.0);
    assert!(!scene.tagged("test.rider", "carried")?);
    let [x, y] = released.kin.pos;
    scene.preset.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["test.rider".into()],
        },
    );
    scene.run(18);
    assert!(scene.get("test.rider")?.1.kin.pos[1] > y + 10.0);
    scene.run(90);
    let (same, walking) = scene.get("test.rider")?;
    assert_eq!(id, same);
    assert!(walking.kin.grounded && (walking.kin.pos[0] - x).abs() > 8.0);
    Ok(())
}

#[test]
fn full_width_flight_extracts_both_handles_only_after_crossing_the_edge() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.5);
    airborne(&mut owner);
    owner["spawn"]["exit"] = json!({"kind":"offscreenEdge"});
    after_pickup(
        &mut owner,
        &json!({"kind":"patrol","waypoints":"band","pauseSec":0.2}),
    );
    let mut rider = passenger("test.rider", 0.5, "team:red");
    airborne(&mut rider);
    rider["behaviors"] = json!([]);
    let mut scene = Scene::new(&[owner, rider])?;
    scene.step();
    let carrier = scene.get("test.owner")?.0;
    let guest = scene.get("test.rider")?.0;
    let mut crossed = false;
    for _ in 0..220 {
        scene.step();
        let arena = scene.sim.world_arena().entities();
        let Some(ent) = arena.get(carrier) else {
            assert!(crossed);
            assert!(arena.get(guest).is_none());
            return Ok(());
        };
        assert_eq!(ent.carry, Some(guest));
        assert_eq!(
            arena.get(guest).ok_or("lost passenger early")?.carried_by,
            Some((carrier, 0))
        );
        crossed |= ent.kin.pos[0] < 0.0 || ent.kin.pos[0] > 480.0;
    }
    Err("carrier did not exit".into())
}

fn follower(loco: &Value, tags: &Value) -> Value {
    let mut actor = actor("test.follower", 0.2, 120.0);
    actor["locomotion"] = loco.clone();
    actor["behaviors"] = json!([rule(
        "follow",
        &json!({
            "kind":"followTarget","targetTags":tags,"keepDistDip":24
        })
    )]);
    actor
}

#[test]
fn follow_holds_at_distance_resumes_and_fails_on_stale_generation() -> Result<(), String> {
    let actor = follower(
        &json!({"kind":"walker","walkSpeedDipS":100,"runSpeedDipS":120}),
        &json!(["mechanoid", "team:red"]),
    );
    let mut scene = Scene::new(&[
        actor,
        passenger("test.blue", 0.22, "team:blue"),
        passenger("test.red", 0.5, "team:red"),
    ])?;
    scene.run(90);
    let (target, red) = scene.get("test.red")?;
    let (id, following) = scene.get("test.follower")?;
    let gap = red.kin.pos[0] - following.kin.pos[0];
    assert!((24.0..25.0).contains(&gap), "gap {gap}");
    assert!(following.kin.facing_right);
    let x = following.kin.pos[0];
    scene.run(45);
    assert!(scene.get("test.follower")?.1.kin.pos[0] > x + 10.0);
    let arena = scene.sim.world_arena_mut();
    assert!(arena.commands.push_for(
        MonitorInstanceId(1),
        WorldCommand::Despawn {
            source: None,
            target
        }
    ));
    scene.run(3);
    assert_eq!(scene.get("test.follower")?.0, id);
    assert_ne!(scene.get("test.red")?.0, target);
    assert!(scene.tagged("test.follower", "failed:follow")?);
    assert!(!scene.tagged("test.follower", "done:follow")?);
    Ok(())
}

#[test]
fn all_locomotion_families_stop_at_the_requested_gap_and_complete() -> Result<(), String> {
    for locomotion in [
        json!({"kind":"walker","walkSpeedDipS":100,"runSpeedDipS":120}),
        json!({"kind":"hopper","hopDistanceDip":55,"hopHeightDip":8,"restIntervalSec":[0.05,0.05]}),
        json!({"kind":"crawler","crawlSpeedDipS":100}),
        json!({"kind":"percher","hopSpeedDipS":40,"flightSpeedDipS":120}),
        flyer(120.0),
        json!({"kind":"wheeled","cruiseSpeedDipS":120,"accelDipS2":300,"wheelRadiusDip":4}),
    ] {
        let mut follow = follower(&locomotion, &json!(["test:station"]));
        follow["behaviors"][0]["maxDurationSec"] = 3.into();
        let mut scene = Scene::new(&[follow, station(0.5)])?;
        scene.run(135);
        for _ in 0..30 {
            let ent = scene.get("test.follower")?.1;
            assert!(
                (ent.kin.pos[0] - 216.0).abs() < 0.01 && ent.kin.facing_right,
                "{locomotion}: {:?}",
                ent.kin
            );
            scene.step();
        }
        scene.run(20);
        assert!(scene.tagged("test.follower", "done:follow")?);
        assert!(!scene.tagged("test.follower", "failed:follow")?);
    }
    Ok(())
}

#[test]
fn surface_and_band_pause_before_each_reversal() -> Result<(), String> {
    for (waypoints, air) in [
        (json!("surface"), false),
        (
            json!({"kind":"band","minFraction":0.25,"maxFraction":0.75}),
            true,
        ),
    ] {
        let mut patrol = actor("test.patrol", 0.5, 120.0);
        if air {
            airborne(&mut patrol);
        }
        patrol["behaviors"] = json!([rule(
            "patrol",
            &json!({"kind":"patrol","waypoints":waypoints,"pauseSec":0.25})
        )]);
        let mut scene = Scene::new(&[patrol])?;
        let mut past = None;
        let mut stationary = 0;
        let mut reversals = 0;
        for _ in 0..430 {
            scene.step();
            let [x, y] = scene.get("test.patrol")?.1.kin.pos;
            if air {
                assert_eq!(y, 80.0);
                assert!((120.0..=360.0).contains(&x));
            } else {
                assert!(x > 0.0 && x < 480.0);
            }
            if let Some(last) = past {
                if last == x {
                    stationary += 1;
                } else if stationary > 0 {
                    assert!((15..=16).contains(&stationary), "pause {stationary} ticks");
                    assert_reversal(air, reversals, last, x);
                    reversals += 1;
                    stationary = 0;
                }
            }
            past = Some(x);
            if reversals == 2 {
                break;
            }
        }
        assert_eq!(reversals, 2);
    }
    Ok(())
}

fn assert_reversal(air: bool, reversals: usize, last: f32, x: f32) {
    if reversals == 0 {
        assert!(x < last && if air { last == 360.0 } else { last > 440.0 });
    } else {
        assert!(x > last && if air { last == 120.0 } else { last < 40.0 });
    }
}

#[test]
fn carrying_predicates_and_explicit_carried_queries_use_live_tags() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.7);
    owner["locomotion"] = json!({"kind":"walker","walkSpeedDipS":0,"runSpeedDipS":0});
    after_pickup(&mut owner, &json!({"kind":"patrol","waypoints":"surface"}));
    owner["behaviors"][1]["when"] = json!({"kind":"all","items":[
        {"kind":"carrying"},{"kind":"carrying","tag":"mechanoid"},
        {"kind":"not","inner":{"kind":"carrying","tag":"test:wrong"}},
        {"kind":"nearEntityWithTag","tag":"carried","radiusDip":30}
    ]});
    owner["behaviors"][1]["maxDurationSec"] = json!(0.1);
    for explicit in [false, true] {
        let tags = if explicit {
            json!(["carried", "mechanoid"])
        } else {
            json!(["mechanoid"])
        };
        let mut follow = follower(
            &json!({"kind":"walker","walkSpeedDipS":0,"runSpeedDipS":100}),
            &tags,
        );
        follow["behaviors"][0]["initialDelaySec"] = json!(0.2);
        let mut scene = Scene::new(&[
            owner.clone(),
            passenger("test.rider", 0.7, "team:red"),
            follow,
        ])?;
        scene.run(70);
        assert!(scene.tagged("test.owner", "done:next")?);
        assert_eq!(scene.tagged("test.follower", "failed:follow")?, !explicit);
        assert_eq!(scene.get("test.follower")?.1.kin.pos[0] > 130.0, explicit);
    }
    Ok(())
}

#[test]
fn missing_grip_empty_drop_and_disappearing_targets_fail_without_a_transfer() -> Result<(), String>
{
    for case in ["missing", "empty", "lost"] {
        let mut owner = carrier("test.owner", 0.05);
        if case == "missing" {
            owner["sockets"] = json!([]);
        }
        if case == "empty" {
            owner["behaviors"][0]["action"] = json!({"kind":"dropCarried","where":"here"});
        }
        let mut scene = Scene::new(&[owner, passenger("test.rider", 0.5, "team:red")])?;
        scene.run(8);
        if case == "lost" {
            let target = scene.get("test.rider")?.0;
            let arena = scene.sim.world_arena_mut();
            assert!(arena.commands.push_for(
                MonitorInstanceId(1),
                WorldCommand::Despawn {
                    source: None,
                    target
                }
            ));
            scene.run(4);
            assert_ne!(scene.get("test.rider")?.0, target);
        }
        assert!(scene.tagged("test.owner", "failed:lift")?, "{case}");
        assert!(!scene.tagged("test.owner", "done:lift")?);
        assert!(!scene.tagged("test.rider", "carried")?);
    }
    Ok(())
}

#[test]
fn follow_crosses_a_connected_seam_and_stops_in_the_target_monitor() -> Result<(), String> {
    let mut follow = follower(
        &json!({"kind":"walker","walkSpeedDipS":0,"runSpeedDipS":240,"crossMonitors":true}),
        &json!(["test:station"]),
    );
    follow["behaviors"][0]["initialDelaySec"] = json!(0.15);
    let mut destination = station(0.25);
    destination["spawn"]["count"] = 0.into();
    let mut scene = Scene::new(&[follow, destination])?;
    scene.desktop.monitors.push(test_mon(2, 480, 480, 240));
    scene.step();
    let key = scene.get("test.follower")?.0;
    let registry = scene.sim.content_registry().clone();
    let arena = scene.sim.world_arena_mut();
    let target = add(arena, &registry, "test.station", 2, 120.0)?;
    arena
        .entities
        .get_mut(target)
        .ok_or("lost station")?
        .kin
        .pos[1] = 200.0;
    scene.run(160);
    let follower = scene
        .sim
        .world_arena()
        .entities()
        .get(key)
        .ok_or("lost follower")?;
    assert_eq!(follower.monitor, MonitorInstanceId(2));
    assert!(
        (follower.kin.pos[0] - 96.0).abs() < 0.01,
        "{:?}",
        follower.kin
    );
    Ok(())
}

#[test]
fn resize_remaps_both_ends_and_reload_frees_the_grip() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.5);
    let rider = passenger("test.rider", 0.5, "team:red");
    let mut filler = actor("test.filler", 0.01, 0.0);
    filler["spawn"]["count"] = 16.into();
    let mut scene = Scene::new(&[filler, owner.clone(), rider.clone()])?;
    scene.step();
    let old = scene.get("test.rider")?.0;
    assert!(old.slot >= 16);
    let filler = scene.get("test.filler")?.1.def;
    let arena = scene.sim.world_arena_mut();
    let ids: Vec<_> = arena
        .entities
        .iter()
        .filter_map(|(id, e)| (e.def == filler).then_some(id))
        .collect();
    for id in ids {
        remove_entity_cleanly(&mut arena.entities, id);
    }
    arena.set_entity_capacity(16);
    let (id, guest) = scene.get("test.rider")?;
    let (host, carrier) = scene.get("test.owner")?;
    assert_ne!(old, id);
    assert_eq!(guest.carried_by, Some((host, 0)));
    assert_eq!(guest.anchor, Anchor::Socket { host, socket: 0 });
    assert_eq!(carrier.carry, Some(id));
    assert!(scene.tagged("test.rider", "carried")?);
    owner["sockets"] = json!([]);
    let next = registry_for(&pack(&[owner, rider])?.to_string(), true)?;
    scene.sim.set_content_registry(Arc::new(next));
    let carrier = scene.get("test.owner")?.1;
    assert_eq!(carrier.assembly.socket_occupancy[0], 0);
    assert!(carrier.carry.is_none());
    assert!(scene.get("test.rider")?.1.carried_by.is_none());
    assert!(!scene.tagged("test.rider", "carried")?);
    scene.run(35);
    assert!(scene.get("test.rider")?.1.kin.grounded);
    Ok(())
}

use super::*;

#[test]
fn fast_shot_hits_the_nearest_crossed_enemy_or_pierces_both_in_one_tick() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    let spawn = &mut pack["entities"][1]["spawn"];
    spawn["count"] = json!(2);
    spawn["positions"] = json!([
        {"xFraction":0.7,"facingRight":false}, {"xFraction":0.4,"facingRight":false}
    ]);
    pack["entities"][2]["locomotion"]["speedDipS"] = json!(20000);
    pack["entities"][2]["locomotion"]["onContact"]["targetTags"] =
        pack["entities"][0]["behaviors"][0]["action"]["targetTags"].clone();
    for piercing in [false, true] {
        pack["entities"][2]["locomotion"]["onContact"]["piercing"] = json!(piercing);
        let mut duel = Duel::new(&pack)?;
        let frames = duel.step();
        assert_eq!(
            particle_count(&frames[0], "duel.spark"),
            if piercing { 6 } else { 3 }
        );
        duel.step();
        assert_eq!(duel.actors("duel.right").count(), 2);
        for (_, enemy) in duel.actors("duel.right") {
            let hit = piercing || enemy.kin.pos[0] < 240.0;
            assert_eq!(enemy.life.hp, if hit { 4.0 } else { 8.0 });
        }
        duel.step();
        assert_eq!(duel.actors("duel.bolt").count(), 0);
    }
    Ok(())
}

#[test]
fn a_slow_piercing_shot_only_damages_once_during_overlap_and_cannot_hit_its_untagged_owner()
-> Result<(), String> {
    let mut pack = one_way_pack()?;
    pack["entities"][0]["tags"] = json!(["duel:flight"]);
    pack["entities"][0]["sockets"][0]["offsetDip"] = json!([0, 0]);
    pack["entities"][1]["spawn"]["positions"][0]["xFraction"] = json!(0.25);
    pack["entities"][2]["locomotion"]["speedDipS"] = json!(120);
    pack["entities"][2]["locomotion"]["onContact"]["piercing"] = json!(true);
    let mut duel = Duel::new(&pack)?;
    for _ in 0..50 {
        duel.step();
    }
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 12.0);
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 4.0);
    assert!(duel.actor("duel.bolt")?.1.kin.pos[0] > 145.0);
    Ok(())
}

#[test]
fn burst_interval_and_lifetime_are_independent_of_distance() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    pack["entities"][0]["behaviors"][0]["action"]["count"] = json!(3);
    pack["entities"][0]["behaviors"][0]["action"]["burstIntervalSec"] = json!(0.1);
    pack["entities"][2]["locomotion"]["maxLifetimeSec"] = json!(0.3);
    let mut duel = Duel::new(&pack)?;
    for tick in 1..=34 {
        duel.step();
        let count = duel.actors("duel.bolt").count();
        match tick {
            1 | 4 | 28 => assert_eq!(count, 1, "tick {tick}"),
            9 | 22 => assert_eq!(count, 2, "tick {tick}"),
            15 => assert_eq!(count, 3),
            34 => assert_eq!(count, 0),
            _ => {}
        }
    }
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
    Ok(())
}

#[test]
fn range_ground_and_monitor_edges_each_stop_flight_before_lifetime() -> Result<(), String> {
    for (field, value, ticks) in [
        ("maxRangeDip", 40, 6),
        ("gravityDipS2", 2400, 23),
        ("speedDipS", 2400, 13),
    ] {
        let mut pack = one_way_pack()?;
        let friendly = pack["entities"][0]["tags"][1].clone();
        let flight = &mut pack["entities"][2]["locomotion"];
        flight[field] = json!(value);
        flight["onContact"]["targetTags"] = json!([friendly]);
        let mut duel = Duel::new(&pack)?;
        duel.step();
        let bolt = duel.actor("duel.bolt")?.1;
        if field == "gravityDipS2" {
            assert!(bolt.kin.vel[1] > 0.0 && bolt.kin.pos[1] > 80.0);
        }
        for _ in 1..ticks {
            duel.step();
        }
        assert_eq!(duel.actors("duel.bolt").count(), 0, "{field}");
        assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
    }
    Ok(())
}

#[test]
fn homing_turns_toward_a_moved_target() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    pack["entities"][2]["locomotion"]["homing"] = json!(0.5);
    let mut duel = Duel::new(&pack)?;
    duel.step();
    let target = duel.actor("duel.right")?.0;
    duel.sim
        .world_arena_mut()
        .entities
        .get_mut(target)
        .ok_or("lost target")?
        .kin
        .pos[1] = 160.0;
    duel.step();
    let shot = duel.actor("duel.bolt")?.1;
    assert!(shot.kin.vel[1] > 0.0 && shot.kin.vel[1] < 100.0);
    for _ in 0..40 {
        duel.step();
    }
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 4.0);
    Ok(())
}

#[test]
fn second_monitor_cannot_change_spread_hits_or_particle_randomness() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    let action = &mut pack["entities"][0]["behaviors"][0]["action"];
    action["spreadDeg"] = json!(1);
    action["burst"] = json!(2);
    action["burstIntervalSec"] = json!(0);
    let mut alone = Duel::new(&pack)?;
    let mut busy = Duel::new(&pack)?;
    busy.desktop.monitors.insert(0, test_mon(2, -320, 320, 240));
    for _ in 0..50 {
        let baseline = alone.step();
        let other = busy.step();
        let frame = other
            .iter()
            .find(|f| f.target == MonitorInstanceId(1))
            .ok_or("missing frame")?;
        assert_eq!(frame.particles, baseline[0].particles);
        let sample = |d: &Duel| {
            d.sim
                .world_arena()
                .entities()
                .iter()
                .filter(|(_, ent)| ent.monitor == MonitorInstanceId(1))
                .map(|(_, ent)| {
                    (
                        ent.def,
                        ent.kin.pos,
                        ent.kin.vel,
                        ent.life.hp,
                        ent.rng.state(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(sample(&alone), sample(&busy));
        if alone.sim.ticks_simulated() == 1 {
            let shots: Vec<_> = alone
                .actors("duel.bolt")
                .map(|(_, b)| b.kin.vel[1])
                .collect();
            assert_eq!(shots.len(), 2);
            assert_ne!(shots[0], shots[1]);
            assert_eq!(busy.actors("duel.bolt").count(), 4);
        }
    }
    assert_eq!(alone.actors("duel.pilot").count(), 1);
    assert_eq!(busy.actors("duel.pilot").count(), 2);
    Ok(())
}

#[test]
fn invalid_health_and_launch_fields_report_the_offending_pack_path() -> Result<(), String> {
    let original = duel_pack()?;
    let known = ContentRegistry::with_built_ins().known_content_index();
    for (path, field, value, error_field) in [
        (
            "/entities/0/health",
            "regenPerSec",
            json!(-1),
            "regenPerSec",
        ),
        (
            "/entities/0/behaviors/0",
            "when",
            json!({"kind":"hpAbove","fraction":1.1}),
            "fraction",
        ),
        (
            "/entities/0/behaviors/0",
            "when",
            json!({"kind":"health","minFraction":0.8,"maxFraction":0.5}),
            "minFraction",
        ),
        (
            "/entities/0/behaviors/0/action",
            "speedDipS",
            json!(20001),
            "speedDipS",
        ),
        (
            "/entities/0/behaviors/0/action",
            "muzzleOffsetDip",
            json!([0, 10001]),
            "muzzleOffsetDip",
        ),
        (
            "/entities/0/behaviors/0/action",
            "projectile",
            json!("duel.pilot"),
            "projectile",
        ),
        (
            "/entities/2/locomotion",
            "maxLifetimeSec",
            json!(-1),
            "maxLifetimeSec",
        ),
        (
            "/entities/2/locomotion/onContact/effects/0",
            "amount",
            json!(-1),
            "amount",
        ),
    ] {
        let mut pack = original.clone();
        pack.pointer_mut(path).ok_or("missing fixture path")?[field] = value;
        let Err(error) = parse_and_validate_pack_v3(&pack.to_string(), &known) else {
            return Err(format!("accepted invalid {field}"));
        };
        assert!(error.contains(error_field), "{field}: {error}");
    }
    Ok(())
}

#[test]
fn small_splash_damages_the_contact_once_and_spawns_a_child_at_impact() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    let tags = pack["entities"][0]["behaviors"][0]["action"]["targetTags"].clone();
    pack["entities"][2]["locomotion"]["onContact"]["effects"] = json!([
        {"kind":"damage","amount":2,"radiusDip":5,"targetTags":tags},
        {"kind":"damage","amount":1,"targetTags":["unrelated"]},
        {"kind":"spawnChild","entity":"duel.pilot","velocityDipS":[0,-30]}
    ]);
    let mut duel = Duel::new(&pack)?;
    for _ in 0..40 {
        duel.step();
    }
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 6.0);
    assert_eq!(duel.actors("duel.bolt").count(), 0);
    assert_eq!(duel.actors("duel.pilot").count(), 1);
    let impact_x = duel.actor("duel.pilot")?.1.kin.pos[0];
    assert!((390.0..=420.0).contains(&impact_x));
    Ok(())
}

#[test]
fn near_trigger_action_range_and_contact_mask_filter_independently() -> Result<(), String> {
    let base = one_way_pack()?;
    for (field, value, fired) in [
        ("/entities/0/behaviors/0/when/tag", json!("absent"), false),
        ("/entities/0/behaviors/0/action/rangeDip", json!(150), false),
        (
            "/entities/0/behaviors/0/action/targetTags",
            json!(["absent"]),
            false,
        ),
        (
            "/entities/2/locomotion/onContact/targetTags",
            json!(["absent"]),
            true,
        ),
    ] {
        let mut pack = base.clone();
        *pack.pointer_mut(field).ok_or("missing fixture field")? = value;
        let mut duel = Duel::new(&pack)?;
        duel.step();
        assert_eq!(
            duel.actors("duel.bolt").count(),
            usize::from(fired),
            "{field}"
        );
        for _ in 0..40 {
            duel.step();
        }
        assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0, "{field}");
    }
    Ok(())
}

#[test]
fn moving_into_a_stationary_projectile_still_triggers_contact() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    pack["entities"][2]["locomotion"]["speedDipS"] = json!(0);
    let mut duel = Duel::new(&pack)?;
    duel.step();
    let x = duel.actor("duel.bolt")?.1.kin.pos[0];
    let victim = duel.actor("duel.right")?.0;
    let ent = duel
        .sim
        .world_arena_mut()
        .entities
        .get_mut(victim)
        .ok_or("lost target")?;
    ent.kin.pos[0] = x;
    let frames = duel.step();
    assert_eq!(particle_count(&frames[0], "duel.spark"), 3);
    assert_eq!(duel.actors("duel.bolt").count(), 0);
    duel.sim.world_arena_mut().set_entity_capacity(128);
    duel.step();
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 4.0);
    Ok(())
}

pub(super) fn with_attached_wing(mut pack: Value) -> Result<Duel, String> {
    pack["blueprints"] = json!([{"id":"duel.frame","parts":[
        {"id":"wing","acceptsTags":["panel"],"velocityInheritance":0.5}
    ]}]);
    pack["entities"][1]["blueprint"] = json!("duel.frame");
    let mut wing = pack["entities"][0].clone();
    wing["id"] = json!("duel.wing");
    wing["behaviors"] = json!([]);
    wing["tags"] = json!(["panel"]);
    pack["entities"]
        .as_array_mut()
        .ok_or("missing entities")?
        .push(wing);
    let mut duel = Duel::new(&pack)?;
    duel.step();
    let host = duel.actor("duel.right")?.0;
    let part_entity = duel.actor("duel.wing")?.0;
    duel.queue(WorldCommand::DeliverPart {
        source: None,
        host,
        part_entity,
        part_index: 0,
    });
    duel.step();
    assert_eq!(duel.actor("duel.wing")?.1.assembly.parent, Some(host));
    Ok(duel)
}

#[test]
fn named_detachment_on_impact_looks_up_the_victims_blueprint() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    pack["entities"][2]["locomotion"]["onContact"]["effects"] = json!([
        {"kind":"detachParts","partIds":["wing"],"impulseDipS":80}
    ]);
    let mut duel = with_attached_wing(pack)?;
    for _ in 0..40 {
        duel.step();
        if duel.actor("duel.wing")?.1.assembly.parent.is_none() {
            break;
        }
    }
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
    assert!(duel.actor("duel.right")?.1.assembly.filled.is_empty());
    assert_eq!(duel.actor("duel.wing")?.1.kin.vel[1], -40.0);
    Ok(())
}

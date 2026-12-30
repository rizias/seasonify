use super::*;

pub(super) fn actor(id: &str, x: f32, speed: f32) -> Value {
    json!({
        "id":id, "category":"groundCritter", "names": {"en": id, "ru": id},
        "genomeRanges":{"sizeJitter":[1,1],"tempoRange":[1,1]}, "scaleRange":[1,1],
        "spawn":{"count":1,"surfaces":{"taskbarTop":1},"positions":[{"xFraction":x,"facingRight":true}]},
        "locomotion":{"kind":"walker","walkSpeedDipS":speed,"runSpeedDipS":speed},
        "visual":{"kind":"proceduralRig","rigId":"duel.dot"}
    })
}

pub(super) fn rule(id: &str, action: &Value) -> Value {
    json!({"id":id, "priority":50, "cooldownSec":30, "maxDurationSec":15,
           "when":{"kind":"always"}, "action":action,
           "onComplete":[{"kind":"addTags","tags":[format!("done:{id}")]}],
           "onFail":[{"kind":"addTags","tags":[format!("failed:{id}")]}]})
}

pub(super) fn carrier(id: &str, x: f32) -> Value {
    let mut ent = actor(id, x, 120.0);
    ent["health"] = json!({"max":5});
    ent["sockets"] = json!([{"id":"grip","kind":"carry","offsetDip":[8,-12]}]);
    ent["behaviors"] = json!([rule(
        "lift",
        &json!({
            "kind":"carry","targetTags":["mechanoid","team:red"],"stopDistDip":3
        })
    )]);
    ent
}

pub(super) fn passenger(id: &str, x: f32, team: &str) -> Value {
    let mut ent = actor(id, x, 18.0);
    ent["tags"] = json!(["mechanoid", team]);
    ent["behaviors"] = json!([rule(
        "walk",
        &json!({"kind":"patrol","waypoints":"surface"})
    )]);
    ent
}

pub(super) fn after_pickup(ent: &mut Value, action: &Value) {
    let mut next = rule("next", action);
    next["when"] = json!({"kind":"carrying","tag":"team:red"});
    next["priority"] = 80.into();
    ent["behaviors"] = json!([ent["behaviors"][0], next]);
}

pub(super) fn pack(entities: &[Value]) -> Result<Value, String> {
    let mut pack: Value =
        serde_json::from_str(include_str!("../duel.pack.json")).map_err(|e| e.to_string())?;
    pack["entities"] = json!(entities);
    Ok(pack)
}

pub(super) struct Scene {
    pub(super) sim: SimulationWorld,
    pub(super) preset: EditablePreset,
    pub(super) desktop: DesktopObservation,
}

impl Scene {
    pub(super) fn new(entities: &[Value]) -> Result<Self, String> {
        let reg = registry_for(&pack(entities)?.to_string(), false)?;
        let mut preset = make_summer_scene();
        preset.precipitation = PrecipitationMode::Off;
        preset.bird_count = 0;
        preset.category_caps.clear();
        for cat in EntityCategory::ALL {
            let ids = entities
                .iter()
                .filter_map(|e| e["id"].as_str().map(str::to_owned))
                .collect();
            preset
                .category_selections
                .insert(cat, CategorySelection::Only { ids });
        }
        let mut sim = SimulationWorld::new(42);
        sim.set_content_registry(Arc::new(reg));
        let desktop = DesktopObservation {
            monitors: vec![test_mon(1, 0, 480, 240)],
            ..Default::default()
        };
        Ok(Self {
            sim,
            preset,
            desktop,
        })
    }

    pub(super) fn step(&mut self) -> Vec<MonitorFrame> {
        self.sim.step(
            FixedTick {
                tick_index: self.sim.ticks_simulated() + 1,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &self.desktop,
                preferences: &AppPreferences::default(),
                active_scene: &self.preset,
            },
        )
    }

    pub(super) fn run(&mut self, n: usize) {
        for _ in 0..n {
            self.step();
        }
    }

    pub(super) fn get(&self, name: &str) -> Result<(EntityInstanceId, &EntityInstance), String> {
        let def = self.sim.content_registry().def_id_for(name);
        self.sim
            .world_arena()
            .entities()
            .iter()
            .find(|(_, e)| Some(e.def) == def)
            .ok_or_else(|| format!("missing {name}"))
    }

    pub(super) fn tagged(&self, name: &str, tag: &str) -> Result<bool, String> {
        let t = self
            .sim
            .content_registry()
            .tags()
            .lookup(tag)
            .ok_or_else(|| format!("no tag {tag}"))?;
        Ok(self.get(name)?.1.tags.contains_tag(t))
    }
}

#[test]
fn pickup_tracks_the_matching_team_and_suspends_the_passenger() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.15);
    after_pickup(&mut owner, &json!({"kind":"patrol","waypoints":"surface"}));
    let mut scene = Scene::new(&[
        owner,
        passenger("test.blue", 0.18, "team:blue"),
        passenger("test.red", 0.42, "team:red"),
    ])?;
    scene.run(94);
    let (owner_id, carrier) = scene.get("test.owner")?;
    let (id, rider) = scene.get("test.red")?;
    assert_eq!(carrier.carry, Some(id));
    assert_eq!(rider.carried_by, Some((owner_id, 0)));
    assert!(scene.tagged("test.owner", "done:lift")?);
    assert!(!scene.tagged("test.owner", "failed:lift")?);
    assert!(!scene.tagged("test.blue", "carried")?);
    let brain = rider.brain;
    let x = carrier.kin.pos[0];
    for _ in 0..30 {
        let frames = scene.step();
        let host = scene.get("test.owner")?.1;
        let guest = scene.get("test.red")?.1;
        assert_eq!(guest.brain, brain);
        assert_eq!(guest.kin.facing_right, host.kin.facing_right);
        let dx = if host.kin.facing_right { 8.0 } else { -8.0 };
        assert_eq!(
            guest.kin.pos,
            [host.kin.pos[0] + dx, host.kin.pos[1] - 12.0]
        );
        let visual = frames[0]
            .entities
            .iter()
            .find(|e| e.id == id)
            .ok_or("missing guest visual")?;
        assert!(
            visual.tags.contains_tag(
                scene
                    .sim
                    .content_registry()
                    .tags()
                    .lookup("carried")
                    .ok_or("runtime tag")?
            )
        );
    }
    assert!((scene.get("test.owner")?.1.kin.pos[0] - x).abs() > 40.0);
    Ok(())
}

#[test]
fn zero_reach_intercepts_motion_and_a_stage_cannot_clear_ownership() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.15);
    owner["behaviors"][0]["action"]["stopDistDip"] = 0.into();
    let mut guest = passenger("test.rider", 0.4, "team:red");
    guest["lifecycle"] = json!({"stages":[
        {"id":"before","next":[{"to":"after","when":{"kind":"timer","sec":1.5}}]},
        {"id":"after","tagsRemove":["carried"]}
    ]});
    let mut scene = Scene::new(&[owner, guest])?;
    scene.run(105);
    let (id, rider) = scene.get("test.rider")?;
    assert_eq!(rider.life.stage, 1);
    assert_eq!(scene.get("test.owner")?.1.carry, Some(id));
    assert!(scene.tagged("test.rider", "carried")?);
    Ok(())
}

#[test]
fn racing_pickups_resolve_one_completion_and_one_failure() -> Result<(), String> {
    let mut scene = Scene::new(&[
        carrier("test.a", 0.5),
        carrier("test.b", 0.5),
        passenger("test.rider", 0.5, "team:red"),
    ])?;
    scene.run(10);
    let (id, rider) = scene.get("test.rider")?;
    let (winner, _) = rider.carried_by.ok_or("no winner")?;
    for name in ["test.a", "test.b"] {
        let (key, owner) = scene.get(name)?;
        assert_eq!(owner.carry, (key == winner).then_some(id));
        assert_eq!(scene.tagged(name, "done:lift")?, key == winner);
        assert_eq!(scene.tagged(name, "failed:lift")?, key != winner);
        assert_eq!(owner.assembly.socket_occupancy[0], u8::from(key == winner));
    }
    Ok(())
}

#[test]
fn drop_here_releases_the_socket_and_resumes_walking() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.5);
    after_pickup(&mut owner, &json!({"kind":"dropCarried","where":"here"}));
    let mut scene = Scene::new(&[owner, passenger("test.rider", 0.5, "team:red")])?;
    scene.step();
    assert!(scene.tagged("test.rider", "carried")?);
    scene.run(12);
    let owner = scene.get("test.owner")?.1;
    assert!(owner.carry.is_none());
    assert_eq!(owner.assembly.socket_occupancy[0], 0);
    assert!(scene.tagged("test.owner", "done:lift")?);
    assert!(scene.tagged("test.owner", "done:next")?);
    assert!(!scene.tagged("test.rider", "carried")?);
    let x = scene.get("test.rider")?.1.kin.pos[0];
    scene.run(45);
    let rider = scene.get("test.rider")?.1;
    assert!(rider.carried_by.is_none() && rider.kin.grounded);
    assert!((rider.kin.pos[0] - x).abs() > 10.0);
    Ok(())
}

fn dock_action() -> Value {
    json!({"kind":"dropCarried","where":{"kind":"socket","targetTag":"test:station","socketKind":"seat"}})
}

pub(super) fn station(x: f32) -> Value {
    let mut ent = actor("test.station", x, 0.0);
    ent["tags"] = json!(["test:station"]);
    ent["sockets"] = json!([{"id":"seat","kind":"seat","capacity":1,"acceptsTags":["mechanoid"],"offsetDip":[4,-6]}]);
    ent
}

#[test]
fn docking_uses_the_passengers_tags_and_commits_only_on_arrival() -> Result<(), String> {
    let mut owner = carrier("test.owner", 0.15);
    after_pickup(&mut owner, &dock_action());
    let mut receiver = station(0.65);
    receiver["sockets"][0]["offsetDip"] = json!([4, -20]);
    receiver["locomotion"] = json!({"kind":"crawler","crawlSpeedDipS":12});
    let mut scene = Scene::new(&[owner, passenger("test.rider", 0.15, "team:red"), receiver])?;
    scene.run(40);
    assert!(scene.tagged("test.rider", "carried")?);
    assert!(!scene.tagged("test.owner", "done:next")?);
    assert!(scene.get("test.owner")?.1.kin.pos[0] > 120.0);
    scene.run(110);
    let (host_id, host) = scene.get("test.station")?;
    let guest = scene.get("test.rider")?.1;
    assert_eq!(
        guest.anchor,
        Anchor::Socket {
            host: host_id,
            socket: 0
        }
    );
    assert_eq!(host.assembly.socket_occupancy[0], 1);
    assert_eq!(
        guest.kin.pos,
        [host.kin.pos[0] + 4.0, host.kin.pos[1] - 20.0]
    );
    assert!(host.kin.pos[0] > 335.0);
    assert!(guest.carried_by.is_none() && !scene.tagged("test.rider", "carried")?);
    assert!(scene.tagged("test.owner", "done:next")?);
    assert!(!scene.tagged("test.owner", "failed:next")?);
    let owner = scene.get("test.owner")?.1;
    assert!(owner.carry.is_none());
    assert_eq!(owner.assembly.socket_occupancy[0], 0);
    Ok(())
}

#[test]
fn full_or_missing_seat_leaves_the_passenger_with_the_owner() -> Result<(), String> {
    for missing in [false, true] {
        let mut a = carrier("test.a", 0.25);
        let mut b = carrier("test.b", 0.75);
        after_pickup(&mut a, &dock_action());
        after_pickup(&mut b, &dock_action());
        let mut host = station(0.5);
        if missing {
            host["sockets"] = json!([]);
        }
        let mut scene = Scene::new(&[
            a,
            b,
            passenger("test.one", 0.25, "team:red"),
            passenger("test.two", 0.75, "team:red"),
            host,
        ])?;
        scene.run(100);
        let mut successes = 0;
        for (name, rider) in [("test.a", "test.one"), ("test.b", "test.two")] {
            let delivered = scene.tagged(name, "done:next")?;
            successes += usize::from(delivered);
            assert_eq!(scene.tagged(name, "failed:next")?, !delivered);
            assert_eq!(scene.tagged(rider, "carried")?, !delivered);
            let owner = scene.get(name)?.1;
            assert_eq!(owner.assembly.socket_occupancy[0], u8::from(!delivered));
            assert_eq!(owner.carry, (!delivered).then_some(scene.get(rider)?.0));
        }
        assert_eq!(successes, usize::from(!missing));
        assert_eq!(
            scene.get("test.station")?.1.assembly.socket_occupancy[0],
            u8::from(!missing)
        );
    }
    Ok(())
}

pub(super) fn flyer(speed: f32) -> Value {
    json!({"kind":"freeFlyer","altitudeFrom":"screenTop","altitudeBandDip":[80,80],"maxSpeedDipS":speed})
}

pub(super) fn airborne(ent: &mut Value) {
    ent["spawn"]["surfaces"] = json!({"air":1});
    ent["locomotion"] = flyer(120.0);
}

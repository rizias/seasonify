use super::*;

pub(super) fn duel_pack() -> Result<Value, String> {
    serde_json::from_str(include_str!("../duel.pack.json")).map_err(|e| e.to_string())
}

pub(super) struct Duel {
    pub(super) sim: SimulationWorld,
    pub(super) scene: EditablePreset,
    pub(super) desktop: DesktopObservation,
}

impl Duel {
    pub(super) fn new(pack: &Value) -> Result<Self, String> {
        let reg = registry_for(&pack.to_string(), false)?;
        let mut scene = make_summer_scene();
        scene.bird_count = 0;
        scene.precipitation = PrecipitationMode::Off;
        scene.intensity_pct = 0;
        for category in EntityCategory::ALL {
            let ids = reg
                .compiled()
                .iter()
                .filter(|c| c.category == category)
                .filter_map(|c| reg.entity_by_id(c.def_id))
                .filter(|def| def.id.starts_with("duel."))
                .map(|def| def.id.clone())
                .collect();
            scene
                .category_selections
                .insert(category, CategorySelection::Only { ids });
        }
        let mut sim = SimulationWorld::new(42);
        sim.set_content_registry(Arc::new(reg));
        let desktop = DesktopObservation {
            monitors: vec![test_mon(1, 0, 480, 240)],
            ..Default::default()
        };
        Ok(Self {
            sim,
            scene,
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
                active_scene: &self.scene,
            },
        )
    }

    pub(super) fn actors(
        &self,
        name: &str,
    ) -> impl Iterator<Item = (EntityInstanceId, &EntityInstance)> {
        let def = self.sim.content_registry().def_id_for(name);
        self.sim
            .world_arena()
            .entities()
            .iter()
            .filter(move |(_, ent)| Some(ent.def) == def)
    }

    pub(super) fn actor(&self, name: &str) -> Result<(EntityInstanceId, &EntityInstance), String> {
        self.actors(name)
            .next()
            .ok_or_else(|| format!("missing {name}"))
    }

    pub(super) fn queue(&mut self, cmd: WorldCommand) {
        assert!(
            self.sim
                .world_arena_mut()
                .commands
                .push_for(MonitorInstanceId(1), cmd)
        );
    }
}

pub(super) fn particle_count(frame: &MonitorFrame, name: &str) -> usize {
    frame
        .particles
        .iter()
        .filter(|p| p.appearance.id == name)
        .count()
}

fn assert_launch(duel: &Duel) {
    assert_eq!(duel.actors("duel.bolt").count(), 2);
    for (_, bolt) in duel.actors("duel.bolt") {
        assert!(bolt.is_evictable() && bolt.flags.contains(EntityFlags::FROM_PARENT));
        assert_eq!(bolt.anchor, Anchor::Free);
        let (x, vx) = if bolt.kin.facing_right {
            (82.0, 600.0)
        } else {
            (400.0, -480.0)
        };
        assert!((bolt.kin.vel[0] - vx).abs() < 0.01);
        assert!((bolt.kin.pos[0] - x).abs() < 0.01);
        assert!((bolt.kin.pos[1] - 80.0).abs() < 0.01);
    }
}

#[test]
fn opposing_teams_launch_from_mirrored_muzzles_and_take_damage_only_after_contact()
-> Result<(), String> {
    let mut duel = Duel::new(&duel_pack()?)?;
    duel.step();
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 12.0);
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
    assert_launch(&duel);
    for _ in 0..15 {
        duel.step();
    }
    assert!(
        duel.actors("duel.bolt")
            .all(|(_, b)| (220.0..300.0).contains(&b.kin.pos[0]))
    );
    assert_eq!(duel.actors("duel.bolt").count(), 2);
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 12.0);
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
    let sparks = (0..24)
        .map(|_| particle_count(&duel.step()[0], "duel.spark"))
        .find(|&count| count > 0);
    assert_eq!(sparks, Some(3));
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
    duel.step();
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 4.0);
    for _ in 0..12 {
        duel.step();
    }
    assert_eq!(duel.actors("duel.bolt").count(), 0);
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 8.0);
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 4.0);
    Ok(())
}

fn docked_carrier() -> Result<Duel, String> {
    let mut pack = duel_pack()?;
    pack["entities"][1]["health"]["max"] = json!(3);
    pack["entities"][1]["behaviors"] = json!([]);
    for name in ["duel.dock", "duel.cargo"] {
        let mut entity = pack["entities"][1].clone();
        entity["id"] = json!(name);
        entity["tags"] = json!([]);
        pack["entities"]
            .as_array_mut()
            .ok_or("missing entities")?
            .push(entity);
    }
    let mut duel = Duel::new(&pack)?;
    duel.step();
    let victim = duel.actor("duel.right")?.0;
    let dock = duel.actor("duel.dock")?.0;
    let cargo = duel.actor("duel.cargo")?.0;
    for (carrier, target) in [(dock, victim), (victim, cargo)] {
        duel.queue(WorldCommand::PickUp {
            carrier,
            target,
            socket: 0,
        });
    }
    duel.step();
    assert_eq!(duel.actor("duel.dock")?.1.assembly.socket_occupancy[0], 1);
    assert_eq!(duel.actor("duel.right")?.1.carry, Some(cargo));
    assert_eq!(duel.actor("duel.cargo")?.1.carried_by, Some((victim, 0)));
    Ok(duel)
}

#[test]
fn lethal_contact_ejects_one_pilot_and_releases_both_sides_of_a_carry_chain() -> Result<(), String>
{
    let mut duel = docked_carrier()?;
    let victim = duel.actor("duel.right")?.0;
    for _ in 0..45 {
        let frames = duel.step();
        if duel.sim.world_arena().entities.get(victim).is_none() {
            assert_eq!(particle_count(&frames[0], "duel.explosion"), 7);
            break;
        }
        assert_eq!(particle_count(&frames[0], "duel.explosion"), 0);
    }
    assert!(duel.sim.world_arena().entities.get(victim).is_none());
    let owner = duel.actor("duel.dock")?.1;
    assert_eq!(owner.carry, None);
    assert_eq!(owner.assembly.socket_occupancy[0], 0);
    let released = duel.actor("duel.cargo")?.1;
    assert_eq!(released.carried_by, None);
    assert_eq!(released.anchor, Anchor::Free);
    assert!(!released.kin.grounded);
    duel.sim.world_arena_mut().set_entity_capacity(128);
    assert_pilot_ejection(&mut duel)
}

fn assert_pilot_ejection(duel: &mut Duel) -> Result<(), String> {
    let frames = duel.step();
    assert!(
        frames[0]
            .atmosphere
            .iter()
            .any(|a| matches!(a, AtmosphereVisual::WaveArc(w) if w.rings == 2))
    );
    let pilot = duel.actor("duel.pilot")?.1;
    assert!(pilot.flags.contains(EntityFlags::FROM_PARENT));
    assert!(pilot.kin.vel[1] < 0.0 && pilot.kin.pos[1] < 80.0);
    assert!((pilot.kin.pos[0] - 420.0).abs() < 0.01);
    duel.step();
    assert_eq!(duel.actors("duel.pilot").count(), 1);
    Ok(())
}

#[test]
fn health_predicates_gate_damage_regen_and_capped_healing() -> Result<(), String> {
    let mut pack = duel_pack()?;
    pack["entities"][1]["spawn"]["count"] = json!(0);
    let actor = &mut pack["entities"][0];
    actor["health"]["regenPerSec"] = json!(60);
    actor["behaviors"] = json!([
        {"id":"injure", "priority":90, "cooldownSec":10, "maxDurationSec":0.01,
         "when":{"kind":"hpAbove","fraction":0.9}, "action":{"kind":"roamSurface"},
         "onComplete":[{"kind":"damage","amount":9}]},
        {"id":"recover", "priority":180, "cooldownSec":10, "maxDurationSec":0.01,
         "when":{"kind":"all","items":[
             {"kind":"hpBelow","fraction":0.5},
             {"kind":"health","minFraction":0.30,"maxFraction":0.35}
         ]}, "action":{"kind":"roamSurface"}, "onComplete":[{"kind":"heal","amount":100}]}
    ]);
    let mut duel = Duel::new(&pack)?;
    duel.step();
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 4.0);
    duel.step();
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 12.0);
    duel.step();
    assert_eq!(duel.actor("duel.left")?.1.life.hp, 12.0);
    Ok(())
}

#[test]
fn invalid_amounts_and_stale_damage_or_heal_cannot_mutate_reused_slots() -> Result<(), String> {
    let mut pack = duel_pack()?;
    for i in [0, 1] {
        pack["entities"][i]["behaviors"] = json!([]);
    }
    let mut duel = Duel::new(&pack)?;
    duel.step();
    let source = Some(duel.actor("duel.left")?.0);
    let gone = duel.actor("duel.right")?.0;
    duel.queue(WorldCommand::Despawn {
        source,
        target: gone,
    });
    duel.step();
    duel.step();
    let target = duel.actor("duel.right")?.0;
    assert_eq!(gone.slot, target.slot);
    assert_ne!(gone.generation, target.generation);
    duel.queue(WorldCommand::Damage {
        source,
        target,
        amount: 3.0,
    });
    for amount in [f32::NAN, f32::INFINITY, -7.0] {
        duel.queue(WorldCommand::Damage {
            source,
            target,
            amount,
        });
        duel.queue(WorldCommand::Heal {
            source,
            target,
            amount,
        });
    }
    duel.queue(WorldCommand::Damage {
        source,
        target: gone,
        amount: 4.0,
    });
    duel.step();
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 5.0);
    assert!(duel.actor("duel.left")?.1.brain.last_command_failed);
    duel.queue(WorldCommand::Heal {
        source,
        target: gone,
        amount: 4.0,
    });
    duel.step();
    assert_eq!(duel.actor("duel.right")?.1.life.hp, 5.0);
    duel.queue(WorldCommand::Damage {
        source,
        target,
        amount: f32::MAX,
    });
    duel.queue(WorldCommand::Heal {
        source,
        target,
        amount: f32::MAX,
    });
    duel.step();
    assert!(duel.sim.world_arena().entities().get(target).is_none());
    Ok(())
}

pub(super) fn one_way_pack() -> Result<Value, String> {
    let mut pack = duel_pack()?;
    pack["entities"][1]["behaviors"] = json!([]);
    Ok(pack)
}

#[test]
fn broad_contact_and_splash_ignore_the_shooter_and_allies_even_after_the_shooter_dies()
-> Result<(), String> {
    let mut pack = one_way_pack()?;
    let contact = &mut pack["entities"][2]["locomotion"]["onContact"];
    contact["effects"][0] =
        json!({"kind":"damage","amount":3,"radiusDip":500,"targetTags":["duel:flight"]});
    let mut ally = pack["entities"][0].clone();
    ally["id"] = json!("duel.ally");
    ally["behaviors"] = json!([]);
    ally["spawn"]["positions"][0]["xFraction"] = json!(0.5);
    ally["locomotion"]["altitudeBandDip"] = json!([65, 65]);
    pack["entities"]
        .as_array_mut()
        .ok_or("missing entities")?
        .push(ally);
    pack["entities"][0]["behaviors"][0]["action"]["targetTags"] = json!(["duel:flight"]);
    for stop_shooter in [false, true] {
        let mut duel = Duel::new(&pack)?;
        duel.step();
        if stop_shooter {
            let target = duel.actor("duel.left")?.0;
            duel.queue(WorldCommand::Damage {
                source: None,
                target,
                amount: 12.0,
            });
            duel.step();
            assert!(duel.sim.world_arena().entities().get(target).is_none());
            duel.scene.category_selections.insert(
                EntityCategory::Vehicle,
                CategorySelection::Only {
                    ids: vec!["duel.ally".into(), "duel.right".into()],
                },
            );
        }
        for _ in 0..24 {
            duel.step();
        }
        assert_eq!(duel.actors("duel.bolt").count(), 1);
        assert_eq!(duel.actor("duel.right")?.1.life.hp, 8.0);
        for _ in 0..20 {
            duel.step();
        }
        assert_eq!(duel.actor("duel.ally")?.1.life.hp, 12.0);
        assert_eq!(duel.actor("duel.right")?.1.life.hp, 5.0);
        if !stop_shooter {
            assert_eq!(duel.actor("duel.left")?.1.life.hp, 12.0);
        }
    }
    Ok(())
}

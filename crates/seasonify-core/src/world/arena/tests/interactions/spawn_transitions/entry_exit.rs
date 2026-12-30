use super::*;

#[test]
fn enters_only_on_deep_cover_and_sinks_even_if_cover_melts_mid_exit() -> Result<(), String> {
    for melt in [false, true] {
        let mut scene = Scene::new(1, &covered_pack(&json!({"taskbarTop":1})))?;
        let mon = scene.desktop.monitors[0].clone();
        let surface = SurfaceRef::TaskbarTop(mon.id);
        scene.step();
        change_cover(&mut scene, surface, 340.0, 2.0)?;
        scene.step();
        assert_eq!(scene.actors().count(), 0);
        change_cover(&mut scene, surface, 340.0, 1.0)?;
        let frame = scene.step();
        let first = frame[0].entities.first().ok_or("no emergence")?;
        let medium = scene
            .world
            .content_registry()
            .medium_id_for("test.layer")
            .ok_or("missing layer")?;
        let x = first.pos.x;
        assert_eq!(
            scene
                .world
                .world_arena()
                .cover()
                .depth_dip(&mon, surface, medium, [x, x]),
            3.0
        );
        for _ in 0..15 {
            scene.step();
        }
        let frame = scene.step();
        let emerged = frame[0].entities.first().ok_or("lost resident")?;
        assert_eq!(first.id, emerged.id);
        assert!(first.pos.y > emerged.pos.y);
        assert_eq!(
            emerged.pos.y,
            crate::world::systems::monitor_ground_local_y(&mon)
        );
        scene.preset.solar_rhythm = SolarRhythmMode::AlwaysEvening;
        scene.step();
        let frame = scene.step();
        let sinking = frame[0].entities.first().ok_or("instant removal")?;
        assert_eq!(sinking.id, first.id);
        assert!(sinking.pos.y > emerged.pos.y);
        if melt {
            change_cover(&mut scene, surface, 340.0, -3.0)?;
        }
        for _ in 0..20 {
            scene.step();
        }
        assert_eq!(scene.actors().count(), 0);
    }
    Ok(())
}

#[test]
fn window_entry_uses_covered_ledge_even_when_the_first_window_is_bare() -> Result<(), String> {
    let mut scene = Scene::new(1, &covered_pack(&json!({"windowTop":1})))?;
    let window = make_test_window(4, DesktopRectPx::new(140, 90, 380, 190), false);
    let surface = SurfaceRef::WindowTop(window.id);
    scene.desktop.windows_front_to_back = vec![
        make_test_window(3, DesktopRectPx::new(5, 70, 120, 190), false),
        window,
    ];
    scene.preset.layers.window_accumulation = true;
    scene.step();
    change_cover(
        &mut scene,
        SurfaceRef::TaskbarTop(MonitorInstanceId(7)),
        200.0,
        6.0,
    )?;
    scene.step();
    assert_eq!(scene.actors().count(), 0);
    change_cover(&mut scene, surface, 60.0, 8.0)?;
    scene.step();
    let (_, ent) = scene.actors().next().ok_or("no window spawn")?;
    assert!(matches!(ent.anchor, Anchor::Surface{surface:s,..} if s==surface));
    assert!((180.0..=220.0).contains(&ent.kin.pos[0]));
    Ok(())
}

#[test]
fn shared_rare_clock_finds_cover_on_the_other_monitor() -> Result<(), String> {
    let mut source = covered_pack(&json!({"taskbarTop":1}));
    source["entities"][0]["spawn"]["rare"] = json!({"meanIntervalSec":0.1,"durationSec":5});
    source["entities"][0]["locomotion"] = json!({
        "kind":"walker","walkSpeedDipS":10,"runSpeedDipS":20,"crossMonitors":true
    });
    let mut scene = Scene::new(42, &source)?;
    scene.desktop.monitors.push(test_mon(2, -400, 400, 240));
    for _ in 0..20 {
        scene.step();
    }
    assert_eq!(scene.actors().count(), 0);
    change_cover(
        &mut scene,
        SurfaceRef::TaskbarTop(MonitorInstanceId(7)),
        180.0,
        5.0,
    )?;
    for _ in 0..20 {
        scene.step();
    }
    assert_eq!(scene.actors().count(), 1);
    assert_eq!(
        scene.actors().next().ok_or("missing traveler")?.1.monitor,
        MonitorInstanceId(7)
    );
    Ok(())
}

fn family_pack() -> Value {
    let mut host = actor(
        "test.host",
        &json!({"positions":[{"xFraction":0.5,"facingRight":true}]}),
    );
    host["category"] = json!("structure");
    host["lifecycle"] = json!({"stages":[
        {"id":"start","next":[{"to":"ready","when":{"kind":"timer","sec":0.3}}]},
        {"id":"ready","onEnter":[{"kind":"spawnChild","entity":"test.child","offsetDip":[60,0]}]}
    ]});
    let child = actor(
        "test.child",
        &json!({
            "count":1,"timeOfDay":"day","enter":{"kind":"fromParent"},"exit":{"kind":"fromParent"}
        }),
    );
    pack(&[host, child])
}

#[test]
fn command_births_respect_a_positive_rare_quota() -> Result<(), String> {
    let mut source = family_pack();
    source["entities"][0]["lifecycle"]["stages"][1]["onEnter"][0]["count"] = json!(2);
    source["entities"][1]["spawn"]["rare"] = json!({"meanIntervalSec":1200,"durationSec":1});
    let mut scene = Scene::new(42, &source)?;
    let mut peak = 0;
    for _ in 0..60 {
        scene.step();
        peak = peak.max(scene.actors().count());
    }
    assert_eq!(peak, 2, "one parent and one rare child");
    assert_eq!(scene.actors().count(), 1);
    Ok(())
}

fn family() -> Result<Scene, String> {
    let mut scene = Scene::new(42, &family_pack())?;
    for _ in 0..5 {
        scene.step();
        assert_eq!(scene.actors().count(), 1, "orphan before SpawnChild");
    }
    for _ in 0..10 {
        scene.step();
    }
    let parent = scene
        .world
        .content_registry()
        .def_id_for("test.host")
        .ok_or("missing definition")?;
    assert_eq!(scene.actors().count(), 2);
    for (_, actor) in scene.actors() {
        assert_eq!(actor.monitor, MonitorInstanceId(7));
        assert_eq!(
            actor.kin.pos[0],
            if actor.def == parent { 200.0 } else { 260.0 }
        );
    }
    Ok(scene)
}

#[test]
fn child_returns_to_its_parent_when_day_ends() -> Result<(), String> {
    let mut scene = family()?;
    scene.preset.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    let mut previous = 260.0;
    let mut steps = 0;
    for _ in 0..25 {
        let frame = scene.step();
        if let Some(child) = frame[0]
            .entities
            .iter()
            .find(|e| e.entity_id.as_ref() == "test.child")
        {
            assert!((200.0..=previous).contains(&child.pos.x));
            if child.pos.x < previous {
                steps += 1;
            }
            previous = child.pos.x;
        }
    }
    assert!(steps > 1 && previous < 215.0);
    assert_eq!(scene.actors().count(), 1);
    Ok(())
}

#[test]
fn missing_parent_cannot_keep_a_child_exiting_forever() -> Result<(), String> {
    let mut scene = family()?;
    scene
        .preset
        .category_selections
        .insert(EntityCategory::Structure, CategorySelection::Disabled);
    scene.step();
    assert!(
        scene
            .actors()
            .all(|(_, e)| e.flags.contains(EntityFlags::FROM_PARENT))
    );
    scene.preset.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    for _ in 0..25 {
        scene.step();
    }
    assert_eq!(scene.actors().count(), 0);
    Ok(())
}

#[test]
fn reordering_definitions_keeps_the_pending_wait_on_the_same_entity() -> Result<(), String> {
    let local = actor(
        "test.local",
        &json!({
            "rare":{"meanIntervalSec":1.0,"durationSec":0.5}
        }),
    );
    let other = actor("test.other", &json!({"count":0}));
    let original = pack(&[local.clone(), other.clone()]);
    let reordered = pack(&[other, local]);
    let mut baseline = Scene::new(42, &original)?;
    let mut updated = Scene::new(42, &original)?;
    for _ in 0..15 {
        baseline.step();
        updated.step();
    }
    let reg = ContentRegistry::isolated_pack(&reordered.to_string())?;
    assert_ne!(
        reg.def_id_for("test.local"),
        updated.world.content_registry().def_id_for("test.local")
    );
    updated.world.set_content_registry(Arc::new(reg));
    let mut seen = false;
    for _ in 0..200 {
        let frame = baseline.step();
        let reloaded = updated.step();
        let visible = frame[0].entities.first().map(|e| &e.entity_id);
        assert_eq!(visible, reloaded[0].entities.first().map(|e| &e.entity_id));
        seen |= visible.is_some();
    }
    assert!(seen);
    Ok(())
}

#[test]
fn one_rare_clock_crosses_the_desktop_over_four_hours() -> Result<(), String> {
    let source = traveler(1200.0, 90.0);
    for seed in [1, 42, 9001] {
        let count = crossings(seed, &source, 4 * 3600 * 20)?;
        eprintln!("seed {seed}: {count} completed desktop crossings");
        assert!(
            (6..=18).contains(&count),
            "seed {seed}, {count} appearances"
        );
    }
    Ok(())
}

#[test]
fn duration_expiring_before_the_seam_still_reaches_the_far_edge() -> Result<(), String> {
    let mut source = traveler(0.2, 0.5);
    source["entities"][0]["spawn"]["positions"] = json!([{"xFraction":1,"facingRight":false}]);
    assert_eq!(crossings(42, &source, 300)?, 1);
    Ok(())
}

#[test]
fn full_crossing_can_finish_before_rare_duration_expires() -> Result<(), String> {
    let source = traveler(0.2, 600.0);
    assert_eq!(crossings(42, &source, 500)?, 1);
    Ok(())
}

#[test]
fn interrupted_entry_does_not_brighten_during_exit() -> Result<(), String> {
    let source = pack(&[actor(
        "test.fade",
        &json!({
            "timeOfDay":"day", "enter":{"kind":"dissolve"}, "exit":{"kind":"dissolve"}
        }),
    )]);
    let mut scene = Scene::new(1, &source)?;
    let mut alpha = scene.step()[0].entities[0].alpha;
    assert!(alpha > 0.0 && alpha < 1.0);
    scene.preset.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    for _ in 0..15 {
        let frame = scene.step();
        let current = frame[0].entities.first().map_or(0.0, |e| e.alpha);
        assert!(current <= alpha, "brightened from {alpha} to {current}");
        alpha = current;
    }
    assert_eq!(scene.actors().count(), 0);
    Ok(())
}

#[test]
fn a_reduced_cap_fades_the_excess_in_place() -> Result<(), String> {
    let source = pack(&[actor(
        "test.local",
        &json!({
            "count":2,"exit":{"kind":"dissolve"}
        }),
    )]);
    let mut scene = Scene::new(1, &source)?;
    assert_eq!(scene.step()[0].entities.len(), 2);
    scene.preset.category_caps.insert(EntityCategory::Prop, 1);
    let frame = scene.step();
    assert_eq!(frame[0].entities.len(), 2);
    assert_eq!(
        frame[0]
            .entities
            .iter()
            .filter(|e| e.alpha > 0.0 && e.alpha < 1.0)
            .count(),
        1
    );
    for _ in 0..20 {
        scene.step();
    }
    assert_eq!(scene.actors().count(), 1);
    Ok(())
}

#[test]
fn offscreen_entry_and_exit_do_not_jump_for_flying_or_rolling_actors() -> Result<(), String> {
    for locomotion in [
        json!({"kind":"freeFlyer","maxSpeedDipS":60,"turnRateDegS":0}),
        json!({"kind":"wheeled","cruiseSpeedDipS":60,"accelDipS2":120,
            "wheelRadiusDip":4,"crossMonitors":false,"enterExitOffscreen":false}),
    ] {
        let mut def = actor(
            "test.mobile",
            &json!({
                "timeOfDay":"day","enter":{"kind":"offscreenEdge"},"exit":{"kind":"offscreenEdge"}
            }),
        );
        def["locomotion"] = locomotion;
        let mut scene = Scene::new(42, &pack(&[def]))?;
        let mut last: Option<f32> = None;
        let mut entered = false;
        for tick in 1..=240 {
            if tick == 70 {
                scene.preset.solar_rhythm = SolarRhythmMode::AlwaysEvening;
            }
            scene.step();
            let Some((_, ent)) = scene.actors().next() else {
                break;
            };
            let x = ent.kin.pos[0];
            if let Some(previous) = last {
                assert!(
                    (x - previous).abs() <= 3.01,
                    "jump at tick {tick}: {previous} to {x}"
                );
            } else {
                assert!(!(0.0..=400.0).contains(&x), "entered at {x}");
            }
            entered |= (0.0..400.0).contains(&x);
            last = Some(x);
        }
        assert!(entered && last.is_some_and(|x| !(0.0..=400.0).contains(&x)));
        assert_eq!(scene.actors().count(), 0);
    }
    Ok(())
}

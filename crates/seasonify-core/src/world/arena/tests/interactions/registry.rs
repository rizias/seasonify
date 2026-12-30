use super::*;

pub(super) const PACK: &str = r##"{
    "schemaVersion":3, "packId":"test.interactions", "names": {"en": "test", "ru": "test"}, "version":"1",
    "entities":[
      {
        "id":"test.consumer", "category":"groundCritter", "names": {"en": "Collector", "ru": "test"},
        "spawn":{"count":0}, "scaleRange":[0.5,1.5],
        "sockets":[{"id":"grip","kind":"carry","capacity":1}],
        "locomotion":{"kind":"walker","walkSpeedDipS":30,"runSpeedDipS":60},
        "visual":{"kind":"proceduralRig", "rigId":"builtin.meadow-frog"},
        "behaviors":[{
            "id":"collect", "priority":120, "cooldownSec":2, "maxDurationSec":1,
            "when":{"kind":"nearEntityWithTag","tag":"test:food","radiusDip":60},
            "action":{"kind":"approachAndInteract","targetTag":"test:food","stopDistDip":16,"clip":"builtin.meadow-frog.rest"},
            "onComplete":[{"kind":"impulseTarget","impulse":"despawnConsumed"}],
            "onFail":[{"kind":"visualWaveArc","colorHex":"#11AA33","rings":2}]
        }]
      },
      {
        "id":"test.food", "category":"prop", "names": {"en": "Food", "ru": "test"},
        "spawn":{"count":0}, "tags":["test:food"],
        "locomotion":{"kind":"staticAnchored"},
        "visual":{"kind":"proceduralRig","rigId":"builtin.meadow-frog"},
        "lifecycle":{"stages":[
            {"id":"fresh"},
            {"id":"spent","tagsAdd":["test:empty"],"tagsRemove":["test:food"],"palette":{"body":"#112233"},
              "onEnter":[{"kind":"visualWaveArc","colorHex":"#44AA99","rings":3}]},
            {"id":"gone","despawn":true,"onEnter":[{"kind":"visualWaveArc","colorHex":"#44AA99","rings":1}]}
        ]}
      },
      {
        "id":"test.pulse", "category":"groundCritter", "names": {"en": "Pulse", "ru": "test"},
        "spawn":{"count":0}, "locomotion":{"kind":"staticAnchored"},
        "visual":{"kind":"proceduralRig","rigId":"builtin.meadow-frog"},
        "behaviors":[{
            "id":"flash", "priority":80, "cooldownSec":0.5, "maxDurationSec":0.05,
            "when":{"kind":"always"},
            "action":{"kind":"playClipInPlace","clip":"builtin.meadow-frog.rest"},
            "onComplete":[{"kind":"visualWaveArc","colorHex":"#FFFFFF","rings":2}]
        }]
      }
    ]
}"##;

pub(super) fn registry(reverse: bool) -> Result<ContentRegistry, String> {
    registry_for(PACK, reverse)
}

pub(crate) fn registry_for(source: &str, reverse: bool) -> Result<ContentRegistry, String> {
    let builtin = ContentRegistry::with_built_ins();
    let (mut pack, _) = parse_and_validate_pack_v3(source, &builtin.known_content_index())?;
    if reverse {
        pack.entities.reverse();
    }
    let mut warnings = Vec::new();
    let reg = ContentRegistry::build_from_packs(vec![pack], None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    Ok(reg)
}

pub(super) fn context<'a>(
    reg: &'a ContentRegistry,
    scene: &'a EditablePreset,
    monitors: &'a [&'a MonitorState],
    climate: &'a ClimateField,
) -> ArenaStepContext<'a> {
    ArenaStepContext {
        tick_index: 1,
        dt_sec: 0.05,
        world_seed: 42,
        day_of_year: 190,
        scene,
        climate,
        registry: reg,
        active_monitors: monitors,
        connected_monitors: &[],
        windows: &[],
        visible_ledges: &[],
        active_bird_ids: &[],
        cursor: None,
        ambient_cadence: crate::config::AmbientCadence::Always,
    }
}

pub(super) fn add(
    world: &mut WorldArena,
    reg: &ContentRegistry,
    name: &str,
    monitor: u32,
    x: f32,
) -> Result<EntityInstanceId, String> {
    let compiled = reg.compiled_for(name).ok_or("missing test definition")?;
    let mut ent = world.entities.spawn_instance(
        compiled,
        MonitorInstanceId(monitor),
        world.world_seed,
        EntityFlags::FROM_PARENT,
    );
    ent.kin.pos = [x, 1030.0];
    ent.kin.grounded = true;
    world
        .entities
        .insert_entity(ent)
        .ok_or_else(|| "arena full".into())
}

pub(super) fn apply(world: &mut WorldArena, ctx: &SystemTickCtx<'_>) {
    apply_commands(
        ctx,
        &mut world.entities,
        &mut world.commands,
        &world.spatial_grid,
        &world.topology,
        &mut world.side_effects,
    );
}

pub(super) fn think(world: &mut WorldArena, ctx: &SystemTickCtx<'_>) {
    grid_system(ctx, &world.entities, &mut world.spatial_grid);
    brain_system(
        ctx,
        &mut world.entities,
        &world.spatial_grid,
        &world.topology,
        &mut world.commands,
        &mut world.side_effects,
    );
}

#[test]
fn reload_preserves_stage_id_and_time_then_resets_a_removed_stage() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    let lifecycle = &mut pack["entities"][1]["lifecycle"];
    lifecycle["charges"] = serde_json::json!({"max":7, "regrowSec":8});
    let old = registry_for(&pack.to_string(), false)?;
    let mut arena = WorldArena::new();
    let id = add(&mut arena, &old, "test.food", 1, 150.0)?;
    let live = arena.entities.get_mut(id).ok_or("missing guest")?;
    live.life.stage = 1;
    live.life.stage_t = 3.5;
    live.tags = stage_tags(old.compiled_for("test.food").ok_or("missing food")?, 1);
    assert_eq!(live.life.charges, 7);
    let lifecycle = &mut pack["entities"][1]["lifecycle"];
    lifecycle["stages"]
        .as_array_mut()
        .ok_or("missing stages")?
        .swap(1, 2);
    lifecycle["charges"]["max"] = 2.into();
    let reordered = registry_for(&pack.to_string(), true)?;
    arena.rebind_entities(&old, &reordered);
    let live = arena.entities.get(id).ok_or("lost guest")?;
    assert_eq!(live.life.stage, 2);
    assert_eq!(live.life.stage_t, 3.5);
    assert_eq!(live.life.charges, 2);
    assert!(
        live.tags
            .contains_tag(reordered.tags().lookup("test:empty").ok_or("missing tag")?)
    );
    pack["entities"][1]["lifecycle"]["stages"][2] = serde_json::json!({"id":"surprise"});
    let replaced = registry_for(&pack.to_string(), false)?;
    arena.rebind_entities(&reordered, &replaced);
    let live = arena.entities.get(id).ok_or("lost guest")?;
    assert_eq!(live.life.stage, 0);
    assert_eq!(live.life.stage_t, 0.0);
    assert!(
        live.tags
            .contains_tag(replaced.tags().lookup("test:food").ok_or("missing tag")?)
    );
    Ok(())
}

#[test]
fn reload_releases_a_docked_guest_when_its_rule_disappears() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["entities"][1]["sockets"] = serde_json::json!([
        {"id":"rest","kind":"perch","offsetDip":[0,-10]}
    ]);
    pack["entities"][2]["behaviors"][0]["action"] = serde_json::json!({
        "kind":"useSocket", "targetTag":"test:food", "socketKind":"perch",
        "maxTravelSec":1, "dwellSec":1, "performClip":"builtin.meadow-frog.rest"
    });
    let old = registry_for(&pack.to_string(), false)?;
    let mut arena = WorldArena::new();
    let host = add(&mut arena, &old, "test.food", 1, 150.0)?;
    let guest = add(&mut arena, &old, "test.pulse", 1, 149.0)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&old, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.01, 42, &cover);
    think(&mut arena, &sys);
    apply(&mut arena, &sys);
    assert_eq!(
        arena
            .entities
            .get(host)
            .ok_or("no host")?
            .assembly
            .socket_occupancy[0],
        1
    );
    assert!(
        arena
            .entities
            .get(guest)
            .ok_or("no guest")?
            .brain
            .active
            .is_some()
    );
    pack["entities"][2]["behaviors"] = serde_json::json!([]);
    arena.rebind_entities(&old, &registry_for(&pack.to_string(), true)?);
    assert_eq!(
        arena
            .entities
            .get(host)
            .ok_or("lost host")?
            .assembly
            .socket_occupancy[0],
        0
    );
    let live = arena.entities.get(guest).ok_or("lost guest")?;
    assert!(live.brain.active.is_none());
    assert_eq!(live.anchor, Anchor::Free);
    assert!(!live.kin.grounded);
    Ok(())
}

#[test]
fn reload_preserves_live_identity_when_zero_spawn_definitions_swap_slots() -> Result<(), String> {
    let mut sim = crate::simulation::SimulationWorld::new(42);
    let old = std::sync::Arc::new(registry(false)?);
    let new = std::sync::Arc::new(registry(true)?);
    sim.set_content_registry(old.clone());
    let id = add(sim.world_arena_mut(), &old, "test.consumer", 1, 150.0)?;
    let previous = sim
        .world_arena()
        .entities()
        .get(id)
        .ok_or("missing actor")?
        .def;
    assert_eq!(new.def_id_for("test.pulse"), Some(previous));
    sim.set_content_registry(new.clone());
    let mon = test_mon(1, 0, 1920, 1080);
    let visuals = emit_entities_snapshot(
        sim.world_arena_mut(),
        &mon,
        &make_summer_scene(),
        &summer_climate(false),
        &new,
    );
    assert_eq!(visuals.len(), 1);
    assert_eq!(visuals[0].id, id);
    assert_eq!(visuals[0].entity_id.as_ref(), "test.consumer");
    assert_eq!(Some(visuals[0].def), new.def_id_for("test.consumer"));
    Ok(())
}

#[test]
fn reload_enables_first_rule_on_the_same_instance_and_resets_stale_rules() -> Result<(), String> {
    let mut initial: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    initial["entities"][2]["behaviors"] = serde_json::json!([]);
    let old = std::sync::Arc::new(registry_for(&initial.to_string(), false)?);
    let new = std::sync::Arc::new(registry(false)?);
    let mut sim = crate::simulation::SimulationWorld::new(42);
    sim.set_content_registry(old.clone());
    let id = add(sim.world_arena_mut(), &old, "test.pulse", 1, 100.0)?;
    assert!(
        !sim.world_arena()
            .entities()
            .get(id)
            .ok_or("missing actor")?
            .has_brain()
    );
    sim.set_content_registry(new.clone());
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let ctx = context(&new, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let sys = build_sys_tick_ctx(&ctx, 0.01, 42, &cover);
    think(sim.world_arena_mut(), &sys);
    let live = sim.world_arena().entities().get(id).ok_or("lost actor")?;
    assert!(live.has_brain());
    assert_eq!(live.brain.active.map(|event| event.rule), Some(0));
    sim.set_content_registry(old);
    let live = sim.world_arena().entities().get(id).ok_or("lost actor")?;
    assert!(!live.has_brain());
    assert!(live.brain.active.is_none());
    Ok(())
}

#[test]
fn reload_rebinds_tags_clamps_life_and_releases_deleted_hosts() -> Result<(), String> {
    let mut sim = crate::simulation::SimulationWorld::new(42);
    let old = std::sync::Arc::new(registry(false)?);
    sim.set_content_registry(old.clone());
    let arena = sim.world_arena_mut();
    let host = add(arena, &old, "test.consumer", 1, 100.0)?;
    let guest = add(arena, &old, "test.food", 1, 150.0)?;
    let part = add(arena, &old, "test.food", 1, 200.0)?;
    let parent = arena.entities.get_mut(host).ok_or("missing parent")?;
    parent.assembly.filled.insert(0);
    let attached = arena.entities.get_mut(part).ok_or("missing part")?;
    attached.assembly.parent = Some(host);
    attached
        .tags
        .insert_tag(old.tags().lookup("test:empty").ok_or("no runtime tag")?);
    let child = arena.entities.get_mut(guest).ok_or("missing guest")?;
    child.anchor = Anchor::Socket { host, socket: 0 };
    child.life.stage = 1;
    child.tags = old.compiled_for("test.food").ok_or("missing food")?.stages[1].tags_add;
    let updated = PACK
        .replace(
            r#""id":"test.consumer""#,
            r#""id":"test.replacement","aliases":["test.consumer"]"#,
        )
        .replace(
            r#""tags":["test:food"]"#,
            r#""tags":["test:fresh","test:food"]"#,
        );
    let new = std::sync::Arc::new(registry_for(&updated, true)?);
    assert_eq!(
        new.def_id_for("test.consumer"),
        new.def_id_for("test.replacement")
    );
    sim.set_content_registry(new.clone());
    let arena = sim.world_arena();
    assert!(arena.entities.get(host).is_none());
    let released = arena.entities.get(part).ok_or("lost part")?;
    assert_eq!(released.assembly.parent, None);
    assert!(
        released
            .tags
            .contains_tag(new.tags().lookup("test:empty").ok_or("no runtime tag")?)
    );
    let live = arena.entities.get(guest).ok_or("lost guest")?;
    assert_eq!(live.anchor, Anchor::Free);
    assert!(!live.kin.grounded);
    assert_eq!(live.life.stage, 1);
    assert!(
        live.tags
            .contains_tag(new.tags().lookup("test:fresh").ok_or("no fresh tag")?)
    );
    assert!(
        live.tags
            .contains_tag(new.tags().lookup("test:empty").ok_or("no spent tag")?)
    );
    assert!(
        !live
            .tags
            .contains_tag(new.tags().lookup("test:food").ok_or("no food tag")?)
    );
    let mut shortened: serde_json::Value =
        serde_json::from_str(&updated).map_err(|e| e.to_string())?;
    shortened["entities"][1]["lifecycle"]["stages"] = serde_json::json!([{"id":"fresh"}]);
    let last = std::sync::Arc::new(registry_for(&shortened.to_string(), false)?);
    sim.set_content_registry(last.clone());
    let live = sim.world_arena().entities.get(guest).ok_or("lost guest")?;
    assert_eq!(live.life.stage, 0);
    assert!(
        live.tags
            .contains_tag(last.tags().lookup("test:food").ok_or("no food tag")?)
    );
    Ok(())
}

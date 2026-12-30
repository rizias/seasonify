use super::*;
use crate::geometry::{DesktopObservation, DesktopRectPx, Dpi, WindowInstanceId, WorldPointPx};
use crate::world::{PartMask, SplitMix64};
use crate::{AppPreferences, FixedTick, PresetDefinition, SimInput};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const PACK: &str = r##"{
    "schemaVersion":3, "packId":"test.site", "version":"1.0", "names": {"en": "test", "ru": "test"},
    "rigs":[{"id":"test.mark","defaultPalette":{"ink":"#abcdef"},
        "bones":[{"name":"base","shapes":[{"shape":"ellipse","cx":0,"cy":-4,
            "rx":4,"ry":4,"colorSlot":"ink"}]}]}],
    "surfaceMedia":[{"id":"test.layer","seasons":[],"maxHeightDip":8,"initialHeightDip":2,
        "growthMode":"fallingDeposit","renderStyle":"shallowPuddle",
        "primaryColor":"#abcdef","highlightColor":"#ffffff","shadowColor":"#123456"}],
    "blueprints":[{"id":"test.plan","parts":[
        {"id":"a","acceptsTags":["piece"],"socket":{"offsetDip":[0,-6]},"strength":100},
        {"id":"b","acceptsTags":["piece"],"socket":{"offsetDip":[1,-8]},"strength":100},
        {"id":"c","acceptsTags":["piece"],"socket":{"offsetDip":[2,-6]},"strength":100}
    ]}],
    "entities":[
        {"id":"test.root","category":"structure","names": {"en": "root", "ru": "root"},
         "spawn":{"count":1,"surfaces":{"windowTop":1},
             "windowLayout":{"minWidthDip":150,"minHeadroomDip":50,"offsetYDip":0}},
         "blueprint":"test.plan","flags":{"persistent":true},"health":{"max":30},
         "lifecycle":{"stages":[{"id":"start"},{"id":"middle","tagsAdd":["progress"]}],
            "charges":{"max":6,"regrowSec":20}},
         "locomotion":{"kind":"staticAnchored"},
         "visual":{"kind":"proceduralRig","rigId":"test.mark"}},
        {"id":"test.piece","category":"part","names": {"en": "part", "ru": "part"},
         "spawn":{"count":0},"tags":["piece"],"locomotion":{"kind":"staticAnchored"},
         "visual":{"kind":"proceduralRig","rigId":"test.mark"}}
    ]
}"##;

fn desktop(id: u32) -> DesktopObservation {
    DesktopObservation {
        topology_epoch: 1,
        monitors: vec![MonitorState {
            id: MonitorInstanceId(id),
            display_key: DisplayKey("display".into()),
            friendly_name: "Primary".into(),
            bounds: DesktopRectPx::new(0, 0, 640, 360),
            work_area: DesktopRectPx::new(0, 0, 640, 320),
            taskbar_rect: Some(DesktopRectPx::new(0, 320, 640, 360)),
            dpi: Dpi { x: 96, y: 96 },
        }],
        ..Default::default()
    }
}

fn tick(world: &mut SimulationWorld, obs: &DesktopObservation, tick_index: u64) {
    world.step(
        FixedTick {
            tick_index,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: obs,
            preferences: &AppPreferences::default(),
            active_scene: &PresetDefinition::cozy_winter().spec,
        },
    );
}

fn world() -> Result<SimulationWorld, String> {
    let mut world = SimulationWorld::new(123);
    world.set_content_registry(Arc::new(ContentRegistry::isolated_pack(PACK)?));
    Ok(world)
}

fn capture(world: &SimulationWorld) -> WorldSnapshot {
    let mut mirror = WorldSnapshotMirror::new(world);
    assert!(world.capture_world_mirror(&mut mirror));
    WorldSnapshot::from_mirror(&mirror, world.content_registry())
}

fn saved_site() -> Result<WorldSnapshot, Box<dyn std::error::Error>> {
    let mut world = world()?;
    tick(&mut world, &desktop(1), 1);
    let monitor = MonitorInstanceId(1);
    let reg = world.registry_arc();
    let part = reg.compiled_for("test.piece").ok_or("part")?;
    let def = reg.compiled_for("test.root").ok_or("root")?;
    let arena = world.world_arena.entities_mut();
    let piece = arena.spawn_instance(part, monitor, 1, EntityFlags::FROM_PARENT);
    arena.insert_entity(piece.clone()).ok_or("transient")?;
    let first = arena.insert_entity(piece.clone()).ok_or("first")?;
    let window = WindowInstanceId {
        token: 12345,
        generation: 98,
    };
    let mut root = arena.spawn_instance(def, monitor, 1, EntityFlags::NONE);
    root.anchor = Anchor::Surface {
        surface: SurfaceRef::WindowTop(window),
        offset_x: 42.0,
    };
    root.kin.pos = [236.0, 170.0];
    root.kin.facing_right = false;
    root.genome.size_mul = 1.25;
    root.life = LifeState {
        stage: 1,
        stage_t: 11.25,
        hp: 17.0,
        charges: 3,
        charge_t: 0.75,
        age_sec: 88.5,
        ttl: None,
    };
    root.rng = SplitMix64::from_raw_state(u64::MAX - 42);
    root.tags
        .insert_tag(reg.tags().lookup("piece").ok_or("tag")?);
    root.assembly.filled = PartMask([5, 0, 0, 0]);
    let host = arena.insert_entity(root).ok_or("host")?;
    let last = arena.insert_entity(piece).ok_or("last")?;
    for (id, index) in [(first, 0), (last, 2)] {
        let part = arena.get_mut(id).ok_or("child")?;
        part.anchor = Anchor::Socket {
            host,
            socket: index,
        };
        part.assembly.parent = Some(host);
        part.assembly.parent_part = index;
    }
    let medium = reg.medium_id_for("test.layer").ok_or("medium")?;
    for surface in [
        SurfaceKey::Taskbar { monitor },
        SurfaceKey::Window { id: window },
    ] {
        world.world_arena.cover.seed(
            (monitor, surface, medium),
            WorldPointPx { x: 0.0, y: 320.0 },
            640.,
            5.5,
        );
    }
    let snapshot = capture(&world);
    assert_eq!(snapshot.entities.len(), 3);
    assert_eq!(snapshot.entities[0].assembly.parent, Some(1));
    assert_eq!(snapshot.cover.len(), 1);
    assert_eq!(snapshot.cover[0].heights, vec![5.5; 160]);
    let json = serde_json::to_string(&snapshot)?;
    assert!(!json.contains("generation"));
    assert!(!json.contains("token"));
    Ok(serde_json::from_str(&json)?)
}

fn check_site(world: &SimulationWorld) -> TestResult {
    let arena = world.world_arena().entities();
    assert_eq!(arena.len(), 3);
    let (host, root) = arena
        .iter()
        .find(|(_, e)| e.is_persistent())
        .ok_or("no root")?;
    assert_eq!(root.assembly.filled, PartMask([5, 0, 0, 0]));
    assert_eq!(
        (root.life.stage, root.life.charges, root.life.hp),
        (1, 3, 17.0)
    );
    assert!(!root.kin.facing_right);
    assert_eq!(root.genome.size_mul, 1.25);
    for slot in [0, 2] {
        assert!(arena.iter().any(|(_, e)| e.assembly.parent == Some(host)
            && e.assembly.parent_part == slot
            && e.anchor == Anchor::Socket { host, socket: slot }));
    }
    Ok(())
}

#[test]
fn restores_partial_blueprint_in_new_slots_and_resumes_without_duplicates() -> TestResult {
    let snapshot = saved_site()?;
    let mut next = world()?;
    let obs = desktop(81);
    tick(&mut next, &obs, 1);
    assert_eq!(
        next.restore_world_snapshot(&snapshot),
        RestoreReport::Restored {
            entities: 3,
            cover: 1
        }
    );
    check_site(&next)?;
    let again = capture(&next);
    let root = &again.entities[0];
    assert_eq!(root.anchor, SavedAnchor::TaskbarTop);
    assert_eq!((root.x_dip, root.y_dip), (236.0, 320.0));
    assert_eq!(
        (root.stage_time, root.charge_time, root.age_sec),
        (11.25, 0.75, 88.5)
    );
    assert_eq!(root.rng, u64::MAX - 42);
    assert_eq!(root.tags, snapshot.entities[1].tags);
    assert_eq!(again.cover, snapshot.cover);
    for t in 2..=90 {
        tick(&mut next, &obs, t);
        check_site(&next)?;
    }
    let later = capture(&next);
    assert!(later.entities[0].stage_time > root.stage_time);
    assert_eq!(later.cover, snapshot.cover);
    Ok(())
}

#[test]
fn first_real_desktop_restores_on_primary_if_saved_monitor_disconnected() -> TestResult {
    let snapshot = saved_site()?;
    let mut next = world()?;
    next.queue_world_snapshot(snapshot);
    tick(&mut next, &DesktopObservation::default(), 1);
    let mut obs = desktop(3);
    let mon = &mut obs.monitors[0];
    mon.bounds.right = 180;
    mon.work_area = mon.bounds;
    mon.taskbar_rect = None;
    mon.display_key = DisplayKey("replacement".into());
    let mut other = desktop(4).monitors.remove(0);
    other.bounds = DesktopRectPx::new(-640, 0, 0, 360);
    other.display_key = DisplayKey("secondary".into());
    obs.monitors.insert(0, other);
    tick(&mut next, &obs, 2);
    check_site(&next)?;
    let root = &capture(&next).entities[0];
    assert_eq!(root.monitor_key, DisplayKey("replacement".into()));
    assert_eq!(root.anchor, SavedAnchor::ScreenBottom);
    assert_eq!((root.x_dip, root.y_dip), (179.0, 360.0));
    Ok(())
}

#[test]
fn restored_sites_survive_sharing_a_monitor_after_disconnect() -> TestResult {
    let mut snapshot = saved_site()?;
    let mut disconnected = snapshot.entities.clone();
    for saved in &mut disconnected {
        saved.monitor_key = DisplayKey("disconnected".into());
        saved.x_dip += 100.0;
        if let Some(parent) = &mut saved.assembly.parent {
            *parent += 3;
        }
        if let SavedAnchor::Socket { host, .. } = &mut saved.anchor {
            *host += 3;
        }
    }
    snapshot.entities.extend(disconnected);
    let mut next = world()?;
    next.queue_world_snapshot(snapshot);
    let obs = desktop(11);
    for t in 1..=35 {
        tick(&mut next, &obs, t);
        let live = next.world_arena().entities();
        assert_eq!(live.len(), 6);
        for (host, root) in live.iter().filter(|(_, ent)| ent.is_persistent()) {
            assert_eq!(root.assembly.filled, PartMask([5, 0, 0, 0]));
            assert_eq!(
                live.iter()
                    .filter(|(_, e)| e.assembly.parent == Some(host))
                    .count(),
                2
            );
        }
    }
    Ok(())
}

#[test]
fn exclusive_pack_restore_waits_for_preferences_and_display_identity() -> TestResult {
    let mut snapshot = saved_site()?;
    snapshot.exclusive_world_pack_id = Some("test.site".into());
    let raw = PACK.replace(
        "\"schemaVersion\":3",
        "\"schemaVersion\":3,\"kind\":\"world\"",
    );
    let mut next = SimulationWorld::new(1);
    next.set_content_registry(Arc::new(ContentRegistry::isolated_pack(&raw)?));
    assert_eq!(
        next.restore_world_snapshot(&snapshot),
        RestoreReport::Queued
    );
    next.step(
        FixedTick {
            tick_index: 1,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &desktop(1),
            preferences: &AppPreferences {
                exclusive_world_pack_id: snapshot.exclusive_world_pack_id.clone(),
                ..Default::default()
            },
            active_scene: &PresetDefinition::cozy_winter().spec,
        },
    );
    check_site(&next)?;
    let again = capture(&next);
    assert_eq!(
        again.exclusive_world_pack_id,
        snapshot.exclusive_world_pack_id
    );
    assert_eq!(again.packs, snapshot.packs);
    snapshot.exclusive_world_pack_id = None;
    assert_eq!(
        next.restore_world_snapshot(&snapshot),
        RestoreReport::PackMismatch
    );
    Ok(())
}

#[test]
fn corrupt_patrolling_walker_is_rejected_before_stepping() -> TestResult {
    let mut pack: serde_json::Value = serde_json::from_str(PACK)?;
    pack["entities"] = serde_json::json!([{
        "id":"test.walker", "category":"groundCritter", "names":{"en":"walker","ru":"walker"},
        "flags":{"persistent":true},
        "spawn":{"count":0},
        "locomotion":{"kind":"walker","walkSpeedDipS":45,"runSpeedDipS":90},
        "behaviors":[{"id":"patrol","priority":10,"cooldownSec":0.5,"maxDurationSec":20,
            "when":{"kind":"always"},"action":{"kind":"patrol","waypoints":"surface"}}],
        "visual":{"kind":"proceduralRig","rigId":"test.mark"}
    }]);
    let mut world = SimulationWorld::new(123);
    world.set_content_registry(Arc::new(ContentRegistry::isolated_pack(&pack.to_string())?));
    let obs = desktop(1);
    tick(&mut world, &obs, 1);
    let registry = world.registry_arc();
    let def = registry.compiled_for("test.walker").ok_or("walker")?;
    let arena = world.world_arena.entities_mut();
    let monitor = MonitorInstanceId(1);
    let mut walker = arena.spawn_instance(def, monitor, 1, EntityFlags::NONE);
    walker.anchor = Anchor::Surface {
        surface: SurfaceRef::TaskbarTop(monitor),
        offset_x: 320.0,
    };
    walker.kin.pos = [320.0, 320.0];
    arena.insert_entity(walker).ok_or("spawn walker")?;
    let snapshot = capture(&world);
    assert_eq!(snapshot.entities.len(), 1);
    snapshot.validate()?;
    for (field, value) in [
        ("tempoMul", -1.0),
        ("tempoMul", 8.1),
        ("scale", 0.05),
        ("scale", 8.1),
    ] {
        let mut json = serde_json::to_value(&snapshot)?;
        json["entities"][0][field] = value.into();
        let corrupt = serde_json::from_value(json)?;
        let report = world.restore_world_snapshot(&corrupt);
        let next = world.ticks_simulated() + 1;
        tick(&mut world, &obs, next);
        assert!(matches!(report, RestoreReport::Invalid(_)));
    }
    Ok(())
}

#[test]
fn rejects_duplicate_parts_unfilled_slots_and_cyclic_anchors() -> TestResult {
    let mut snapshot = saved_site()?;
    snapshot.entities.push(snapshot.entities[0].clone());
    assert!(snapshot.validate().is_err());
    snapshot.entities.pop();
    snapshot.entities[1].assembly.filled[0] = 4;
    assert!(snapshot.validate().is_err());
    snapshot.entities[1].assembly.filled[0] = 5;
    snapshot.entities[1].anchor = SavedAnchor::Socket { host: 0, socket: 0 };
    assert!(snapshot.validate().is_err());
    Ok(())
}

#[test]
fn dropped_part_only_clears_its_slot_and_missing_root_leaves_no_orphans() -> TestResult {
    let mut snapshot = saved_site()?;
    let mut next = world()?;
    tick(&mut next, &desktop(2), 1);
    snapshot.entities[0].entity_id = "test.removed".into();
    assert_eq!(
        next.restore_world_snapshot(&snapshot),
        RestoreReport::Restored {
            entities: 2,
            cover: 1
        }
    );
    let again = capture(&next);
    assert_eq!(again.entities[0].assembly.filled, [4, 0, 0, 0]);
    assert_eq!(again.entities[1].assembly.parent, Some(0));
    snapshot.entities[1].entity_id = "test.removed".into();
    assert_eq!(
        next.restore_world_snapshot(&snapshot),
        RestoreReport::Restored {
            entities: 0,
            cover: 1
        }
    );
    Ok(())
}

#[test]
fn refuses_changed_pack_set_version_schema_and_malformed_data() -> TestResult {
    let snapshot = saved_site()?;
    let mut next = world()?;
    tick(&mut next, &desktop(1), 1);
    for id in ["test.site", "test.unknown"] {
        let mut changed = snapshot.clone();
        changed.packs.insert(id.into(), "2".into());
        next.restore_world_snapshot(&snapshot);
        assert_eq!(
            next.restore_world_snapshot(&changed),
            RestoreReport::PackMismatch
        );
        assert_eq!(next.world_arena().live_entity_count(), 0);
        assert!(capture(&next).cover.is_empty());
    }
    let mut changed = snapshot.clone();
    changed.schema_version = 2;
    assert!(matches!(
        next.restore_world_snapshot(&changed),
        RestoreReport::Invalid(_)
    ));
    changed.schema_version = 1;
    changed.entities[1].assembly.parent = Some(0);
    assert!(matches!(
        next.restore_world_snapshot(&changed),
        RestoreReport::Invalid(_)
    ));
    assert!(serde_json::from_slice::<WorldSnapshot>(b"{broken").is_err());
    Ok(())
}

#[test]
fn preference_is_omitted_at_default_and_round_trips_when_disabled() -> TestResult {
    let mut prefs = AppPreferences::default();
    let defaults = serde_json::to_value(&prefs)?;
    assert!(defaults.get("persistWorld").is_none());
    assert!(serde_json::from_value::<AppPreferences>(defaults)?.persist_world);
    prefs.persist_world = false;
    let disabled = serde_json::to_value(&prefs)?;
    assert_eq!(disabled["persistWorld"], false);
    assert!(!serde_json::from_value::<AppPreferences>(disabled)?.persist_world);
    Ok(())
}

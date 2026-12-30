use crate::simulation::SimulationWorld;
use crate::world::entity::ConstructionMotion;
use crate::world::{Anchor, EntityInstance, EntityInstanceId, LocomotionState, SurfaceRef};
use crate::{EntityVisual, MonitorFrame, MonitorInstanceId, WindowInstanceId};

pub(super) fn visuals<'a>(
    frame: &'a MonitorFrame,
    prefix: &'a str,
) -> impl Iterator<Item = &'a EntityVisual> {
    frame
        .entities
        .iter()
        .filter(move |e| e.entity_id.starts_with(prefix))
}

pub(super) fn instances<'a>(
    world: &'a SimulationWorld,
    prefix: &'a str,
) -> impl Iterator<Item = &'a EntityInstance> {
    world
        .world_arena()
        .entities()
        .iter()
        .map(|(_, e)| e)
        .filter(move |e| {
            world
                .content_registry()
                .entity_by_id(e.def)
                .is_some_and(|d| d.id.starts_with(prefix))
        })
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Progress {
    Scattered,
    GatheringBalls,
    WaitingForParts,
    WaitingForHat,
    Complete,
}

pub(super) fn progress(world: &SimulationWorld) -> Option<Progress> {
    let host = instances(world, "prop.snowman").find(|e| !e.is_respawning())?;
    Some(match host.assembly.filled.count() {
        7 => Progress::Complete,
        6 => Progress::WaitingForHat,
        _ if host.life.stage >= 3 => Progress::WaitingForParts,
        _ if host.assembly_settle() > 0.0 => Progress::Scattered,
        _ => Progress::GatheringBalls,
    })
}

fn insert(world: &mut SimulationWorld, name: &str, pos: [f32; 2]) -> EntityInstanceId {
    let def = world
        .content_registry
        .compiled_for(name)
        .unwrap_or_else(|| panic!("missing {name}"));
    let arena = world.world_arena.entities_mut();
    let entity = arena.spawn_instance(
        def,
        MonitorInstanceId(1),
        world.seed,
        crate::world::EntityFlags::FROM_PARENT,
    );
    let id = arena
        .insert_entity(entity)
        .unwrap_or_else(|| panic!("fixture arena full"));
    let entry = arena
        .get_mut(id)
        .unwrap_or_else(|| panic!("missing fixture entity"));
    entry.kin.pos = pos;
    id
}

fn instance_mut(world: &mut SimulationWorld, id: EntityInstanceId) -> &mut EntityInstance {
    world
        .world_arena
        .entities_mut()
        .get_mut(id)
        .unwrap_or_else(|| panic!("stale fixture handle"))
}

pub(super) fn seed_part(
    world: &mut SimulationWorld,
    name: &str,
    pos: [f32; 2],
    velocity: [f32; 2],
    resting: bool,
) -> EntityInstanceId {
    let id = insert(world, name, pos);
    let p = instance_mut(world, id);
    p.kin.vel = velocity;
    p.kin.grounded = resting;
    p.loco = LocomotionState::Ballistic { resting, cut: None };
    p.assembly.motion = ConstructionMotion::Loose { fragile: false };
    id
}

const MEMBERS: [&str; 7] = [
    "prop.snowball-large",
    "prop.snowball-medium",
    "prop.snowball-small",
    "prop.falling-branch",
    "prop.falling-branch",
    "prop.carrot",
    "prop.falling-hat",
];

pub(super) fn seed_assembly(
    world: &mut SimulationWorld,
    x: f32,
    offset: f32,
    count: usize,
) -> EntityInstanceId {
    let host = insert(world, "prop.snowman", [x, 320.0]);
    let e = instance_mut(world, host);
    e.anchor = Anchor::Surface {
        surface: SurfaceRef::WindowTop(WindowInstanceId {
            token: 1,
            generation: 1,
        }),
        offset_x: offset,
    };
    e.assembly.motion = ConstructionMotion::Building;
    e.life.stage = if count == 7 { 4 } else { count.min(3) as u8 };
    for (i, name) in MEMBERS.iter().take(count).enumerate() {
        let id = seed_part(world, name, [x, 320.0], [0.0; 2], false);
        let part = instance_mut(world, id);
        part.anchor = Anchor::Socket {
            host,
            socket: i as u8,
        };
        part.assembly.parent = Some(host);
        part.assembly.parent_part = i as u8;
        part.assembly.motion = ConstructionMotion::Attached;
        instance_mut(world, host).assembly.filled.insert(i);
    }
    host
}

pub(super) fn seed_rolling(
    world: &mut SimulationWorld,
    host: EntityInstanceId,
    index: usize,
    offset: f32,
    climb: f32,
    rotation: f32,
) {
    let id = seed_part(
        world,
        MEMBERS[index],
        [200.0 + offset, 320.0],
        [0.0; 2],
        false,
    );
    let p = instance_mut(world, id);
    p.kin.rotation_rad = rotation;
    p.assembly.parent = Some(host);
    p.assembly.parent_part = index as u8;
    p.anchor = Anchor::Surface {
        surface: SurfaceRef::WindowTop(WindowInstanceId {
            token: 1,
            generation: 1,
        }),
        offset_x: offset,
    };
    p.assembly.motion = if climb > 0.0 {
        ConstructionMotion::Climbing
    } else {
        ConstructionMotion::Rolling
    };
    p.life.stage_t = climb * 0.85;
}

fn advance(
    world: &mut SimulationWorld,
    scene: &crate::EditablePreset,
    obs: &crate::DesktopObservation,
    tick: u64,
) -> Vec<MonitorFrame> {
    world.step(
        crate::FixedTick {
            tick_index: tick,
            dt_sec: crate::FixedTick::HZ_60,
        },
        &crate::SimInput {
            observation: obs,
            preferences: &crate::AppPreferences::default(),
            active_scene: scene,
        },
    )
}

fn ledge_scene() -> (crate::EditablePreset, crate::DesktopObservation) {
    let mut scene = crate::PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = false;
    let obs = crate::DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![super::make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![super::make_win(
            1,
            crate::DesktopRectPx::new(200, 320, 760, 680),
            true,
        )],
        cursor: None,
    };
    (scene, obs)
}

#[test]
fn window_impulse_detaches_only_parts_whose_strength_it_exceeds() {
    let (scene, mut obs) = ledge_scene();
    let mut world = SimulationWorld::new(732);
    advance(&mut world, &scene, &obs, 1);
    let id = seed_assembly(&mut world, 440.0, 240.0, 7);
    let rect = &mut obs.windows_front_to_back[0].geometry.visible_frame;
    rect.left += 16;
    rect.right += 16;
    let f = advance(&mut world, &scene, &obs, 2);
    assert_eq!(visuals(&f[0], "prop.falling-hat").count(), 1);
    assert_eq!(visuals(&f[0], "prop.snowball-").count(), 0);
    let host = world
        .world_arena
        .entities()
        .get(id)
        .unwrap_or_else(|| panic!("missing assembly"));
    assert_eq!(host.assembly.filled.count(), 6);
    assert!(!host.assembly.filled.contains(6));
}

#[test]
fn cursor_swipe_through_a_joint_releases_the_part() {
    let (scene, mut obs) = ledge_scene();
    let mut world = SimulationWorld::new(733);
    obs.cursor = Some(crate::CursorSample {
        pos: crate::DesktopPointPx { x: 400, y: 281 },
        observed_ms: 0,
    });
    advance(&mut world, &scene, &obs, 1);
    let id = seed_assembly(&mut world, 440.0, 240.0, 7);
    obs.cursor = Some(crate::CursorSample {
        pos: crate::DesktopPointPx { x: 480, y: 281 },
        observed_ms: 17,
    });
    let f = advance(&mut world, &scene, &obs, 2);
    let host = world
        .world_arena
        .entities()
        .get(id)
        .unwrap_or_else(|| panic!("missing assembly"));
    assert!(!host.assembly.filled.contains(6));
    assert!(host.assembly.filled.contains(0));
    assert_eq!(visuals(&f[0], "prop.falling-hat").count(), 1);
}

#[test]
fn paused_monitor_preserves_falling_parts_and_their_timers() {
    let (scene, mut obs) = ledge_scene();
    let mut world = SimulationWorld::new(734);
    obs.monitors.push(super::make_monitor(2, "M2", 1920));
    let ids = ["prop.falling-hat", "prop.falling-branch"]
        .map(|name| seed_part(&mut world, name, [400.0, 200.0], [3.0, 25.0], false));
    advance(&mut world, &scene, &obs, 1);
    let states = ids.map(|id| {
        world
            .world_arena
            .entities()
            .get(id)
            .cloned()
            .unwrap_or_else(|| panic!("missing part"))
    });
    obs.windows_front_to_back
        .insert(0, super::make_win(9, obs.monitors[0].bounds, true));
    for tick in 2..62 {
        let f = advance(&mut world, &scene, &obs, tick);
        assert!(f[0].clear_surface && !f[1].clear_surface);
    }
    for (id, before) in ids.into_iter().zip(&states) {
        assert_eq!(world.world_arena.entities().get(id), Some(before));
    }
    obs.windows_front_to_back.remove(0);
    let f = advance(&mut world, &scene, &obs, 62);
    for (name, before) in ["prop.falling-hat", "prop.falling-branch"]
        .into_iter()
        .zip(states)
    {
        let part = visuals(&f[0], name)
            .next()
            .unwrap_or_else(|| panic!("missing resumed {name}"));
        assert!(part.pos.y > before.kin.pos[1] && part.pos.y < before.kin.pos[1] + 1.0);
    }
}

#[test]
fn full_arena_evicts_oldest_loose_parts_and_survivors_land() {
    let (mut scene, mut obs) = ledge_scene();
    scene.category_selections = crate::world::EntityCategory::ALL
        .into_iter()
        .filter(|&cat| cat != crate::world::EntityCategory::Part)
        .map(|cat| (cat, crate::world::CategorySelection::Disabled))
        .collect();
    obs.windows_front_to_back.clear();
    let mut world = SimulationWorld::new(735);
    world.world_arena.set_entity_capacity(32);
    let ids = fill_and_overflow(&mut world);
    let arena = world.world_arena.entities();
    assert_eq!(arena.len(), 32);
    assert_eq!(arena.capacity(), 32);
    assert!(ids[..8].iter().all(|&id| arena.get(id).is_none()));
    assert!(ids[8..].iter().all(|&id| arena.get(id).is_some()));
    for tick in 1..=180 {
        advance(&mut world, &scene, &obs, tick);
    }
    for &id in &ids[8..] {
        let part = world
            .world_arena
            .entities()
            .get(id)
            .unwrap_or_else(|| panic!("lost surviving part"));
        assert!(matches!(
            part.loco,
            LocomotionState::Ballistic { resting: true, .. }
        ));
        assert!((part.kin.pos[1] - 1037.5).abs() < 0.01);
    }
    for (index, &id) in ids.iter().enumerate().skip(8) {
        if index % 10 != 9 {
            world.world_arena.entities_mut().remove(id);
        }
    }
    assert_eq!(instances(&world, "prop.falling-branch").count(), 4);
}

fn fill_and_overflow(world: &mut SimulationWorld) -> Vec<EntityInstanceId> {
    let mut ids = Vec::new();
    for i in 0..40 {
        let arena = world.world_arena.entities_mut();
        if arena.len() == arena.capacity() {
            assert!(crate::world::systems::system_ctx::try_evict_one_cleanly(
                arena
            ));
        }
        let id = seed_part(
            world,
            "prop.falling-branch",
            [100.0, 900.0],
            [18.0, -30.0],
            false,
        );
        instance_mut(world, id).life.age_sec = f64::from(40 - i) / 60.0;
        ids.push(id);
    }
    ids
}

#[test]
fn shrinking_the_arena_removes_evicted_parts_from_the_assembly_mask() {
    let mut world = SimulationWorld::new(736);
    for _ in 0..12 {
        insert(&mut world, "global.sparrow", [0.0; 2]);
    }
    let id = seed_assembly(&mut world, 440.0, 240.0, 7);
    world.world_arena.set_entity_capacity(16);
    let arena = world.world_arena.entities();
    let host = arena.get(id).unwrap_or_else(|| panic!("missing host"));
    let physical: Vec<_> = arena
        .iter()
        .filter(|(_, part)| part.assembly.parent == Some(id))
        .map(|(_, part)| part.assembly.parent_part)
        .collect();
    assert_eq!(physical.len(), 3);
    assert_eq!(host.assembly.filled.count(), 3);
    assert!(
        physical
            .iter()
            .all(|&part| host.assembly.filled.contains(usize::from(part)))
    );
}

use super::*;

fn assert_debris_persists_without_snowplow(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    for t in 1..=1500u64 {
        step_once(world, t, obs, prefs, scene);
    }
    assert_eq!(
        instances(world, "prop.falling-hat").count(),
        1,
        "resting hat must never auto-disappear"
    );
    assert!(instances(world, "prop.falling-hat").any(|e| matches!(
        e.loco,
        crate::world::LocomotionState::Ballistic { resting: true, .. }
    )));
    assert_eq!(
        instances(world, "prop.falling-branch").count(),
        1,
        "resting branch must land on taskbar and never auto-disappear"
    );
    assert!(instances(world, "prop.falling-branch").any(|e| matches!(
        e.loco,
        crate::world::LocomotionState::Ballistic { resting: true, .. }
    )));
}

fn assert_snowplow_flings_resting_debris(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    let mut saw_hat_flung = false;
    let mut saw_branch_flung = false;
    for t in 1501..=2200u64 {
        step_once(world, t, obs, prefs, scene);
        if instances(world, "prop.falling-hat")
            .any(|h| h.assembly.motion == ConstructionMotion::Swept)
        {
            saw_hat_flung = true;
        }
        if instances(world, "prop.falling-branch")
            .any(|b| b.assembly.motion == ConstructionMotion::Swept)
        {
            saw_branch_flung = true;
        }
    }
    assert!(
        saw_hat_flung,
        "snowplow must fling resting hat over taskbar"
    );
    assert!(
        saw_branch_flung,
        "snowplow must fling resting branch over taskbar"
    );
    assert!(
        instances(world, "prop.falling-hat").next().is_none()
            && instances(world, "prop.falling-branch").next().is_none(),
        "both flung hat and branch must exit cleanly below screen bottom"
    );
}

#[test]
fn v063_resting_hat_and_branch_persist_past_20s_until_snowplow_sweeps_both_over_taskbar() {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.snowman_builder = true;
    scene.layers.taskbar_cleaner = false;
    let prefs = AppPreferences::default();

    let mon = make_monitor(1, "M1", 0);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let mut world = SimulationWorld::new(631);
    seed_part(
        &mut world,
        "prop.falling-hat",
        [420.0, 900.0],
        [0.0, 90.0],
        false,
    );
    seed_part(
        &mut world,
        "prop.falling-branch",
        [520.0, 900.0],
        [0.0, 90.0],
        false,
    );

    assert_debris_persists_without_snowplow(&mut world, &obs, &prefs, &scene);
    scene.layers.taskbar_cleaner = true;
    assert_snowplow_flings_resting_debris(&mut world, &obs, &prefs, &scene);
}

fn seed_midflight_rightward_bird(
    world: &mut SimulationWorld,
    target_win_id: WindowInstanceId,
) -> f32 {
    let mut fl = FlightArc::takeoff(
        WorldPointPx { x: 250.0, y: 300.0 },
        WorldPointPx {
            x: 1300.0,
            y: 300.0,
        },
        95.0,
        0.55,
        245.0,
    );
    fl.progress = 0.45;
    let (p, vx, vy) = fl.eval(fl.progress);
    let Some((_, ent)) = world
        .world_arena_mut()
        .entities_mut()
        .iter_mut()
        .find(|(_, e)| matches!(e.loco, crate::world::LocomotionState::Perching(_)))
    else {
        panic!("expected an arena percher")
    };
    ent.kin.pos = [p.x, p.y];
    ent.kin.vel = [vx, vy];
    if let crate::world::LocomotionState::Perching(motion) = &mut ent.loco {
        motion.window_id = target_win_id;
        motion.offset_x = 200.0;
        motion.flight = Some(fl);
    }
    assert!(
        vx > 120.0,
        "expected rightward velocity > 120 px/s, got {vx}"
    );
    vx
}

fn assert_curved_turn_lands_on_target(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    let mut turned_left = false;
    let mut landed = false;
    for t in 3..=400u64 {
        step_once(world, t, obs, prefs, scene);
        if super::super::current_flight(world).is_some() {
            if super::super::first_percher(world).kin.vel[0] < -40.0 {
                turned_left = true;
            }
        } else {
            landed = true;
            break;
        }
    }
    assert!(turned_left, "bird must bank smoothly into leftward flight");
    assert!(
        landed,
        "bird must complete curved U-turn and land on win_left"
    );
}

#[test]
fn v063_midair_flight_retarget_preserves_c1_velocity_for_smooth_curved_turn() {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.layers.titmouse_at_cursor = true;
    scene.layers.snowman_builder = false;
    let prefs = AppPreferences::default();

    let mon = make_monitor(1, "M1", 0);
    let win_left = make_win(1, DesktopRectPx::new(100, 300, 420, 620), false);
    let win_right = make_win(2, DesktopRectPx::new(1100, 300, 1500, 620), true);

    let mut world = SimulationWorld::new(632);
    let obs_both = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win_right.clone(), win_left.clone()],
        cursor: None,
    };
    step_once(&mut world, 1, &obs_both, &prefs, &scene);
    let vx_before = seed_midflight_rightward_bird(&mut world, win_right.id);

    let obs_left_only = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win_left],
        cursor: None,
    };
    step_once(&mut world, 2, &obs_left_only, &prefs, &scene);
    assert!(
        super::super::current_flight(&world).is_some(),
        "bird must stay in curved retarget flight"
    );
    let vx_after_1 = super::super::first_percher(&world).kin.vel[0];
    assert!(
        vx_after_1 > 0.0,
        "C1 Bezier retarget must NOT snap horizontal velocity negative on tick 1 (before={vx_before}, after={vx_after_1})"
    );
    assert_curved_turn_lands_on_target(&mut world, &obs_left_only, &prefs, &scene);
}

pub(super) fn register_test_kookaburra_pack(world: &mut SimulationWorld) {
    let custom_pack = ContentRegistry::parse_pack_v3_json(
        r##"{
          "schemaVersion": 3,
          "packId": "user-au-pack",
          "names": {"en": "Australia", "ru": "Австралия"},
          "version": "1.0.0",
          "regions": ["AU"],
          "seasons": ["winter"],
          "rigs": [{
            "id": "custom.kookaburra.rig",
            "defaultPalette": {"breast": "#F4EFE6", "wingBar": "#8CC6E8"},
            "bones": [{"name": "body", "pivot": [0, 0], "shapes": [
              {"shape": "ellipse", "cx": 0, "cy": -8, "rx": 10, "ry": 7, "colorSlot": "breast"},
              {"shape": "ellipse", "cx": -3, "cy": -8, "rx": 6, "ry": 3, "colorSlot": "wingBar"}
            ]}]
          }],
          "entities": [{
            "id": "custom.kookaburra",
            "names": {"en": "Kookaburra", "ru": "Кукабарра"},
            "regionLabels": {"en": "Australia", "ru": "Австралия"},
            "regions": ["AU"],
            "seasons": ["winter"],
            "category": "bird",
            "tags": ["bird", "songbird", "flocking"],
            "sizeDip": [28, 22], "scaleRange": [0.94, 1.06], "zLayer": 10,
            "spawn": {"count": 1, "seasons": ["winter"]},
            "locomotion": {"kind": "percher", "hopSpeedDipS": 110, "flightSpeedDipS": 210, "canClingVertical": false, "affectedByWind": 0.75},
            "visual": {"kind": "proceduralRig", "rigId": "custom.kookaburra.rig"}
          }]
        }"##,
    )
    .expect("valid external pack");
    let mut warnings = Vec::new();
    let registry = ContentRegistry::build_from_packs(vec![custom_pack], None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    world.set_content_registry(Arc::new(registry));
}

#[test]
fn regional_percher_uses_tree_socket_and_respects_empty_manual_roster() {
    use crate::world::{Anchor, CategorySelection, EntityCategory, SocketKind};

    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = true;
    scene.layers.spruce_tree = true;
    scene.holiday_policy = crate::config::HolidayPolicy::AlwaysOn;
    scene.bird_count = 1;
    scene.enabled_creatures = vec!["eurasia.bullfinch".into()];
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(120, 260, 600, 720), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(707);
    let prefs = AppPreferences::default();
    let mut tick = 0;
    let docked = (0..900).any(|_| {
        tick += 1;
        step_once(&mut world, tick, &obs, &prefs, &scene);
        let arena = world.world_arena().entities();
        arena.iter().any(|(_, guest)| {
            let Anchor::Socket { host, socket } = guest.anchor else {
                return false;
            };
            world
                .content_registry()
                .entity_by_id(guest.def)
                .is_some_and(|e| e.id == "eurasia.bullfinch")
                && arena
                    .get(host)
                    .and_then(|host| world.content_registry().entity_by_id(host.def))
                    .and_then(|host| host.sockets.get(usize::from(socket)))
                    .is_some_and(|definition| definition.kind == SocketKind::Perch)
        })
    });
    assert!(
        docked,
        "the native flock member must reach an authored perch socket"
    );
    for ids in [vec![], vec!["unknown.creature".into()]] {
        scene
            .category_selections
            .insert(EntityCategory::Bird, CategorySelection::Only { ids });
        tick += 1;
        let frames = step_once(&mut world, tick, &obs, &prefs, &scene);
        assert!(
            frames[0]
                .entities
                .iter()
                .all(|e| e.category != EntityCategory::Bird)
        );
    }
}

pub(super) fn assert_has_live_visual(visual: &EntityVisualKind) {
    assert!(
        matches!(
            visual,
            EntityVisualKind::Rig { .. } | EntityVisualKind::Sprite { atlas: Some(_), .. }
        ),
        "selected pack bird must render its visual"
    );
}

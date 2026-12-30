use super::*;

fn lifecycle_blueprint_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-lifecycle-bp",
      "version": "1.0.0",
      "names": {"en": "Lifecycle & Blueprint Pack", "ru": "Жизненный цикл и чертёж"},
      "rigs": [{
        "id": "custom.totem.rig",
        "defaultPalette": { "stone": "#CED4DA" },
        "bones": [{
          "name": "base",
          "pivot": [0.0, -10.0],
          "shapes": [{ "shape": "ellipse", "cx": 0.0, "cy": 0.0, "rx": 8.0, "ry": 8.0, "colorSlot": "stone" }]
        }]
      }],
      "blueprints": [{
        "id": "custom.totem.bp",
        "cascade": true,
        "parts": [{
          "id": "crown",
          "acceptsTags": ["part:totem-crown"],
          "socket": { "id": "crown_pin", "kind": "attachPart", "offsetDip": [0.0, -16.0], "capacity": 1 },
          "strength": 180.0,
          "required": true
        }]
      }],
      "entities": [
        {
          "id": "custom.totem-base",
          "category": "flora",
          "names": {"en": "Totem Base", "ru": "Тотем"},
          "seasons": ["summer"],
          "tags": ["bp:totem"],
          "flags": { "persistent": true },
          "blueprint": "custom.totem.bp",
          "spawn": { "count": 1, "surfaces": { "windowTop": 1.0 } },
          "locomotion": { "kind": "staticAnchored" },
          "lifecycle": {
            "charges": { "max": 2, "regrowSec": 0.2 },
            "stages": [
              {
                "id": "dormant",
                "minSec": 0.05,
                "tagsAdd": ["stage:dormant"],
                "next": [{ "to": "awake", "when": { "kind": "assemblyComplete" } }]
              },
              {
                "id": "awake",
                "minSec": 0.05,
                "tagsAdd": ["stage:awake"],
                "tagsRemove": ["stage:dormant"]
              }
            ]
          },
          "behaviors": [{
            "id": "pull-crown",
            "priority": 140,
            "cooldownSec": 0.2,
            "when": { "kind": "nearEntityWithTag", "tag": "part:totem-crown", "radiusDip": 1800.0 },
            "action": { "kind": "selfAssemble", "partTags": ["part:totem-crown"], "searchRadiusDip": 1800.0 }
          }],
          "visual": { "kind": "proceduralRig", "rigId": "custom.totem.rig" }
        },
        {
          "id": "custom.totem-crown",
          "category": "prop",
          "names": {"en": "Totem Crown", "ru": "Венец"},
          "seasons": ["summer"],
          "tags": ["part:totem-crown"],
          "spawn": { "count": 1, "surfaces": { "windowTop": 1.0 } },
          "locomotion": { "kind": "ballistic", "gravityDipS2": 460.0, "restOnSurface": true },
          "visual": { "kind": "proceduralRig", "rigId": "custom.totem.rig" }
        }
      ]
    }"##
}

#[test]
fn step6_lifecycle_stage_assembly_window_impulse_detach_and_persistence() {
    let reg = load_temp_v3_pack("lifecycle_bp", lifecycle_blueprint_pack_json());
    let mut world = SimulationWorld::new(6007);
    world.set_content_registry(Arc::clone(&reg));
    let prefs = AppPreferences::default();
    let mut scene = make_isolated_summer_scene();
    scene.category_selections.insert(
        EntityCategory::Flora,
        CategorySelection::Only {
            ids: vec!["custom.totem-base".into()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::Prop,
        CategorySelection::Only {
            ids: vec!["custom.totem-crown".into()],
        },
    );
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: vec![make_window(1, DesktopRectPx::new(200, 180, 760, 560))],
        cursor: None,
    };

    for t in 1..=10u64 {
        let _ = step_world(&mut world, t, 0.04, &obs, &prefs, &scene);
    }
    let Some(awake_tid) = reg.tags().lookup("stage:awake") else {
        panic!("awake tag must be interned");
    };
    let Some(base_def) = reg.def_id_for("custom.totem-base") else {
        panic!("base def must exist");
    };
    assert_eq!(
        count_entities_with_tag(&world, base_def, awake_tid),
        1,
        "selfAssemble + assemblyComplete must advance totem lifecycle stage to awake"
    );

    obs.seq = 2;
    obs.windows_front_to_back[0].geometry.visible_frame = DesktopRectPx::new(360, 180, 920, 560);
    let _ = step_world(&mut world, 11, FixedTick::HZ_60, &obs, &prefs, &scene);
    let filled_after_jerk = world
        .world_arena()
        .entities()
        .iter()
        .find_map(|(_, e)| (e.def == base_def).then_some(e.assembly.filled.count()));
    assert_eq!(
        filled_after_jerk,
        Some(0),
        "window acceleration exceeding part.strength must detach blueprint part to ballistic free-fall"
    );

    for t in 12..=1230u64 {
        let _ = step_world(&mut world, t, 0.05, &obs, &prefs, &scene);
    }
    assert!(world.world_arena().persistence().snapshot_epoch() >= 1);
    assert_eq!(world.world_arena().persistence().records().len(), 1);
}

#[test]
fn ground_and_screen_bottom_entities_never_overlap_docked_taskbar() {
    let mut mon = percher_motion(1, 0, 1280, 720);
    let tb_top = 680.0;
    assert_eq!(
        super::super::system_ctx::monitor_ground_local_y(&mon),
        tb_top
    );
    mon.taskbar_rect = None;
    assert_eq!(
        super::super::system_ctx::monitor_ground_local_y(&mon),
        tb_top
    );
    mon.taskbar_rect = Some(DesktopRectPx::new(0, 680, 1280, 720));

    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, _) = crate::world::ContentRegistry::load_with_dir(&packs_dir);
    let mut world = SimulationWorld::new(17);
    world.set_content_registry(Arc::new(reg));
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.woodland-hedgehog".into()],
        },
    );
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut saw_hedgehog = false;
    for t in 1..=90u64 {
        let frames = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
        for ent in &frames[0].entities {
            if ent.entity_id.as_ref() == "critter.woodland-hedgehog" {
                saw_hedgehog = true;
                assert!(
                    ent.pos.y <= tb_top + 0.01,
                    "hedgehog dipped onto taskbar: y={} > tb_top={tb_top}",
                    ent.pos.y
                );
            }
        }
    }
    assert!(saw_hedgehog, "woodland hedgehog must spawn above taskbar");
}

#[test]
fn upward_swished_snowflake_reverses_and_falls_down() {
    let mon = percher_motion(1, 0, 1280, 720);
    let mut world = SimulationWorld::new(31);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 100;
    scene.bird_count = 0;
    scene.layers.cursor_wind_wake = true;
    scene.layers.taskbar_cleaner = false;
    scene.layers.snowman_builder = false;
    scene.layers.flora_growth = false;
    for cat in [
        EntityCategory::GroundCritter,
        EntityCategory::Insect,
        EntityCategory::Pet,
        EntityCategory::Vehicle,
    ] {
        scene
            .category_selections
            .insert(cat, CategorySelection::Disabled);
    }
    let prefs = AppPreferences::default();
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    for t in 1..=90u64 {
        let _ = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    for (k, cy) in [520, 440, 360, 280, 200, 120].into_iter().enumerate() {
        obs.seq += 1;
        obs.cursor = Some(crate::geometry::CursorSample {
            pos: crate::geometry::DesktopPointPx { x: 640, y: cy },
            observed_ms: (k as u64) * 16,
        });
        let _ = step_world(
            &mut world,
            91 + k as u64,
            FixedTick::HZ_60,
            &obs,
            &prefs,
            &scene,
        );
    }
    obs.cursor = None;
    let mut last = Vec::new();
    for t in 97..=190u64 {
        obs.seq += 1;
        last = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    let rising = last[0]
        .particles
        .iter()
        .filter(|p| p.velocity[1] < 0.0)
        .count();
    assert_eq!(
        rising, 0,
        "upward-swished snowflakes must smoothly return to falling downward, not fly up forever"
    );
}

#[test]
fn perched_bird_takes_off_when_host_window_is_shaken() {
    let mon = percher_motion(1, 0, 1920, 1080);
    let mut world = SimulationWorld::new(7);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    let prefs = AppPreferences::default();
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_window(1, DesktopRectPx::new(200, 280, 760, 620)),
            make_window(2, DesktopRectPx::new(960, 340, 1520, 680)),
        ],
        cursor: None,
    };
    let mut settled = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    for t in 2..=15u64 {
        settled = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    assert!(
        settled[0]
            .entities
            .iter()
            .any(|e| e.category == EntityCategory::Bird
                && e.state.pose_tag.as_deref() != Some("flying")),
        "bird should start perched on host window"
    );
    obs.seq += 1;
    obs.windows_front_to_back[0] = make_window(1, DesktopRectPx::new(224, 280, 784, 620));
    let f1 = step_world(&mut world, 16, FixedTick::HZ_60, &obs, &prefs, &scene);
    obs.seq += 1;
    obs.windows_front_to_back[0] = make_window(1, DesktopRectPx::new(196, 280, 756, 620));
    let f2 = step_world(&mut world, 17, FixedTick::HZ_60, &obs, &prefs, &scene);
    let took_off = [&f1[0], &f2[0]].iter().any(|frame| {
        frame.entities.iter().any(|e| {
            e.category == EntityCategory::Bird && e.state.pose_tag.as_deref() == Some("flying")
        })
    });
    assert!(
        took_off,
        "shaking the host window must startle perched bird into flight"
    );
}

#[test]
fn incoming_flying_bird_does_not_jerk_with_dragged_window() {
    let mon = percher_motion(1, 0, 1920, 1080);
    let mut world = SimulationWorld::new(11);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    let prefs = AppPreferences::default();
    let mut w1 = make_window(1, DesktopRectPx::new(100, 300, 440, 620));
    let mut w2 = make_window(2, DesktopRectPx::new(1100, 300, 1520, 620));
    w2.is_foreground = false;
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1.clone(), w2.clone()],
        cursor: None,
    };
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    w1.is_foreground = false;
    w2.is_foreground = true;
    obs.seq = 2;
    obs.windows_front_to_back = vec![w2.clone(), w1.clone()];
    let mut tick = 2u64;
    let mut prev_pos: Option<crate::geometry::LocalPointPx> = None;
    for _ in 0..25 {
        let f = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
        if let Some(b) = f[0].entities.iter().find(|e| {
            e.category == EntityCategory::Bird && e.state.pose_tag.as_deref() == Some("flying")
        }) {
            prev_pos = Some(b.pos);
        }
    }
    let mut last_pos = prev_pos.unwrap_or_default();
    let mut prev_vx: Option<f32> = None;
    for k in 0..16 {
        let offset = if k % 2 == 0 { 40 } else { -40 };
        let mut moved_w2 = make_window(
            2,
            DesktopRectPx::new(1100 + offset, 300, 1520 + offset, 620),
        );
        moved_w2.is_foreground = true;
        obs.seq += 1;
        obs.windows_front_to_back = vec![moved_w2, w1.clone()];
        let f = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
        if let Some(b) = f[0]
            .entities
            .iter()
            .find(|e| e.category == EntityCategory::Bird)
        {
            let dx = b.pos.x - last_pos.x;
            let dy = b.pos.y - last_pos.y;
            assert!(
                dx.hypot(dy) < 18.0,
                "flying bird snapped/jerked in sync with dragged window: step=({dx:.1},{dy:.1})"
            );
            if let Some(pvx) = prev_vx {
                assert!(
                    (dx - pvx).abs() < 6.0,
                    "flying bird x-velocity jerked from {pvx:.1} to {dx:.1} during window drag"
                );
            }
            prev_vx = Some(dx);
            last_pos = b.pos;
        }
    }
}

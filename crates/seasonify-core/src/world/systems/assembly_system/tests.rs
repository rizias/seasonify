use super::*;
use crate::geometry::{DesktopRectPx, DisplayKey, Dpi, VisibleSupport};
use crate::world::FlatSpatialGrid;
use crate::world::registry::validator::parse_and_validate_pack_v3;
use crate::world::systems::{
    CoverField, anchor_system, brain_system, command_system, lifecycle_system,
};

const PACK: &str = r#"{
    "schemaVersion":3, "packId":"test.assembly", "names": {"en": "test", "ru": "test"}, "version":"1",
    "blueprints":[{
        "id":"test.frame", "cascade":false,
        "roam":{"intervalSec":1, "durationSec":0.2, "speedDipS":30, "radiusDip":5},
        "parts":[
            {"id":"stand", "acceptsTags":["twig"], "strength":100, "required":true, "velocityInheritance":0.25,
                "socket":{"offsetDip":[2,-3]}, "acquire":"skyDrop", "fragile":true},
            {"id":"tip", "acceptsTags":["twig"], "parent":"stand", "strength":500, "required":true,
                "socket":{"offsetDip":[5,-7]}, "acquire":"roll"}
        ]
    }],
    "entities":[{
        "id":"test.tower", "category":"structure", "names": {"en": "test", "ru": "test"},
        "blueprint":"test.frame", "spawn":{"count":0, "explicitOnly":true},
        "locomotion":{"kind":"staticAnchored"},
        "visual":{"kind":"proceduralRig", "rigId":"builtin.stacked-figure"},
        "animMap":{"interact":"builtin.wave-branch"},
        "lifecycle":{"stages":[
            {"id":"empty", "next":[{"to":"ready","when":{"kind":"assemblyComplete"}}]},
            {"id":"ready", "tagsAdd":["stage:ready"]}
        ]},
        "behaviors":[{
            "id":"show", "priority":120, "cooldownSec":2, "maxDurationSec":0.4,
            "when":{"kind":"stageIs","stage":"ready"},
            "action":{"kind":"playClipInPlace","clip":"builtin.wave-branch"}
        }]
    }]
}"#;

fn scene(
    test: impl FnOnce(&SystemTickCtx<'_>, WindowMotionSample) -> Result<(), String>,
) -> Result<(), String> {
    let builtin = ContentRegistry::with_built_ins();
    let (pack, _) = parse_and_validate_pack_v3(PACK, &builtin.known_content_index())?;
    let mut warnings = Vec::new();
    let registry = ContentRegistry::build_from_packs(vec![pack], None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("monitor".into()),
        friendly_name: "monitor".into(),
        bounds: DesktopRectPx::new(0, 0, 1280, 720),
        work_area: DesktopRectPx::new(0, 0, 1280, 720),
        taskbar_rect: None,
        dpi: Dpi { x: 96, y: 96 },
    };
    let win = WindowMotionSample {
        events: crate::world::behavior::HostWindowEventFlags::default(),
        id: WindowInstanceId {
            token: 1,
            generation: 1,
        },
        rect: DesktopRectPx::new(0, 200, 600, 500),
        vel_px_s: [0.0; 2],
        impulse_dip_s: 0.0,
        minimized: false,
        dragged: false,
        shaken: false,
        participating: true,
    };
    let mut scene = crate::PresetDefinition::cozy_winter().spec;
    scene.creature_liveliness_pct = 100;
    let dt = crate::FixedTick::HZ_60;
    let climate = crate::climate::ClimateDirector::new().step(
        dt,
        &scene,
        &crate::AppPreferences::default(),
        1,
        12,
    );
    let ctx = SystemTickCtx {
        tick_index: 1,
        dt_sec: dt,
        world_seed: 1,
        day_of_year: 1,
        scene: &scene,
        climate: &climate,
        registry: &registry,
        active_monitors: &[&mon],
        connected_monitors: &[mon.id],
        active_bird_ids: &[],
        windows: &[],
        cursor: None,
        cover: &CoverField::default(),
        visible_ledges: &[VisibleSupport {
            surface: SurfaceKey::Window { id: win.id },
            monitor: mon.id,
            x_start: 0,
            x_end: 600,
            baseline_y: 200,
        }],
        ambient_cadence: crate::config::AmbientCadence::Always,
    };
    test(&ctx, win)
}

fn tower(ctx: &SystemTickCtx<'_>, win: WindowMotionSample) -> Result<(Arena, Id, Id, Id), String> {
    let mut arena = Arena::with_capacity(3);
    let base = ctx.registry.compiled_for("test.tower").ok_or("no tower")?;
    let part = ctx
        .registry
        .compiled_for("prop.falling-branch")
        .ok_or("no twig")?;
    let mon = ctx.active_monitors[0].id;
    let host = new_entity(&mut arena, base, mon, 1).ok_or("no slot for tower")?;
    let h = arena.get_mut(host).ok_or("no host")?;
    h.kin.pos = [220.0, 200.0];
    h.anchor = Anchor::Surface {
        surface: SurfaceRef::WindowTop(win.id),
        offset_x: 220.0,
    };
    h.assembly.motion = Motion::Building;
    let stand = new_entity(&mut arena, part, mon, 1).ok_or("no slot for stand")?;
    let tip = new_entity(&mut arena, part, mon, 1).ok_or("no slot for tip")?;
    command_system::apply_attach(ctx, &mut arena, None, host, stand, 0);
    command_system::apply_attach(ctx, &mut arena, None, host, tip, 1);
    Ok((arena, host, stand, tip))
}

#[test]
fn completion_uses_lifecycle_rule_clip_and_blueprint_motion() -> Result<(), String> {
    scene(|ctx, win| {
        let (mut arena, host, _, _) = tower(ctx, win)?;
        let mut topo = TopologyState::default();
        topo.window_motions.push(win);
        let mut commands = WorldCommandBuffer::with_arena_capacity(3);
        let mut effects = SystemSideEffects::default();
        let grid = FlatSpatialGrid::new();
        lifecycle_system(ctx, &mut arena, &grid, &topo, &mut commands, &mut effects);
        let h = arena.get(host).ok_or("no host")?;
        assert_eq!(h.life.stage, 1);
        assert!(
            h.tags
                .contains_tag(ctx.registry.tags().lookup("stage:ready").ok_or("no tag")?)
        );
        brain_system(ctx, &mut arena, &grid, &topo, &mut commands, &mut effects);
        advance_host(ctx, &mut arena, &topo, host, &mut commands);
        let h = arena.get_mut(host).ok_or("no host")?;
        assert!((h.kin.pos[0] - 220.5).abs() < 0.001);
        assert!((h.kin.rotation_rad - 0.1).abs() < 0.001);
        assert!(h.assembly_wave() > 0.0);
        for _ in 0..30 {
            brain_system(ctx, &mut arena, &grid, &topo, &mut commands, &mut effects);
        }
        let h = arena.get_mut(host).ok_or("no host")?;
        h.life.stage_t = 0.5;
        advance_host(ctx, &mut arena, &topo, host, &mut commands);
        let h = arena.get_mut(host).ok_or("no host")?;
        assert!((h.kin.pos[0] - 220.5).abs() < 0.001);
        assert_eq!(h.assembly_wave(), 0.0);
        h.life.stage_t = 1.05;
        advance_host(ctx, &mut arena, &topo, host, &mut commands);
        assert!((arena.get(host).ok_or("no host")?.kin.pos[0] - 220.0).abs() < 0.001);
        Ok(())
    })
}

#[test]
fn shake_preserves_non_cascading_branch_and_transfers_signed_velocity() -> Result<(), String> {
    scene(|ctx, mut win| {
        let (_, bp) = ctx
            .registry
            .blueprint_by_name("test.frame")
            .ok_or("no blueprint")?;
        for velocity in [-400.0, 200.0, 800.0] {
            let (mut arena, host, stand, tip) = tower(ctx, win)?;
            win.vel_px_s[0] = velocity;
            win.impulse_dip_s = velocity.abs();
            release_parts(&mut arena, bp, host, Some(&win), ctx.active_monitors[0]);
            assert!(arena.get(host).ok_or("no host")?.assembly.filled.is_empty());
            let parent = arena.get_mut(stand).ok_or("no stand")?;
            assert_eq!(parent.assembly.motion, Motion::Loose { fragile: true });
            assert!(parent.assembly.parent.is_none());
            assert!(parent.assembly.filled.contains(1));
            assert!((parent.kin.vel[0] - velocity * 0.25).abs() < 0.001);
            parent.kin.pos = [170.0, 180.0];
            anchor_system::sync_retained(ctx, &mut arena, &mut Vec::new());
            let child = arena.get(tip).ok_or("no child")?;
            assert_eq!(child.assembly.parent, Some(stand));
            assert_eq!(
                child.anchor,
                Anchor::Socket {
                    host: stand,
                    socket: 1
                }
            );
            assert_eq!(child.kin.pos, [173.0, 176.0]);
            remove_entity_cleanly(&mut arena, stand);
            assert!(arena.get(tip).ok_or("no child")?.assembly.parent.is_none());
        }
        let (mut arena, host, stand, tip) = tower(ctx, win)?;
        release_parts(&mut arena, bp, host, None, ctx.active_monitors[0]);
        assert_eq!(
            arena.get(tip).ok_or("no child")?.assembly.parent,
            Some(stand)
        );
        Ok(())
    })
}

#[test]
fn constant_velocity_affects_only_an_authored_support_limit() -> Result<(), String> {
    scene(|ctx, mut win| {
        let (_, definition) = ctx
            .registry
            .blueprint_by_name("test.frame")
            .ok_or("no frame")?;
        let mut bp = definition.clone();
        let (mut arena, host, stand, _) = tower(ctx, win)?;
        win.vel_px_s = [650.0, 0.0];
        release_parts(&mut arena, &bp, host, Some(&win), ctx.active_monitors[0]);
        assert_eq!(
            arena.get(stand).ok_or("missing stand")?.assembly.parent,
            Some(host)
        );
        bp.max_drag_speed_dip_s = Some(600.0);
        release_parts(&mut arena, &bp, host, Some(&win), ctx.active_monitors[0]);
        assert_eq!(
            arena.get(stand).ok_or("missing stand")?.assembly.parent,
            None
        );
        Ok(())
    })
}

fn window_surface_at(id: WindowInstanceId, left: i32) -> crate::geometry::WindowSurface {
    crate::geometry::WindowSurface {
        id,
        geometry: crate::geometry::WindowGeometry {
            visible_frame: DesktopRectPx::new(left, 200, left + 600, 500),
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: true,
        is_maximized_with_chrome: false,
    }
}

fn assert_falling_part_inherits_velocity(
    ctx: &SystemTickCtx<'_>,
    win: WindowMotionSample,
    definition: &BlueprintDef,
) -> Result<(), String> {
    let (mut arena, host, stand, _) = tower(ctx, win)?;
    let falling = WindowMotionSample {
        vel_px_s: [200.0, 400.0],
        impulse_dip_s: 200.0_f32.hypot(400.0),
        ..win
    };
    release_parts(
        &mut arena,
        definition,
        host,
        Some(&falling),
        ctx.active_monitors[0],
    );
    assert_eq!(
        arena.get(stand).ok_or("missing part")?.kin.vel,
        [50.0, 100.0]
    );
    Ok(())
}

#[test]
fn reversal_on_secondary_monitor_detaches_and_inherits_both_axes() -> Result<(), String> {
    scene(|ctx, win| {
        let (_, definition) = ctx
            .registry
            .blueprint_by_name("test.frame")
            .ok_or("no frame")?;
        let mut bp = definition.clone();
        bp.parts[0].strength = 920.0;
        bp.parts[1].strength = 920.0;
        let (mut arena, host, stand, _) = tower(ctx, win)?;
        let mut topology = TopologyState::default();
        let mut effects = SystemSideEffects::default();
        let primary = MonitorState {
            id: MonitorInstanceId(2),
            bounds: DesktopRectPx::new(-1280, 0, 0, 720),
            dpi: Dpi { x: 192, y: 192 },
            ..ctx.active_monitors[0].clone()
        };
        let monitors = [&primary, ctx.active_monitors[0]];
        for left in [0, 10, 20, 10] {
            let window = window_surface_at(win.id, left);
            let step = SystemTickCtx {
                active_monitors: &monitors,
                windows: &[window],
                ..*ctx
            };
            crate::world::systems::reconcile_topology(
                &step,
                &mut arena,
                &mut topology,
                &mut effects,
            );
            let sample = topology.window_motion(win.id).ok_or("missing sample")?;
            release_parts(&mut arena, &bp, host, Some(sample), ctx.active_monitors[0]);
            let part = arena.get(stand).ok_or("missing part")?;
            if sample.vel_px_s[0] < 0.0 {
                assert!((sample.impulse_dip_s - 1200.0).abs() < 0.001);
                assert_eq!(part.assembly.parent, None);
                assert!((part.kin.vel[0] + 150.0).abs() < 0.001);
            } else {
                assert_eq!(part.assembly.parent, Some(host));
            }
        }
        assert!(
            arena
                .get(host)
                .ok_or("missing host")?
                .assembly
                .filled
                .is_empty()
        );
        assert_falling_part_inherits_velocity(ctx, win, definition)
    })
}

#[test]
fn generic_window_release_keeps_retained_sockets_after_anchor_resolution() -> Result<(), String> {
    scene(|ctx, mut win| {
        let (mut arena, host, stand, tip) = tower(ctx, win)?;
        for (_, entity) in arena.iter_mut() {
            entity.assembly.motion = Motion::None;
        }
        win.impulse_dip_s = 800.0;
        win.vel_px_s = [-800.0, 400.0];
        let mut topo = TopologyState::default();
        topo.window_motions.push(win);
        anchor_system(ctx, &mut arena, &topo, &mut SystemSideEffects::default());
        assert!(arena.get(host).ok_or("no host")?.assembly.filled.is_empty());
        let parent = arena.get(stand).ok_or("no stand")?;
        assert_eq!(parent.kin.vel[0], -200.0);
        assert_eq!(parent.kin.vel[1], 100.0);
        assert_eq!(
            arena.get(tip).ok_or("no child")?.assembly.parent,
            Some(stand)
        );
        Ok(())
    })
}

#[test]
fn explicit_detach_uses_cascade_and_fragility_independently_of_acquisition() -> Result<(), String> {
    scene(|ctx, win| {
        let (_, bp) = ctx
            .registry
            .blueprint_by_name("test.frame")
            .ok_or("no blueprint")?;
        for (root, cascade) in [(Some(0), false), (None, false), (Some(0), true)] {
            let (mut arena, host, stand, tip) = tower(ctx, win)?;
            anchor_system::detach_blueprint_subtree(
                &mut arena,
                bp,
                host,
                root,
                [200.0, 0.0],
                cascade,
            );
            assert!(arena.get(host).ok_or("no host")?.assembly.filled.is_empty());
            assert_eq!(
                arena.get(stand).ok_or("no stand")?.assembly.motion,
                Motion::Loose { fragile: true }
            );
            let child = arena.get(tip).ok_or("no child")?;
            assert_eq!(child.assembly.parent, (!cascade).then_some(stand));
            if cascade {
                assert_eq!(child.assembly.motion, Motion::Loose { fragile: false });
            }
        }
        Ok(())
    })
}

#[test]
fn evictable_assembly_child_cannot_replace_another_evictable() -> Result<(), String> {
    scene(|ctx, win| {
        let (mut arena, host, _, tip) = tower(ctx, win)?;
        remove_entity_cleanly(&mut arena, tip);
        let topology = TopologyState::default();
        let child =
            add_part(&mut arena, ctx.registry, &topology, 1, host, 1).ok_or("free slot unused")?;
        assert!(arena.is_full());
        assert!(arena.get(child).ok_or("missing child")?.is_evictable());
        assert!(add_part(&mut arena, ctx.registry, &topology, 1, host, 1).is_none());
        let def = ctx
            .registry
            .compiled_for("prop.falling-branch")
            .ok_or("no twig")?;
        assert!(new_entity(&mut arena, def, ctx.active_monitors[0].id, 1).is_none());
        assert!(arena.get(child).is_some());
        Ok(())
    })
}

#[test]
fn invalid_roam_intervals_and_radii_fail_pack_validation() {
    let known = ContentRegistry::with_built_ins().known_content_index();
    for invalid in [
        PACK.replace("\"intervalSec\":1", "\"intervalSec\":0"),
        PACK.replace("\"radiusDip\":5", "\"radiusDip\":0"),
        PACK.replace("\"cascade\":false", "\"maxDragSpeedDipS\":-1"),
        PACK.replace("\"velocityInheritance\":0.25", "\"velocityInheritance\":2"),
    ] {
        assert!(parse_and_validate_pack_v3(&invalid, &known).is_err());
    }
}

use super::*;

pub(super) fn make_win(token: u64, rect: DesktopRectPx, fg: bool) -> WindowSurface {
    WindowSurface {
        id: WindowInstanceId {
            token,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: rect,
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: fg,
        is_maximized_with_chrome: false,
    }
}

fn dual_mixed_dpi_monitors() -> (MonitorState, MonitorState) {
    let mon_left = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("LEFT-100".into()),
        friendly_name: "Left 100%".into(),
        bounds: DesktopRectPx::new(-960, 0, 0, 540),
        work_area: DesktopRectPx::new(-960, 0, 0, 500),
        taskbar_rect: Some(DesktopRectPx::new(-960, 500, 0, 540)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let mon_right = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("RIGHT-125".into()),
        friendly_name: "Right 125%".into(),
        bounds: DesktopRectPx::new(0, 0, 960, 540),
        work_area: DesktopRectPx::new(0, 0, 960, 490),
        taskbar_rect: Some(DesktopRectPx::new(0, 490, 960, 540)),
        dpi: Dpi { x: 120, y: 120 },
    };
    (mon_left, mon_right)
}

pub(super) fn step_ticks(
    world: &mut SimulationWorld,
    ticks: u64,
    input: &SimInput<'_>,
) -> Vec<crate::render::MonitorFrame> {
    let mut frames = Vec::new();
    for t in 1..=ticks {
        frames = world.step(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            input,
        );
    }
    frames
}

#[test]
fn visible_hangers_share_resolved_colors_across_windows_and_frames() -> Result<(), String> {
    let (_, mon) = dual_mixed_dpi_monitors();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(100, 180, 525, 420), true),
            make_win(2, DesktopRectPx::new(600, 240, 1100, 500), false),
        ],
        cursor: None,
    };
    let mut world = SimulationWorld::new(2026);
    let input = SimInput {
        observation: &obs,
        preferences: &AppPreferences::default(),
        active_scene: &PresetDefinition::new_year().spec,
    };
    let mut frames = step_ticks(&mut world, 30, &input);
    let first = frames[0]
        .decor
        .iter()
        .find(|d| d.kind == DecorKind::Hanger)
        .ok_or("no hangers")?;
    let (id, colors) = (first.decor_id, first.colors.clone());
    assert!(!colors.is_empty());
    world.step_into(
        FixedTick {
            tick_index: 31,
            dt_sec: FixedTick::HZ_60,
        },
        &input,
        &mut frames,
    );
    let group = frames[0].decor.iter().filter(|d| d.decor_id == id);
    assert!(group.clone().count() > 1);
    for hanger in group {
        assert!(std::sync::Arc::ptr_eq(&colors, &hanger.colors));
    }
    Ok(())
}

fn seed_mixed_dpi_dual_drifts(
    world: &mut SimulationWorld,
    mon_left: &MonitorState,
    mon_right: &MonitorState,
) {
    let w_left = WindowInstanceId {
        token: 101,
        generation: 1,
    };
    let w_right = WindowInstanceId {
        token: 102,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon_left.id,
        SurfaceKey::Window { id: w_left },
        -760.0,
        180.0,
        400.0,
        9.0,
    );
    world.seed_drift_for_test(
        mon_right.id,
        SurfaceKey::Window { id: w_right },
        200.0,
        180.0,
        400.0,
        11.25,
    );
}

#[test]
fn req_render_c_offscreen_mixed_dpi_125_and_100_dual_monitor_with_negative_origin() {
    let (mon_left, mon_right) = dual_mixed_dpi_monitors();
    let mut world = SimulationWorld::new(2026);
    seed_mixed_dpi_dual_drifts(&mut world, &mon_left, &mon_right);

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_left, mon_right],
        windows_front_to_back: vec![
            make_win(101, DesktopRectPx::new(-760, 180, -360, 420), false),
            make_win(102, DesktopRectPx::new(200, 180, 600, 420), true),
        ],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 350, y: 180 },
            observed_ms: 0,
        }),
    };
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::new_year().spec;
    let frames = step_ticks(
        &mut world,
        30,
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );

    let max_hanger = |frame: &crate::render::MonitorFrame| {
        frame
            .decor
            .iter()
            .filter(|item| item.kind == DecorKind::Hanger)
            .map(crate::render::DecorVisual::length_px)
            .fold(0.0_f32, f32::max)
    };
    let left_max_icicle = max_hanger(&frames[0]);
    let right_max_icicle = max_hanger(&frames[1]);
    assert!(
        left_max_icicle > 15.0 && right_max_icicle > left_max_icicle * 1.2,
        "125% DPI monitor icicles ({right_max_icicle}) must scale 1.25x vs 100% ({left_max_icicle})"
    );

    let mut painter = WinterScenePainter::new();
    let mut surf_left = SoftwareSurface::new(960, 540);
    let mut surf_right = SoftwareSurface::new(960, 540);
    painter.draw(&frames[0], &mut surf_left).unwrap();
    painter.draw(&frames[1], &mut surf_right).unwrap();

    let left_snow_px = surf_left.non_transparent_count(220, 170, 580, 181);
    let right_snow_px = surf_right.non_transparent_count(220, 168, 580, 181);
    assert!(
        left_snow_px > 1000,
        "negative-origin left monitor must render snow at local x=200..600 (got {left_snow_px})"
    );
    assert!(
        right_snow_px > left_snow_px,
        "125% DPI drift ({right_snow_px}px) must occupy more physical pixels than 100% DPI ({left_snow_px}px)"
    );

    let png = surf_right.to_png_over_bg(24, 32, 46);
    assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
}

#[test]
fn req_render_c_occluded_region_renders_transparent_and_clear_surface_wipes_buffer() {
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("M1".into()),
        friendly_name: "M1".into(),
        bounds: DesktopRectPx::new(0, 0, 640, 360),
        work_area: DesktopRectPx::new(0, 0, 640, 320),
        taskbar_rect: Some(DesktopRectPx::new(0, 320, 640, 360)),
        dpi: Dpi::default(),
    };

    let mut world = SimulationWorld::new(7);
    let back_id = WindowInstanceId {
        token: 2,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: back_id },
        80.0,
        160.0,
        480.0,
        9.0,
    );

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(220, 100, 420, 300), true),
            make_win(2, DesktopRectPx::new(80, 160, 560, 310), false),
        ],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.icicles_and_shards = false;
    scene.layers.titmouse_at_cursor = false;

    let prefs = AppPreferences::default();
    let frames = world.step(
        FixedTick {
            tick_index: 1,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );

    let mut painter = WinterScenePainter::new();
    let mut surface = SoftwareSurface::new(640, 360);
    painter.draw(&frames[0], &mut surface).unwrap();

    assert!(surface.non_transparent_count(90, 150, 210, 162) > 200);
    assert!(surface.non_transparent_count(430, 150, 550, 162) > 200);
    assert_eq!(
        surface.non_transparent_count(226, 150, 414, 162),
        0,
        "occluded segment must have 0 non-transparent pixels"
    );

    let paused_prefs = AppPreferences {
        user_paused: true,
        ..prefs
    };
    let paused_frames = world.step(
        FixedTick {
            tick_index: 2,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &paused_prefs,
            active_scene: &scene,
        },
    );
    assert!(paused_frames[0].clear_surface);
    painter.draw(&paused_frames[0], &mut surface).unwrap();
    assert_eq!(
        surface.non_transparent_count(0, 0, 640, 360),
        0,
        "clear_surface=true must wipe every pixel on the surface to alpha=0"
    );
}

pub(super) fn showcase_particle(
    id: &str,
    pos: crate::geometry::LocalPointPx,
    radius: f32,
    rotation_rad: f32,
    alpha: f32,
) -> crate::ParticleVisual {
    static REGISTRY: std::sync::LazyLock<crate::ContentRegistry> =
        std::sync::LazyLock::new(crate::ContentRegistry::with_built_ins);
    let Some((def_id, def)) = REGISTRY.particle_id_for(id).zip(REGISTRY.particle_def(id)) else {
        panic!("missing showcase particle {id}");
    };
    let appearance = crate::ParticleAppearance::resolve(def, &REGISTRY);
    crate::ParticleVisual {
        def_id,
        color_rgba: appearance.color(crate::RenderThemeId::CompactCozy, 0),
        appearance,
        pos,
        radius,
        rotation_rad,
        alpha,
        velocity: [0.0; 2],
    }
}

pub(super) fn make_showcase_bird(
    reg: &crate::ContentRegistry,
    id: &str,
    (x, y): (f32, f32),
    anim_phase: f32,
    slot: crate::world::AnimSlot,
    attachment: Option<&str>,
) -> crate::EntityVisual {
    let ent = reg
        .get_entity(id)
        .unwrap_or_else(|| panic!("missing showcase entity {id}"));
    let visual = reg
        .preview_rig_pose(
            ent,
            slot,
            anim_phase / std::f32::consts::TAU,
            0,
            1.0,
            crate::RenderThemeId::CompactCozy,
        )
        .unwrap_or_else(|| panic!("missing showcase rig for {id}"));
    let mut item = crate::EntityVisual::preview(reg, id, crate::LocalPointPx { x, y }, 1.0, visual)
        .unwrap_or_else(|| panic!("missing compiled showcase entity {id}"));
    item.attachment = attachment.map(Into::into);
    item
}

pub(super) fn add_showcase_parts(
    frame: &mut crate::MonitorFrame,
    registry: &crate::ContentRegistry,
) {
    use crate::world::systems::emit_system::{AssemblyPose, fixture_entity};
    for (x, y, hat, wave, rotation) in [
        (405.0, 140.0, true, 1.2, 0.45),
        (700.0, 240.0, false, 0.0, 0.0),
    ] {
        let mut filled = crate::world::PartMask::EMPTY;
        for idx in 0..(6 + usize::from(hat)) {
            filled.insert(idx);
        }
        frame.entities.push(fixture_entity(
            registry,
            "prop.snowman",
            crate::LocalPointPx { x, y },
            1.0,
            AssemblyPose {
                filled,
                stage: 3,
                wave,
                rotation,
            },
            frame.theme,
        ));
    }
    let dpi = frame.dpi.x as f32 / 96.0;
    for (id, x, y, scale, rotation) in [
        ("prop.snowball-large", 590.0, 232.0, 8.5 / (10.5 * dpi), 0.9),
        ("prop.snowball-medium", 625.0, 233.0, 6.5 / (7.8 * dpi), 2.1),
        ("prop.falling-hat", 702.0, 174.0, 1.0, -0.14),
    ] {
        frame.entities.push(fixture_entity(
            registry,
            id,
            crate::LocalPointPx { x, y },
            scale,
            AssemblyPose {
                rotation,
                ..Default::default()
            },
            frame.theme,
        ));
    }
}

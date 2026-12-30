use super::*;

fn build_v05_pose_showcase_frame(
    base: &crate::render::MonitorFrame,
    reg: &crate::ContentRegistry,
) -> crate::render::MonitorFrame {
    use crate::world::AnimSlot;

    let mut pose_frame = base.clone();
    pose_frame.particles.clear();
    pose_frame.entities.push(showcase_spruce(155.0, 140.0, 0.6));
    pose_frame
        .entities
        .retain(|e| e.category != crate::EntityCategory::Bird);
    pose_frame.entities.extend([
        make_showcase_bird(
            reg,
            "eurasia.bullfinch",
            (235.0, 132.0),
            0.2,
            AnimSlot::Idle,
            None,
        ),
        make_showcase_bird(
            reg,
            "global.sparrow",
            (310.0, 132.0),
            1.4,
            AnimSlot::Move,
            None,
        ),
        make_showcase_bird(
            reg,
            "eurasia.titmouse",
            (540.0, 92.0),
            1.5,
            AnimSlot::Airborne,
            Some("branch"),
        ),
        make_showcase_bird(
            reg,
            "eurasia.bullfinch",
            (650.0, 168.0),
            1.3,
            AnimSlot::Airborne,
            Some("carrot"),
        ),
        make_showcase_bird(
            reg,
            "eurasia.waxwing",
            (276.0, 132.0),
            0.3,
            AnimSlot::Idle,
            None,
        ),
    ]);
    pose_frame
        .atmosphere
        .push(crate::render::AtmosphereVisual::CornerFrost(
            crate::render::CornerFrostVisual {
                corners: [0.9, 0.85, 0.8, 0.35],
                color_rgba: [198, 232, 255, 255],
            },
        ));
    add_showcase_parts(&mut pose_frame, reg);
    pose_frame
}

fn build_v08_species_showcase_frame(reg: &crate::ContentRegistry) -> crate::render::MonitorFrame {
    let make_drift = |token: u64, baseline_y: f32| crate::render::CoverVisual {
        medium_id: "builtin.snow".into(),
        sprite: None,
        render_style: crate::world::SurfaceRenderStyle::SmoothDrift,
        wind_phase: 0.0,
        sway_amp: 0.0,
        primary_rgba: [246, 251, 255, 248],
        highlight_rgba: [255, 255, 255, 238],
        shadow_rgba: [122, 174, 224, 200],
        base_rgba: [122, 174, 224, 255],
        surface: SurfaceKey::Window {
            id: WindowInstanceId {
                token,
                generation: 1,
            },
        },
        origin_x: 40.0,
        baseline_y,
        segment_px: 12.0,
        heights: vec![9.0; 74],
    };
    let entities = reg
        .catalog_summaries()
        .iter()
        .filter(|ent| ent.category == crate::world::EntityCategory::Bird)
        .enumerate()
        .map(|(i, ent)| {
            let mut visual = make_showcase_bird(
                reg,
                &ent.id,
                (
                    165.0 + (i % 4) as f32 * 215.0,
                    158.0 + (i / 4) as f32 * 180.0,
                ),
                0.4,
                crate::world::AnimSlot::Idle,
                None,
            );
            visual.facing_right = i != 2 && i != 6;
            visual
        })
        .collect();

    crate::render::MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 960,
        height_px: 420,
        dpi: Dpi { x: 240, y: 240 },
        theme: crate::RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: vec![make_drift(1, 175.0), make_drift(2, 355.0)],
        particles: Vec::new(),
        decor: Vec::new(),
        entities,
        atmosphere: Vec::new(),
    }
}

fn write_visual_out_snapshots(
    out_dir: &str,
    surface: &SoftwareSurface,
    base_frame: &crate::render::MonitorFrame,
    painter: &mut WinterScenePainter,
) {
    let p = std::path::PathBuf::from(out_dir);
    let _ = std::fs::create_dir_all(&p);
    let _ = std::fs::write(
        p.join("render_check_dark.png"),
        surface.to_png_over_bg(24, 34, 52),
    );
    let _ = std::fs::write(
        p.join("render_check_light.png"),
        surface.to_png_over_bg(242, 245, 250),
    );

    let reg = crate::ContentRegistry::with_built_ins();
    let mut pose_frame = build_v05_pose_showcase_frame(base_frame, &reg);

    let mut bull_surf = SoftwareSurface::new(960, 540);
    pose_frame.theme = crate::RenderThemeId::CompactCozy;
    painter.draw(&pose_frame, &mut bull_surf).unwrap();
    let cozy_bytes = bull_surf.to_png_over_bg(24, 34, 52);
    let _ = std::fs::write(p.join("v05_theme_cozy.png"), &cozy_bytes);

    let mut fluent_surf = SoftwareSurface::new(960, 540);
    pose_frame.theme = crate::RenderThemeId::NeutralFluent;
    painter.draw(&pose_frame, &mut fluent_surf).unwrap();
    let fluent_bytes = fluent_surf.to_png_over_bg(24, 34, 52);
    let _ = std::fs::write(p.join("v05_theme_fluent.png"), &fluent_bytes);

    let mut pixel_surf = SoftwareSurface::new(960, 540);
    pose_frame.theme = crate::RenderThemeId::PixelArt;
    painter.draw(&pose_frame, &mut pixel_surf).unwrap();
    let pixel_bytes = pixel_surf.to_png_over_bg(24, 34, 52);
    let _ = std::fs::write(p.join("v05_theme_pixelart.png"), &pixel_bytes);

    let mut bird_frame = build_v08_species_showcase_frame(&reg);
    let mut birds_cozy = SoftwareSurface::new(960, 420);
    painter.draw(&bird_frame, &mut birds_cozy).unwrap();
    let _ = std::fs::write(
        p.join("v08_birds_cozy_showcase_dark.png"),
        birds_cozy.to_png_over_bg(24, 34, 52),
    );
    let _ = std::fs::write(
        p.join("v08_birds_cozy_showcase_light.png"),
        birds_cozy.to_png_over_bg(238, 243, 250),
    );

    bird_frame.theme = crate::RenderThemeId::PixelArt;
    let mut birds_pixel = SoftwareSurface::new(960, 420);
    painter.draw(&bird_frame, &mut birds_pixel).unwrap();
    let _ = std::fs::write(
        p.join("v08_birds_pixelart_showcase_dark.png"),
        birds_pixel.to_png_over_bg(24, 34, 52),
    );
    let _ = std::fs::write(
        p.join("v08_birds_pixelart_showcase_light.png"),
        birds_pixel.to_png_over_bg(238, 243, 250),
    );

    assert_ne!(
        cozy_bytes, pixel_bytes,
        "PixelArt must render distinctly from CompactCozy"
    );
    assert_ne!(
        cozy_bytes, fluent_bytes,
        "NeutralFluent must render distinctly from CompactCozy"
    );
}

#[test]
fn visual_snapshot_renders_crystal_snowflakes_tapered_drifts_and_spruce_on_window() {
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("M1".into()),
        friendly_name: "Visual Check 125%".into(),
        bounds: DesktopRectPx::new(0, 0, 960, 540),
        work_area: DesktopRectPx::new(0, 0, 960, 496),
        taskbar_rect: Some(DesktopRectPx::new(0, 496, 960, 540)),
        dpi: Dpi { x: 120, y: 120 },
    };
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(100, 140, 500, 380), true),
            make_win(2, DesktopRectPx::new(420, 240, 840, 460), false),
        ],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 300, y: 140 },
            observed_ms: 0,
        }),
    };
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::new_year().spec;
    scene.intensity_pct = 75;

    let mut world = SimulationWorld::new(2026);
    let frames = step_ticks(
        &mut world,
        280,
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );

    let mut painter = WinterScenePainter::new();
    let mut surface = SoftwareSurface::new(960, 540);
    painter.draw(&frames[0], &mut surface).unwrap();

    if let Ok(out_dir) = std::env::var("SEASONIFY_VISUAL_OUT") {
        write_visual_out_snapshots(&out_dir, &surface, &frames[0], &mut painter);
    }

    let mut s_cozy = SoftwareSurface::new(960, 540);
    let mut s_fluent = SoftwareSurface::new(960, 540);
    let mut s_pixel = SoftwareSurface::new(960, 540);
    let mut f_theme = frames[0].clone();
    f_theme.theme = crate::RenderThemeId::CompactCozy;
    painter.draw(&f_theme, &mut s_cozy).unwrap();
    f_theme.theme = crate::RenderThemeId::NeutralFluent;
    painter.draw(&f_theme, &mut s_fluent).unwrap();
    f_theme.theme = crate::RenderThemeId::PixelArt;
    painter.draw(&f_theme, &mut s_pixel).unwrap();
    assert_ne!(
        s_cozy.pixels_bgra(),
        s_pixel.pixels_bgra(),
        "PixelArt theme must visually differ from CompactCozy"
    );
    assert_ne!(
        s_cozy.pixels_bgra(),
        s_fluent.pixels_bgra(),
        "NeutralFluent theme must visually differ from CompactCozy"
    );
    assert!(surface.non_transparent_count(0, 0, 960, 540) > 4000);
}

fn dragged_4k_strand() -> Vec<crate::render::DecorVisual> {
    let bounds = DesktopRectPx::new(0, 0, 3840, 120);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("4K".into()),
            friendly_name: "4K".into(),
            bounds,
            work_area: bounds,
            taskbar_rect: None,
            dpi: Dpi { x: 96, y: 96 },
        }],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(130, 80, 3950, 150), true)],
        cursor: None,
    };
    let mut scene = PresetDefinition::new_year().spec;
    scene.theme = crate::RenderThemeId::PixelArt;
    scene.layers.icicles_and_shards = false;
    let prefs = AppPreferences::default();
    let mut world = SimulationWorld::new(2026);
    let mut step = |obs: &DesktopObservation| {
        world.step(
            FixedTick {
                tick_index: obs.seq,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: obs,
                preferences: &prefs,
                active_scene: &scene,
            },
        )
    };
    let _ = step(&obs);
    obs.seq += 1;
    obs.windows_front_to_back[0].geometry.visible_frame = DesktopRectPx::new(10, 40, 3830, 110);
    let decor = step(&obs).remove(0).decor;
    assert_eq!(decor.len(), 1);
    assert_eq!(decor[0].kind, DecorKind::Strand);
    assert!(!decor[0].ornaments.is_empty());
    assert!(
        decor[0]
            .points
            .iter()
            .all(|p| (10.0..=3830.0).contains(&p.x) && p.y.is_finite())
    );
    decor
}

#[test]
fn v05_pixel_art_handles_extreme_coords_and_4k_garland_without_overflow() {
    let mut painter = WinterScenePainter::new();
    let frame = crate::render::MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 3840,
        height_px: 120,
        dpi: Dpi { x: 96, y: 96 },
        theme: crate::RenderThemeId::PixelArt,
        clear_surface: false,
        cover: vec![crate::render::CoverVisual {
            medium_id: "builtin.snow".into(),
            sprite: None,
            render_style: crate::world::SurfaceRenderStyle::SmoothDrift,
            wind_phase: 0.0,
            sway_amp: 0.0,
            primary_rgba: [240, 250, 255, 252],
            highlight_rgba: [255, 255, 255, 245],
            shadow_rgba: [102, 162, 224, 230],
            base_rgba: [122, 174, 224, 255],
            surface: SurfaceKey::Taskbar {
                monitor: MonitorInstanceId(1),
            },
            origin_x: -1e20,
            baseline_y: 80.0,
            segment_px: 4.0,
            heights: vec![6.0, 12.0, 8.0],
        }],
        particles: vec![showcase_particle(
            "builtin.snowflake",
            crate::geometry::LocalPointPx {
                x: 1e20,
                y: f32::NAN,
            },
            10_000.0,
            0.0,
            1.0,
        )],
        decor: dragged_4k_strand(),
        entities: vec![],
        atmosphere: Vec::new(),
    };
    let mut surf = SoftwareSurface::new(3840, 120);
    assert!(
        painter.draw(&frame, &mut surf).is_ok(),
        "PixelArt painter must never panic or hang on extreme coords or 4K strands"
    );
    assert!(
        surf.non_transparent_count(10, 20, 3830, 110) > 200,
        "4K PixelArt garland must render visibly across viewport"
    );
}

pub(super) fn showcase_registry() -> &'static crate::ContentRegistry {
    static REGISTRY: std::sync::OnceLock<crate::ContentRegistry> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(crate::ContentRegistry::with_built_ins)
}

pub(super) fn showcase_entity(
    (x, y, facing_right, scale): (f32, f32, bool, f32),
    (z_layer, slot): (i8, u32),
    mut entity: crate::EntityVisual,
) -> crate::EntityVisual {
    entity.pos = crate::LocalPointPx { x, y };
    entity.facing_right = facing_right;
    entity.scale = scale;
    entity.z_layer = z_layer;
    entity.id.slot = slot;
    entity
}

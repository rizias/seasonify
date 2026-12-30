use super::*;

#[test]
fn v100_four_seasons_ecosystem_renders_frog_cat_corgi_butterfly_mower_blower_in_cozy_and_pixelart()
{
    let mut painter = WinterScenePainter::new();
    let mut frame = build_v100_four_seasons_frame();

    let mut cozy = SoftwareSurface::new(880, 260);
    painter.draw(&frame, &mut cozy).unwrap();
    assert!(cozy.non_transparent_count(50, 185, 115, 240) > 220, "frog");
    assert!(
        cozy.non_transparent_count(130, 85, 195, 155) > 180,
        "butterfly"
    );
    assert!(
        cozy.non_transparent_count(195, 175, 295, 240) > 650,
        "lawnmower"
    );
    assert!(
        cozy.non_transparent_count(345, 175, 425, 240) > 550,
        "walking cat"
    );
    assert!(
        cozy.non_transparent_count(435, 190, 515, 240) > 400,
        "sleeping cat"
    );
    assert!(
        cozy.non_transparent_count(545, 175, 635, 240) > 600,
        "corgi dog"
    );
    assert!(
        cozy.non_transparent_count(695, 175, 815, 240) > 600,
        "leaf blower"
    );

    frame.theme = crate::RenderThemeId::PixelArt;
    let mut px = SoftwareSurface::new(880, 260);
    painter.draw(&frame, &mut px).unwrap();
    assert!(
        px.non_transparent_count(545, 175, 635, 240) > 450,
        "pixel-art corgi"
    );

    if let Ok(dir) = std::env::var("SEASONIFY_DUMP_PNG_DIR") {
        let p = std::path::Path::new(&dir);
        let _ = std::fs::create_dir_all(p);
        let _ = std::fs::write(
            p.join("v100_four_seasons_cozy.png"),
            cozy.to_png_over_bg(24, 34, 52),
        );
        let _ = std::fs::write(
            p.join("v100_four_seasons_pixelart.png"),
            px.to_png_over_bg(24, 34, 52),
        );
    }
}

fn v20_living_flora_entities() -> Vec<crate::render::EntityVisual> {
    vec![
        showcase_entity(
            (120.0, 290.0, true, 1.0),
            (-19, 1),
            anchored_preview("flora.sakura-tree", 1, 0, 0.05, 0.0),
        ),
        showcase_entity(
            (240.0, 290.0, true, 1.0),
            (-19, 2),
            anchored_preview("flora.seasonal-tree", 3, 0, -0.04, 0.0),
        ),
        showcase_entity(
            (350.0, 290.0, true, 1.0),
            (-15, 3),
            anchored_preview("flora.berry-bush", 0, 6, 0.02_f32.sin(), 0.0),
        ),
        showcase_entity(
            (425.0, 290.0, true, 1.0),
            (-14, 4),
            anchored_preview("flora.dandelion", 3, 0, 0.08_f32.sin(), 0.0),
        ),
    ]
}

#[test]
fn charge_count_controls_each_visible_berry() {
    let registry = crate::world::ContentRegistry::with_built_ins();
    let Some(entity) = registry.get_entity("flora.berry-bush") else {
        panic!("missing fruiting bush");
    };
    let count_red_pixels = |charges: u8| -> usize {
        let Some(crate::render::EntityVisualKind::Sprite {
            atlas: Some(atlas),
            frame_w_px,
            frame_h_px,
            col,
            row,
            ..
        }) = registry.preview_anchored_rig(
            entity,
            0,
            charges,
            0.0,
            0.0,
            crate::RenderThemeId::CompactCozy,
        )
        else {
            panic!("missing fruiting pose");
        };
        let mut canvas = SoftwareSurface::new(128, 96);
        crate::world::draw_sprite_frame_with_context(
            &mut canvas,
            &crate::world::SpriteFrameDrawContext {
                atlas: &atlas,
                frame_w_px,
                frame_h_px,
                col,
                row,
                anchor: crate::geometry::LocalPointPx { x: 64.0, y: 96.0 },
                scale: 1.0,
                squash: [1.0, 1.0],
                flip_x: false,
                rotation_rad: 0.0,
                alpha: 1.0,
                nearest_neighbor: false,
            },
        );
        canvas
            .pixels_bgra()
            .chunks_exact(4)
            .filter(|px| px[3] > 180 && px[2] > px[1].saturating_add(45))
            .count()
    };
    let empty = count_red_pixels(0);
    let half = count_red_pixels(3);
    let full = count_red_pixels(6);
    assert!(
        empty < half && half < full,
        "berries must grow with charges: {empty} < {half} < {full}"
    );
}

fn v20_living_fauna_and_prop_entities() -> Vec<crate::render::EntityVisual> {
    use crate::world::AnimSlot;

    vec![
        showcase_entity(
            (520.0, 290.0, true, 1.15),
            (15, 5),
            rig_preview(
                "critter.mischief-goose",
                AnimSlot::Interact,
                1.2 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (610.0, 270.0, true, 1.1),
            (4, 6),
            rig_preview(
                "insect.meadow-grasshopper",
                AnimSlot::Airborne,
                0.9 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (700.0, 290.0, false, 1.1),
            (13, 7),
            rig_preview(
                "critter.meadow-hare",
                AnimSlot::Idle,
                0.5 / std::f32::consts::TAU,
                1,
            ),
        ),
        showcase_entity(
            (790.0, 245.0, true, 1.0),
            (16, 8),
            rig_preview(
                "insect.summer-firefly",
                AnimSlot::Airborne,
                0.8 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (865.0, 170.0, true, 1.0),
            (18, 9),
            anchored_preview("holiday.cornice-lights", 0, 0, 1.0, 1.5),
        ),
    ]
}

fn build_v20_living_ecosystem_frame() -> crate::render::MonitorFrame {
    use crate::geometry::LocalPointPx;
    use crate::render::{
        AtmosphereVisual, MonitorFrame, RainbowArcVisual, StormCloudVisual, WaveArcVisual,
    };

    let mut entities = v20_living_flora_entities();
    entities.extend(v20_living_fauna_and_prop_entities());

    MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 960,
        height_px: 340,
        dpi: Dpi { x: 96, y: 96 },
        theme: crate::RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: Vec::new(),
        particles: vec![
            showcase_particle(
                "builtin.sakura-petal",
                LocalPointPx { x: 180.0, y: 120.0 },
                4.5,
                0.4,
                0.92,
            ),
            showcase_particle(
                "builtin.dandelion-seed",
                LocalPointPx { x: 320.0, y: 165.0 },
                6.0,
                0.25,
                0.95,
            ),
        ],
        decor: Vec::new(),

        entities,
        atmosphere: vec![
            AtmosphereVisual::NightGlow {
                center: LocalPointPx { x: 900.0, y: 35.0 },
                radius_px: 40.0,
                color_rgba: [255, 228, 160, 32],
            },
            AtmosphereVisual::Rainbow(RainbowArcVisual {
                center: LocalPointPx { x: 740.0, y: 120.0 },
                radius_px: 108.0,
                alpha: 0.11,
                colors: [
                    [255, 116, 116, 255],
                    [255, 194, 96, 255],
                    [132, 224, 134, 255],
                    [110, 198, 255, 255],
                    [176, 142, 255, 255],
                ],
            }),
            AtmosphereVisual::StormCloud(StormCloudVisual {
                center: LocalPointPx { x: 260.0, y: 48.0 },
                width_px: 260.0,
                height_px: 54.0,
                rain_intensity: 0.85,
                lightning_alpha: 0.11,
                phase: 1.0,
                colors: [
                    [70, 84, 104, 212],
                    [96, 114, 138, 224],
                    [136, 156, 180, 216],
                ],
                lightning_rgba: [192, 226, 255, 255],
            }),
            AtmosphereVisual::WaveArc(WaveArcVisual {
                origin: LocalPointPx { x: 548.0, y: 274.0 },
                facing_right: true,
                progress: 0.35,
                color_rgba: [255, 224, 102, 230],
                rings: 3,
            }),
        ],
    }
}

#[test]
fn v20_living_ecosystem_renders_goose_grasshopper_hare_sakura_dandelion_storm_rainbow_cozy_and_pixelart()
 {
    let mut frame = build_v20_living_ecosystem_frame();
    let mut painter = WinterScenePainter::new();
    let mut cozy = SoftwareSurface::new(960, 340);
    painter.draw(&frame, &mut cozy).unwrap();
    assert!(
        cozy.non_transparent_count(60, 200, 180, 295) > 500,
        "sakura tree"
    );
    assert!(
        cozy.non_transparent_count(470, 240, 585, 295) > 300,
        "mischief goose + sound waves"
    );
    assert!(
        cozy.non_transparent_count(598, 253, 625, 271) > 50,
        "grasshopper"
    );
    assert!(
        cozy.non_transparent_count(660, 240, 745, 295) > 180,
        "meadow hare"
    );
    assert!(
        cozy.non_transparent_count(120, 10, 400, 95) > 800,
        "storm cloud + soft lightning"
    );

    frame.theme = crate::RenderThemeId::PixelArt;
    let mut px = SoftwareSurface::new(960, 340);
    painter.draw(&frame, &mut px).unwrap();
    assert!(
        px.non_transparent_count(470, 240, 585, 295) > 250,
        "pixel-art goose"
    );
}

#[test]
fn frost_lut_cutout_keeps_active_window_interior_zero_alpha() {
    let lut = FrostPatternLut::new(FROST_CANVAS_W, FROST_CANVAS_H);
    let mut buf = vec![0u8; lut.byte_len()];
    let frost = FrostFieldVisual {
        cols: FROST_GRID_COLS as u16,
        rows: FROST_GRID_ROWS as u16,
        opacity_scale: 0.85,
        color_rgba: [215, 236, 255, 255],
        cells: crate::render::FrostCells([220; crate::render::FROST_GRID_CELLS]),
        clear_rect_px: Some([480.0, 270.0, 1440.0, 810.0]),
        clear_feather_px: 22.0,
        clear_corner_radius_px: 8.0,
        doodles: [crate::render::FrostDoodleStamp::default(); 4],
    };
    lut.render_premultiplied_bgra(&frost, (1920.0, 1080.0), &mut buf);
    let w = FROST_CANVAS_W as usize;
    let center_a = buf[((FROST_CANVAS_H as usize / 2) * w + w / 2) * 4 + 3];
    let corner_a = buf[3];
    assert_eq!(center_a, 0, "active window center must have 0 alpha");
    assert!(
        corner_a > 40,
        "outer frosted corner must have visible alpha: {corner_a}"
    );
}

#[test]
fn frost_lut_doodles_carve_snowflake_and_heart_in_frosted_area() {
    use crate::render::FrostDoodleStamp;
    let lut = FrostPatternLut::new(FROST_CANVAS_W, FROST_CANVAS_H);
    let mut base = vec![0u8; lut.byte_len()];
    let mut with_doodle = vec![0u8; lut.byte_len()];
    let mut frost = FrostFieldVisual {
        cols: FROST_GRID_COLS as u16,
        rows: FROST_GRID_ROWS as u16,
        opacity_scale: 0.85,
        color_rgba: [215, 236, 255, 255],
        cells: crate::render::FrostCells([220; crate::render::FROST_GRID_CELLS]),
        clear_rect_px: None,
        clear_feather_px: 0.0,
        clear_corner_radius_px: 0.0,
        doodles: [FrostDoodleStamp::default(); 4],
    };
    lut.render_premultiplied_bgra(&frost, (1920.0, 1080.0), &mut base);
    frost.doodles[0] = FrostDoodleStamp {
        kind: 1,
        center_px: [240.0, 240.0],
        radius_px: 52.0,
        rotation_rad: 0.0,
        progress: 1.0,
        alpha: 1.0,
    };
    frost.doodles[1] = FrostDoodleStamp {
        kind: 2,
        center_px: [480.0, 240.0],
        radius_px: 52.0,
        rotation_rad: 0.0,
        progress: 1.0,
        alpha: 1.0,
    };
    lut.render_premultiplied_bgra(&frost, (1920.0, 1080.0), &mut with_doodle);
    let diff_px = base
        .chunks_exact(4)
        .zip(with_doodle.chunks_exact(4))
        .filter(|(a, b)| a[3] != b[3])
        .count();
    assert!(
        diff_px > 20,
        "doodles must visibly alter frosted glass alpha pixels, got {diff_px}"
    );
}

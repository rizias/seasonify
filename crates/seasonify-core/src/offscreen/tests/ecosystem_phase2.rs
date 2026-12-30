use super::*;

fn v095_phase2_showcase_entities() -> Vec<crate::render::EntityVisual> {
    vec![
        showcase_spruce(122.0, 120.0, 0.5),
        showcase_entity(
            (108.0, 92.0, true, 1.0),
            (12, 1),
            rig_preview(
                "forest.woodpecker",
                crate::world::AnimSlot::Interact,
                0.25,
                0,
            ),
        ),
        showcase_entity(
            (186.0, 232.0, true, 1.15),
            (2, 2),
            rig_preview(
                "critter.earthworm",
                crate::world::AnimSlot::Move,
                0.6 * 4.2 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (356.0, 232.0, true, 1.0),
            (22, 3),
            rig_preview("vehicle.retro-tram", crate::world::AnimSlot::Move, 0.25, 0),
        ),
        showcase_entity(
            (586.0, 232.0, true, 1.0),
            (21, 4),
            rig_preview(
                "vehicle.leaf-sweeper",
                crate::world::AnimSlot::Move,
                0.25,
                0,
            ),
        ),
    ]
}

fn build_v095_phase2_showcase_frame() -> crate::render::MonitorFrame {
    use crate::render::CoverVisual;
    use crate::world::SurfaceRenderStyle;

    crate::render::MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 720,
        height_px: 260,
        dpi: Dpi { x: 144, y: 144 },
        theme: crate::RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: vec![
            crate::render::CoverVisual {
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
                        token: 1,
                        generation: 1,
                    },
                },
                origin_x: 36.0,
                baseline_y: 120.0,
                segment_px: 8.0,
                heights: vec![7.0; 24],
            },
            CoverVisual {
                surface: SurfaceKey::Taskbar {
                    monitor: MonitorInstanceId(1),
                },
                origin_x: 20.0,
                baseline_y: 232.0,
                segment_px: 6.0,
                heights: (0..112)
                    .map(|i| 10.0 + ((i as f32 * 0.65).sin() * 0.5 + 0.5) * 9.0)
                    .collect(),
                medium_id: "builtin.grass".into(),
                sprite: None,
                render_style: SurfaceRenderStyle::GrassBlades,
                wind_phase: 0.9,
                sway_amp: 3.4,
                primary_rgba: [79, 168, 75, 255],
                highlight_rgba: [134, 216, 108, 255],
                shadow_rgba: [42, 106, 48, 240],
                base_rgba: [74, 58, 42, 220],
            },
        ],
        particles: vec![showcase_particle(
            "builtin.spark",
            crate::geometry::LocalPointPx { x: 105.0, y: 74.0 },
            2.2,
            0.4,
            0.95,
        )],
        decor: vec![],

        entities: v095_phase2_showcase_entities(),
        atmosphere: Vec::new(),
    }
}

#[test]
fn v095_phase2_ecosystem_showcase_renders_woodpecker_tram_sweeper_grass_worm_in_cozy_and_pixelart()
{
    let mut painter = WinterScenePainter::new();
    let mut frame = build_v095_phase2_showcase_frame();

    let mut cozy = SoftwareSurface::new(720, 260);
    painter.draw(&frame, &mut cozy).unwrap();
    assert!(
        cozy.non_transparent_count(80, 40, 165, 130) > 600,
        "spruce + woodpecker"
    );
    assert!(
        cozy.non_transparent_count(165, 195, 220, 240) > 120,
        "earthworm + grass"
    );
    assert!(
        cozy.non_transparent_count(290, 160, 440, 240) > 1200,
        "retro tram"
    );
    assert!(
        cozy.non_transparent_count(530, 175, 650, 240) > 700,
        "leaf sweeper"
    );

    frame.theme = crate::RenderThemeId::PixelArt;
    let mut px = SoftwareSurface::new(720, 260);
    painter.draw(&frame, &mut px).unwrap();
    assert!(
        px.non_transparent_count(290, 160, 440, 240) > 1000,
        "pixel-art retro tram"
    );

    if let Ok(dir) = std::env::var("SEASONIFY_DUMP_PNG_DIR") {
        let p = std::path::Path::new(&dir);
        let _ = std::fs::create_dir_all(p);
        let _ = std::fs::write(
            p.join("v095_showcase_cozy.png"),
            cozy.to_png_over_bg(24, 34, 52),
        );
        let _ = std::fs::write(
            p.join("v095_showcase_pixelart.png"),
            px.to_png_over_bg(24, 34, 52),
        );
    }
}

fn v100_four_seasons_cover() -> Vec<crate::render::CoverVisual> {
    use crate::render::CoverVisual;
    use crate::world::SurfaceRenderStyle;

    let grass_heights: Vec<f32> = (0..64)
        .map(|i| {
            if i < 22 {
                6.0
            } else {
                14.0 + ((i as f32 * 0.65).sin() * 0.5 + 0.5) * 9.0
            }
        })
        .collect();
    let leaf_heights: Vec<f32> = (0..48)
        .map(|i| 4.0 + ((i as f32 * 0.45).sin() * 0.5 + 0.5) * 6.0)
        .collect();

    vec![
        CoverVisual {
            surface: SurfaceKey::Taskbar {
                monitor: MonitorInstanceId(1),
            },
            origin_x: 0.0,
            baseline_y: 232.0,
            segment_px: 8.5,
            heights: grass_heights,
            medium_id: "builtin.grass".into(),
            sprite: None,
            render_style: SurfaceRenderStyle::GrassBlades,
            wind_phase: 0.7,
            sway_amp: 3.0,
            primary_rgba: [79, 168, 75, 255],
            highlight_rgba: [134, 216, 108, 255],
            shadow_rgba: [42, 106, 48, 240],
            base_rgba: [74, 58, 42, 220],
        },
        CoverVisual {
            surface: SurfaceKey::Taskbar {
                monitor: MonitorInstanceId(1),
            },
            origin_x: 544.0,
            baseline_y: 232.0,
            segment_px: 7.0,
            heights: leaf_heights,
            medium_id: "builtin.leaves".into(),
            sprite: None,
            render_style: SurfaceRenderStyle::ScatteredLeaves,
            wind_phase: 0.9,
            sway_amp: 1.4,
            primary_rgba: [216, 118, 42, 245],
            highlight_rgba: [242, 174, 58, 248],
            shadow_rgba: [152, 68, 28, 225],
            base_rgba: [152, 68, 28, 225],
        },
    ]
}

pub(super) fn rig_preview(
    id: &str,
    slot: crate::world::AnimSlot,
    progress: f32,
    stage: u8,
) -> crate::EntityVisual {
    let registry = showcase_registry();
    let visual = registry
        .get_entity(id)
        .and_then(|entity| {
            registry.preview_rig_pose(
                entity,
                slot,
                progress,
                stage,
                1.0,
                crate::render::RenderThemeId::CompactCozy,
            )
        })
        .unwrap_or_else(|| panic!("missing built-in rig for {id}"));
    let mut entity = crate::EntityVisual::preview(
        registry,
        id,
        crate::LocalPointPx { x: 0.0, y: 0.0 },
        1.0,
        visual,
    )
    .unwrap_or_else(|| panic!("missing compiled showcase entity {id}"));
    entity.stage = stage;
    entity
}

pub(super) fn showcase_spruce(x: f32, y: f32, elapsed_sec: f32) -> crate::render::EntityVisual {
    let id = "flora.spruce-tree";
    showcase_entity(
        (x, y, true, 1.0),
        (-18, 0),
        anchored_preview(id, 0, 0, 0.0, elapsed_sec),
    )
}

pub(super) fn anchored_preview(
    id: &str,
    stage: u8,
    charges: u8,
    sway: f32,
    elapsed_sec: f32,
) -> crate::EntityVisual {
    let registry = showcase_registry();
    let visual = registry
        .get_entity(id)
        .and_then(|entity| {
            registry.preview_anchored_rig(
                entity,
                stage,
                charges,
                sway,
                elapsed_sec,
                crate::RenderThemeId::CompactCozy,
            )
        })
        .unwrap_or_else(|| panic!("missing built-in anchored rig for {id}"));
    let mut entity = crate::EntityVisual::preview(
        registry,
        id,
        crate::LocalPointPx { x: 0.0, y: 0.0 },
        1.0,
        visual,
    )
    .unwrap_or_else(|| panic!("missing compiled showcase entity {id}"));
    entity.stage = stage;
    entity
}

fn v100_four_seasons_entities() -> Vec<crate::render::EntityVisual> {
    use crate::world::AnimSlot;

    vec![
        showcase_entity(
            (82.0, 232.0, true, 1.1),
            (6, 1),
            rig_preview("critter.meadow-frog", AnimSlot::Crouch, 0.15, 0),
        ),
        showcase_entity(
            (162.0, 122.0, true, 1.15),
            (14, 2),
            rig_preview(
                "insect.monarch-butterfly",
                AnimSlot::Airborne,
                0.35 * 8.0 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (245.0, 232.0, true, 1.0),
            (21, 3),
            rig_preview(
                "vehicle.garden-lawnmower",
                crate::world::AnimSlot::Move,
                0.25,
                0,
            ),
        ),
        showcase_entity(
            (382.0, 232.0, true, 1.05),
            (8, 4),
            rig_preview(
                "pet.ginger-cat",
                AnimSlot::Move,
                0.9 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (472.0, 232.0, true, 1.05),
            (8, 5),
            rig_preview("pet.ginger-cat", AnimSlot::Sleep, 0.18, 0),
        ),
        showcase_entity(
            (584.0, 232.0, true, 1.05),
            (9, 6),
            rig_preview(
                "pet.corgi-dog",
                AnimSlot::React,
                1.1 / std::f32::consts::TAU,
                0,
            ),
        ),
        showcase_entity(
            (748.0, 232.0, true, 1.0),
            (21, 7),
            rig_preview("vehicle.leaf-blower", crate::world::AnimSlot::Move, 0.25, 0),
        ),
    ]
}

pub(super) fn build_v100_four_seasons_frame() -> crate::render::MonitorFrame {
    crate::render::MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 880,
        height_px: 260,
        dpi: Dpi { x: 144, y: 144 },
        theme: crate::RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: v100_four_seasons_cover(),
        decor: vec![],
        particles: vec![],

        entities: v100_four_seasons_entities(),
        atmosphere: Vec::new(),
    }
}

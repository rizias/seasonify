use super::*;

pub(in crate::regression) fn build_seasonal_scene_frame(
    season: SeasonId,
    theme: RenderThemeId,
) -> MonitorFrame {
    let mut world = SimulationWorld::new(2026);
    let mon = mon_1080p_96dpi();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            win_rect(1, 140, 260, 780, 680, true),
            win_rect(2, 1020, 320, 1740, 780, false),
        ],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut preset = PresetDefinition::cozy_winter().spec;
    preset.theme = theme;
    preset.climate_mode = ClimateMode::Fixed { season };
    preset.precipitation = PrecipitationMode::Auto;
    preset.holiday_policy = if season == SeasonId::Winter {
        HolidayPolicy::AlwaysOn
    } else {
        HolidayPolicy::Off
    };
    preset.layers.holiday_garlands = season == SeasonId::Winter;
    let frames = step_n(&mut world, 180, &obs, &prefs, &preset);
    let Some(first) = frames.into_iter().next() else {
        panic!("180-tick seasonal scene produced zero frames");
    };
    first
}

pub(super) fn empty_canvas_frame(
    width_px: u32,
    height_px: u32,
    dpi_x: u32,
    theme: RenderThemeId,
) -> MonitorFrame {
    MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px,
        height_px,
        dpi: Dpi { x: dpi_x, y: dpi_x },
        theme,
        clear_surface: false,
        cover: Vec::new(),
        particles: Vec::new(),
        decor: Vec::new(),
        entities: Vec::new(),
        atmosphere: Vec::new(),
    }
}

pub(super) fn populate_special_portrait(
    reg: &ContentRegistry,
    spec: &PortraitFileSpec,
    phase: &PortraitPhaseParams,
    pos: LocalPointPx,
    frame: &mut MonitorFrame,
) -> bool {
    match spec.species_id.as_str() {
        "flora.swaying-grass" => {
            frame.cover.push(build_portrait_grass_strip(pos, phase));
            true
        }
        "prop.snowman" => {
            let filled = [
                phase.stacked_balls >= 1,
                phase.stacked_balls >= 2,
                phase.stacked_balls >= 3,
                phase.left_arm,
                phase.right_arm,
                phase.carrot,
                phase.has_hat,
            ];
            let state = crate::world::systems::emit_system::AssemblyPose {
                filled: filled.iter().enumerate().fold(
                    crate::world::PartMask::EMPTY,
                    |mut mask, (idx, &present)| {
                        if present {
                            mask.insert(idx);
                        }
                        mask
                    },
                ),
                stage: phase.stacked_balls,
                wave: phase.wave_phase,
                rotation: phase.roll_angle,
            };
            frame
                .entities
                .push(crate::world::systems::emit_system::fixture_entity(
                    reg,
                    &spec.species_id,
                    pos,
                    spec.scale,
                    state,
                    frame.theme,
                ));
            true
        }
        _ => false,
    }
}

fn build_portrait_grass_strip(pos: LocalPointPx, phase: &PortraitPhaseParams) -> CoverVisual {
    let heights = vec![
        12.0, 17.0, 22.0, 19.0, 26.0, 21.0, 28.0, 24.0, 27.0, 20.0, 25.0, 22.0, 26.0, 19.0, 23.0,
        18.0, 21.0, 16.0, 14.0, 11.0,
    ];
    CoverVisual {
        surface: SurfaceKey::Taskbar {
            monitor: MonitorInstanceId(1),
        },
        origin_x: pos.x,
        baseline_y: pos.y,
        segment_px: 4.6,
        heights,
        medium_id: "builtin.grass".into(),
        sprite: None,
        render_style: SurfaceRenderStyle::GrassBlades,
        wind_phase: phase.wind_phase,
        sway_amp: phase.sway_amp,
        primary_rgba: [79, 168, 75, 255],
        highlight_rgba: [134, 216, 108, 255],
        shadow_rgba: [42, 106, 48, 245],
        base_rgba: [74, 58, 42, 220],
    }
}

#[test]
fn assembled_portraits_match_the_original_rgba_pixels() {
    use crate::regression::golden::{decode_png_rgba, surface_to_rgba};
    let reg = ContentRegistry::with_built_ins();
    let spec = load_portrait_spec("prop.snowman");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/golden/portraits")
        .join(&spec.species_id);
    for (name, theme) in GOLDEN_THEMES {
        for phase in 0..spec.phases.len() {
            let frame = build_portrait_frame(&reg, &spec, phase, theme);
            let actual = surface_to_rgba(&super::super::render_to_surface(&frame));
            let bytes = std::fs::read(dir.join(format!("{name}-{phase}.png")))
                .unwrap_or_else(|e| panic!("read portrait: {e}"));
            let (_, _, expected) =
                decode_png_rgba(&bytes).unwrap_or_else(|e| panic!("decode portrait: {e}"));
            assert_eq!(actual.len(), expected.len());
            let first_difference = actual
                .chunks_exact(4)
                .zip(expected.chunks_exact(4))
                .position(|(a, b)| a != b);
            assert!(
                first_difference.is_none(),
                "{name} phase {phase} differs at pixel {first_difference:?}"
            );
        }
    }
}

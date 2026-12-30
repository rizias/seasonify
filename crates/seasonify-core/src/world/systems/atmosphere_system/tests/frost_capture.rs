use super::*;

pub(super) fn dump_v40_frost_showcase(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &crate::config::AppPreferences,
    scene: &EditablePreset,
    out_dir: &std::path::Path,
) {
    let _ = std::fs::create_dir_all(out_dir);
    let mut painter = WinterScenePainter::new();
    let mut s1 = SoftwareSurface::new(960, 540);
    let mut s2 = SoftwareSurface::new(960, 540);
    let mut frames = Vec::new();
    *world = SimulationWorld::new(2026);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, _) = ContentRegistry::load_with_dir(&packs_dir);
    world.set_content_registry(std::sync::Arc::new(reg));
    let mut local_prefs = prefs.clone();
    local_prefs.inactive_frost_delay_sec = 3;
    for f in 0..210u64 {
        obs.seq = f + 1;
        obs.cursor = if (82..=114).contains(&f) {
            let u = (f - 82) as f32 / 32.0;
            Some(CursorSample {
                pos: DesktopPointPx {
                    x: (1040.0 + u * 780.0) as i32,
                    y: (420.0 - u * 300.0) as i32,
                },
                observed_ms: f * 50,
            })
        } else {
            None
        };
        if f == 116 {
            obs.windows_front_to_back = vec![
                frost_win(3, DesktopRectPx::new(1020, 54, 1860, 460), true),
                frost_win(1, DesktopRectPx::new(36, 42, 470, 460), false),
                frost_win(2, DesktopRectPx::new(500, 56, 920, 450), false),
            ];
        }
        world.step_into(
            FixedTick {
                tick_index: f + 1,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: obs,
                preferences: &local_prefs,
                active_scene: scene,
            },
            &mut frames,
        );
        if frames.len() >= 2 {
            let _ = painter.draw(&frames[0], &mut s1);
            let _ = painter.draw(&frames[1], &mut s2);
            let mut combined = vec![0u8; 1920 * 540 * 4];
            for y in 0..540usize {
                let row_dst = y * 1920 * 4;
                let row_src = y * 960 * 4;
                combined[row_dst..row_dst + 960 * 4]
                    .copy_from_slice(&s1.pixels_bgra()[row_src..row_src + 960 * 4]);
                combined[row_dst + 960 * 4..row_dst + 1920 * 4]
                    .copy_from_slice(&s2.pixels_bgra()[row_src..row_src + 960 * 4]);
            }
            let _ = std::fs::write(out_dir.join(format!("frost_{f:03}.bgra")), &combined);
        }
    }
}

pub(super) fn dump_v41_tale_showcase(scene: &EditablePreset, out_dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let mut world = SimulationWorld::new(2027);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, _) = ContentRegistry::load_with_dir(&packs_dir);
    world.set_content_registry(std::sync::Arc::new(reg));
    let prefs = AppPreferences {
        exclusive_world_pack_id: Some("hedgehog-tale".into()),
        inactive_frost_mode: InactiveFrostMode::Off,
        ..AppPreferences::default()
    };
    let mon = frost_mon(1, 0, 1280, 540);
    let win = DesktopRectPx::new(60, 84, 1220, 410);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![frost_win(1, win, true)],
        cursor: None,
    };
    let mut painter = WinterScenePainter::new();
    let mut surf = SoftwareSurface::new(1280, 540);
    let mut frames = Vec::new();
    for f in 0..360u64 {
        obs.seq = f + 1;
        obs.cursor = (40..=55).contains(&f).then_some(CursorSample {
            pos: DesktopPointPx { x: 640, y: 84 },
            observed_ms: f * 50,
        });
        world.step_into(
            FixedTick {
                tick_index: f + 1,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: scene,
            },
            &mut frames,
        );
        if !frames.is_empty() {
            let _ = painter.draw(&frames[0], &mut surf);
            let _ = std::fs::write(
                out_dir.join(format!("tale_{f:03}.bgra")),
                surf.pixels_bgra(),
            );
        }
    }
}

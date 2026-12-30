use super::*;

pub(super) fn build_perf_bench_observation() -> (MonitorState, MonitorState, DesktopObservation) {
    let mon1 = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("BENCH-M1".into()),
        friendly_name: "Bench Primary".into(),
        bounds: DesktopRectPx::new(0, 0, 1920, 1080),
        work_area: DesktopRectPx::new(0, 0, 1920, 1040),
        taskbar_rect: Some(DesktopRectPx::new(0, 1040, 1920, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let mon2 = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("BENCH-M2".into()),
        friendly_name: "Bench Secondary".into(),
        bounds: DesktopRectPx::new(1920, 0, 3840, 1080),
        work_area: DesktopRectPx::new(1920, 0, 3840, 1040),
        taskbar_rect: Some(DesktopRectPx::new(1920, 1040, 3840, 1080)),
        dpi: Dpi { x: 120, y: 120 },
    };
    let make_win = |token: u64, rect: DesktopRectPx, is_foreground: bool| WindowSurface {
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
        is_foreground,
        is_maximized_with_chrome: false,
    };
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon1.clone(), mon2.clone()],
        windows_front_to_back: vec![
            make_win(101, DesktopRectPx::new(180, 220, 1280, 860), true),
            make_win(102, DesktopRectPx::new(2100, 240, 3300, 880), false),
        ],
        cursor: None,
    };
    (mon1, mon2, obs)
}

fn summarize_samples_ms(samples: &mut [f64]) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    let avg_ms = samples.iter().sum::<f64>() / (samples.len().max(1) as f64);
    let p99_idx = ((samples.len() as f64) * 0.99).floor() as usize;
    let p99_ms = samples
        .get(p99_idx.min(samples.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0.0);
    (avg_ms, p99_ms)
}

pub(super) fn run_perf_bench(duration: Duration, stress_max: bool) -> String {
    let mut world = SimulationWorld::new(2026);
    let (mon1, mon2, obs) = build_perf_bench_observation();
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    if stress_max {
        scene.bird_count = 25;
        scene.intensity_pct = 100;
        scene.climate_mode = ClimateMode::Sandbox;
        scene.layers.storm_cloud = true;
        scene.layers.soft_lightning = true;
        scene.layers.flora_growth = true;
        scene.layers.seed_dispersal = true;
        scene.layers.micro_events = true;
    }

    let mut sim_samples_ms: Vec<f64> = Vec::with_capacity(4096);
    let mut render_samples_ms: Vec<f64> = Vec::with_capacity(256);
    let mut painter = WinterScenePainter::new();
    let mut surface = SoftwareSurface::new(1920, 1040);
    let mut frames = Vec::new();
    let mut last_entities = 0usize;
    let mut last_non_transparent_px = 0usize;
    let start = Instant::now();
    let mut tick_idx = 0u64;
    while start.elapsed() < duration || tick_idx < 120 {
        tick_idx += 1;
        let t0 = Instant::now();
        world.step_into(
            FixedTick {
                tick_index: tick_idx,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
        sim_samples_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        last_entities = frames.iter().map(|f| f.entities.len()).sum();

        if tick_idx.is_multiple_of(30)
            && let Some(frame0) = frames.first()
        {
            let r0 = Instant::now();
            let _ = painter.draw(frame0, &mut surface);
            render_samples_ms.push(r0.elapsed().as_secs_f64() * 1000.0);
            last_non_transparent_px = surface
                .pixels_bgra()
                .chunks_exact(4)
                .filter(|px| px[3] > 0)
                .count();
        }
    }

    let (sim_avg_ms, sim_p99_ms) = summarize_samples_ms(&mut sim_samples_ms);
    let (render_avg_ms, render_p99_ms) = summarize_samples_ms(&mut render_samples_ms);

    let mut taskbar_overlap_px = 0i64;
    for mon in [&mon1, &mon2] {
        if let Some(tb) = mon.taskbar_rect
            && mon.work_area.bottom > tb.top
        {
            taskbar_overlap_px += i64::from(mon.work_area.bottom - tb.top);
        }
    }

    format!(
        "{{\"stressMax\":{},\"frames\":{},\"renderFrames\":{},\"entities\":{},\"nonTransparentPx\":{},\"simAvgMs\":{:.3},\"simP99Ms\":{:.3},\"renderAvgMs\":{:.3},\"renderP99Ms\":{:.3},\"avgMs\":{:.3},\"p99Ms\":{:.3},\"taskbarOverlapPx\":{}}}",
        stress_max,
        sim_samples_ms.len(),
        render_samples_ms.len(),
        last_entities,
        last_non_transparent_px,
        sim_avg_ms,
        sim_p99_ms,
        render_avg_ms,
        render_p99_ms,
        sim_avg_ms,
        sim_p99_ms,
        taskbar_overlap_px
    )
}

pub(super) fn format_pack_validation_report(path: &Path) -> Result<String, String> {
    let report = validate_pack_file(path)?;
    Ok(format!(
        "PACK VALIDATION PASS: id='{}' format={} version={} entities={} rigs={} clips={} atlases={} ipc_catalog_bytes={}",
        report.pack_id,
        report.format,
        report.version,
        report.entities_count,
        report.rigs_count,
        report.clips_count,
        report.atlases_checked,
        report.estimated_catalog_wire_bytes
    ))
}

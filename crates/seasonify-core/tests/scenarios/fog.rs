use super::*;

#[test]
fn scenario_s3_foggy_town() {
    std::thread::scope(|scope| {
        for seed in SEEDS {
            scope.spawn(move || verify_town(seed));
        }
    });
}

fn verify_town(seed: u64) {
    let mut p = FrameProbe::example(seed, "foggy-town");
    p.obs.monitors.push(monitor(2, 800));
    p.prefs.max_entities = 16;
    p.world.apply_world_preferences(&p.prefs);
    let mut nurses = std::collections::HashMap::new();
    for _ in 0..3600 {
        p.advance(1);
        for nurse in p
            .frames
            .iter()
            .flat_map(|f| &f.entities)
            .filter(|e| e.entity_id.as_ref() == "foggy.nurse")
        {
            let (last, still, samples) = nurses.entry(nurse.id).or_insert((None, 0, 0));
            if let Some(x) = last.replace(nurse.pos.x) {
                *samples += 1;
                if (x - nurse.pos.x).abs() < 0.001 {
                    *still += 1;
                }
            }
        }
    }
    assert!(!nurses.is_empty());
    for (_, still, samples) in nurses.values() {
        let fraction = *still as f32 / *samples as f32;
        assert!(
            (0.1..=0.6).contains(&fraction),
            "seed {seed}, stationary {fraction}"
        );
    }
    assert!(
        p.frames.iter().any(|f| f.cover.iter().any(|c| {
            matches!(c.surface, SurfaceKey::Taskbar { .. })
                && c.medium_id == "foggy.ash-layer"
                && c.heights.iter().any(|h| *h > 0.0)
        })),
        "no taskbar deposit for seed {seed}"
    );
    p.scene.particle_density_pct = 0;
    verify_crossings(&mut p, seed);
}

fn verify_crossings(p: &mut FrameProbe, seed: u64) {
    const TICKS: usize = 4 * 3600 * 20;
    let mut count = 0;
    let mut active: Option<(EntityInstanceId, f32)> = None;
    for tick in 0..TICKS + 90 * 20 {
        p.tick += 1;
        p.obs.seq += 1;
        p.world.step_into(
            FixedTick {
                tick_index: p.tick,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: &p.obs,
                preferences: &p.prefs,
                active_scene: &p.scene,
            },
            &mut p.frames,
        );
        let giant = p
            .frames
            .iter()
            .flat_map(|f| f.entities.iter().map(move |e| (f.target, e)))
            .find(|(_, e)| e.entity_id.as_ref() == "foggy.night-porter");
        if let Some((id, x)) = active.take_if(|(id, _)| giant.is_none_or(|(_, e)| e.id != *id)) {
            assert!(x > 1600.0, "seed {seed}, {id:?} vanished at {x}");
            count += 1;
        }
        if tick >= TICKS && active.is_none() {
            break;
        }
        if let Some((monitor, e)) = giant {
            let x = e.pos.x
                + if monitor == MonitorInstanceId(1) {
                    0.0
                } else {
                    800.0
                };
            if let Some((_, last)) = active {
                assert!(
                    (0.0..=5.0).contains(&(x - last)),
                    "discontinuous crossing at {x}"
                );
            } else {
                assert!(x < 0.0, "giant entered inside the desktop at {x}");
            }
            active = Some((e.id, x));
        }
    }
    assert!(active.is_none(), "giant failed to leave the desktop");
    assert!((6..=18).contains(&count), "seed {seed}, {count} crossings");
}

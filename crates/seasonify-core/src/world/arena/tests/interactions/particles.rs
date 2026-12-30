use super::*;
use crate::world::systems::particle_system::pool::PARTICLE_CAPACITY;
use serde_json::json;
use std::sync::Arc;

fn particle_tick(
    reg: &Arc<ContentRegistry>,
    left_actor: &str,
    left_count: usize,
) -> Result<(crate::SimulationWorld, EntityInstanceId, Vec<MonitorFrame>), String> {
    let mut scene = make_summer_scene();
    scene.precipitation = PrecipitationMode::Off;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    let mut world = crate::SimulationWorld::new(42);
    world.set_content_registry(reg.clone());
    let arena = world.world_arena_mut();
    arena.set_entity_capacity(16);
    let mut obs = crate::DesktopObservation::default();
    if left_count > 0 {
        obs.monitors.push(test_mon(1, 0, 320, 200));
        for _ in 0..left_count {
            add(arena, reg, left_actor, 1, 120.0)?;
        }
    }
    obs.monitors.push(test_mon(2, 320, 320, 200));
    let source = add(arena, reg, "test.pulse", 2, 120.0)?;
    for (_, ent) in arena.entities.iter_mut() {
        ent.kin.pos[1] = 100.0;
    }
    let frames = world.step(
        crate::FixedTick {
            tick_index: 1,
            dt_sec: crate::FixedTick::HZ_60,
        },
        &crate::SimInput {
            observation: &obs,
            preferences: &crate::AppPreferences::default(),
            active_scene: &scene,
        },
    );
    Ok((world, source, frames))
}

#[test]
fn saturated_stage_commands_leave_the_other_monitors_entry_burst_and_rng_intact()
-> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = json!([{"id":"test.dot","shape":{"kind":"dot"},
        "colors":["#eab153","#fbead9"],"sizeDip":[2,4]}]);
    let right = &mut pack["entities"][2];
    right["lifecycle"] = json!({"stages":[{"id":"off"},{"id":"on","onEnter":[
        {"kind":"emitParticles","particle":"test.dot","count":24,"speedDipS":30}
    ]}]});
    right["behaviors"][0]["maxDurationSec"] = json!(0.01);
    right["behaviors"][0]["onComplete"] = json!([{"kind":"setStage","stage":"on"}]);
    let mut left = right.clone();
    left["id"] = json!("test.flood");
    left["lifecycle"]["stages"][1]["onEnter"] = json!([]);
    left["behaviors"][0]["onComplete"] = serde_json::Value::Array(
        ["on", "off"]
            .into_iter()
            .cycle()
            .take(32)
            .map(|stage| json!({"kind":"setStage","stage":stage}))
            .collect(),
    );
    pack["entities"][0] = left;
    let reg = Arc::new(registry_for(&pack.to_string(), false)?);
    let sample = |flood| -> Result<_, String> {
        let (world, source, frames) = particle_tick(&reg, "test.flood", if flood { 6 } else { 0 })?;
        let arena = world.world_arena();
        let actor = arena.entities.get(source).ok_or("lost right actor")?;
        assert_eq!(actor.life.stage, 1);
        assert_eq!(
            arena.commands.pending_deferred_len(),
            if flood { 128 } else { 0 }
        );
        assert_eq!(
            world.telemetry().deferred_commands,
            if flood { 128 } else { 0 }
        );
        assert_eq!(arena.commands.dropped_overflow_count(), 0);
        let right = frames
            .into_iter()
            .find(|f| f.target == MonitorInstanceId(2))
            .ok_or("missing right monitor")?;
        assert_eq!(
            right
                .particles
                .iter()
                .filter(|p| p.appearance.id == "test.dot")
                .count(),
            24
        );
        let rng = world
            .particle_rng_state(right.target)
            .ok_or("missing pool")?;
        Ok((right.particles, rng, actor.rng.state()))
    };
    assert_eq!(sample(false)?, sample(true)?);
    Ok(())
}

#[test]
fn saturated_rule_bursts_preserve_other_monitor_particles_and_pool_rng() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = json!([{"id":"test.dot","shape":{"kind":"dot"},
        "colors":["#eab153","#fbead9"],"sizeDip":[2,4]}]);
    let rule = &mut pack["entities"][2]["behaviors"][0];
    rule["maxDurationSec"] = json!(0.01);
    let burst = json!({"kind":"emitParticles","particle":"test.dot","count":24,"speedDipS":30});
    rule["onComplete"] = serde_json::Value::Array(vec![burst; 32]);
    let reg = Arc::new(registry_for(&pack.to_string(), false)?);
    let sample = |left| -> Result<_, String> {
        let (world, _, mut frames) = particle_tick(&reg, "test.pulse", if left { 3 } else { 0 })?;
        let right = frames.pop().ok_or("missing right monitor")?;
        assert_eq!(right.target, MonitorInstanceId(2));
        let dots = |frame: &MonitorFrame| {
            frame
                .particles
                .iter()
                .filter(|p| p.appearance.id == "test.dot")
                .count()
        };
        assert_eq!(dots(&right), 32 * 24);
        if left {
            assert_eq!(dots(&frames[0]), PARTICLE_CAPACITY);
        }
        let commands = world.world_arena().commands();
        assert_eq!(commands.pending_deferred_len(), 0);
        assert_eq!(commands.dropped_overflow_count(), 0);
        let state = world
            .particle_rng_state(right.target)
            .ok_or("missing pool")?;
        Ok((right.particles, state))
    };
    assert_eq!(sample(false)?, sample(true)?);
    Ok(())
}

#[test]
fn transition_entry_death_and_animation_bursts_arrive_in_the_triggering_tick() -> Result<(), String>
{
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = json!([{"id":"test.dot","shape":{"kind":"dot"}}]);
    let burst =
        |count| json!({"kind":"emitParticles","particle":"test.dot","count":count,"speedDipS":30});
    pack["animations"] = json!([{
        "id":"test.clip", "durationSec":1,
        "boneTracks":[{"bone":"extended-hind-leg","keyframes":[{"timeSec":0}]}],
        "events":[{"timeSec":0.01,"effect":burst(8)}]
    }]);
    let food = &mut pack["entities"][1];
    food["health"] = json!({"max":1, "onDeath":[burst(4)]});
    food["lifecycle"]["stages"] = json!([
        {"id":"fresh","next":[{"to":"spent","when":{"kind":"day"},"effects":[burst(1)]}]},
        {"id":"spent","clip":"test.clip","onEnter":[burst(2)]}
    ]);
    let reg = registry_for(&pack.to_string(), false)?;
    let dot = reg.particle_id_for("test.dot").ok_or("missing particle")?;
    let mon = test_mon(1, 0, 1920, 1080);
    let active = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let mut ctx = context(&reg, &scene, &active, &climate);
    let mut arena = WorldArena::new();
    add(&mut arena, &reg, "test.food", 1, 120.0)?;
    let dying = add(&mut arena, &reg, "test.food", 1, 180.0)?;
    arena.entities.get_mut(dying).ok_or("missing food")?.life.hp = 0.0;
    for expected in [1 + 2 + 4 + 8, 0] {
        let output = arena.step_with_context(&ctx);
        assert_eq!(
            output
                .emitted_particles
                .iter()
                .filter(|(_, p)| p.def_id == dot)
                .count(),
            expected
        );
        ctx.tick_index += 1;
    }
    Ok(())
}

#[test]
fn continuous_emitter_rate_and_per_monitor_budget_scale_together() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = json!([{"id":"test.dot","shape":{"kind":"dot"}}]);
    pack["entities"][1]["emitters"] = json!([{"particle":"test.dot","ratePerSec":40}]);
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let active = [&mon];
    let climate = summer_climate(false);
    let mut scene = make_summer_scene();
    for (pct, count, limit) in [(0, 0, 0), (50, 1, 600), (100, 2, 1200), (200, 4, 2400)] {
        scene.particle_density_pct = pct;
        let mut arena = WorldArena::new();
        add(&mut arena, &reg, "test.food", 1, 120.0)?;
        let ctx = context(&reg, &scene, &active, &climate);
        let output = arena.step_with_context(&ctx);
        assert_eq!(output.emitted_particles.len(), count);
        assert_eq!(output.remaining_particles(mon.id) + count, limit);
    }
    Ok(())
}

#[test]
fn dense_ornament_emitters_stop_work_at_each_monitor_quota() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    pack["particles"] = json!([{"id":"test.dot","shape":{"kind":"dot"}}]);
    let ornament = json!({"everyDip":6,"shape":{"kind":"dot"},"colors":["#ffffff"],
        "emitter":{"particle":"test.dot","ratePerSec":60}});
    pack["decor"] = serde_json::Value::Array(
        (0..64)
            .map(|i| {
                json!({
                    "id":format!("test.strand-{i}"), "kind":"strand","attachTo":["screenTop"],
                    "strand":{"segmentDip":10,"rope":{"widthDip":1,"colors":["#123456"]},
                              "ornaments":vec![ornament.clone();32]}
                })
            })
            .collect(),
    );
    let reg = registry_for(&pack.to_string(), false)?;
    let monitors = [test_mon(1, 0, 1920, 1080), test_mon(2, 1920, 1920, 1080)];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let mut arena = WorldArena::new();
    let active = [&monitors[0], &monitors[1]];
    let ctx = context(&reg, &scene, &active, &climate);
    let output = arena.step_with_context(&ctx);
    for mon in &monitors {
        assert_eq!(
            output
                .emitted_particles
                .iter()
                .filter(|(id, _)| *id == mon.id)
                .count(),
            PARTICLE_CAPACITY
        );
    }
    assert_eq!(arena.decor.ornament_samples, 2 * PARTICLE_CAPACITY / 3);
    Ok(())
}

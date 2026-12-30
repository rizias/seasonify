use super::*;

#[test]
fn spruce_toggle_does_not_disable_growth_gated_flora() -> Result<(), String> {
    let reg = ContentRegistry::with_built_ins();
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    scene.layers.spruce_tree = false;
    scene.layers.flora_growth = true;
    let climate = summer_climate(false);
    let mut world = WorldArena::new();
    let bush = reg.def_id_for("flora.berry-bush").ok_or("missing bush")?;
    let flower = reg.def_id_for("flora.dandelion").ok_or("missing flower")?;
    for enabled in [true, false] {
        scene.layers.flora_growth = enabled;
        let ctx = context(&reg, &scene, &monitors, &climate);
        world.step_with_context(&ctx);
        for id in [bush, flower] {
            assert_eq!(world.entities.iter().any(|(_, e)| e.def == id), enabled);
        }
    }
    Ok(())
}

#[test]
fn liveliness_changes_completed_rule_frequency() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let climate = summer_climate(false);
    let cover = CoverField::default();
    let count = |pct| -> Result<usize, String> {
        let mut scene = make_summer_scene();
        scene.creature_liveliness_pct = pct;
        let ctx = context(&reg, &scene, &monitors, &climate);
        let mut sys = build_sys_tick_ctx(&ctx, 1.0 / 60.0, 42, &cover);
        let mut world = WorldArena::new();
        add(&mut world, &reg, "test.pulse", 1, 40.0)?;
        let mut n = 0;
        for tick in 1..=600 {
            sys.tick_index = tick;
            world.side_effects.begin_tick(&monitors);
            think(&mut world, &sys);
            apply(&mut world, &sys);
            n += world.side_effects.visual_waves.len();
        }
        Ok(n)
    };
    let quiet = count(0)?;
    let active = count(100)?;
    assert!(
        quiet > 0 && active > quiet * 2,
        "quiet {quiet} active {active}"
    );
    Ok(())
}

#[test]
fn actual_window_events_survive_anchor_loss_and_do_not_leak() -> Result<(), String> {
    let reg = registry(false)?;
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let mut ctx = context(&reg, &scene, &monitors, &climate);
    let cover = CoverField::default();
    let mut world = WorldArena::new();
    let a = make_test_window(1, DesktopRectPx::new(0, 200, 600, 500), false);
    let b = make_test_window(2, DesktopRectPx::new(700, 300, 1200, 600), false);
    let left = add(&mut world, &reg, "test.consumer", 1, 100.0)?;
    let right = add(&mut world, &reg, "test.consumer", 1, 800.0)?;
    for (id, win) in [(left, a.id), (right, b.id)] {
        world.entities.get_mut(id).ok_or("missing guest")?.anchor = Anchor::Surface {
            surface: SurfaceRef::WindowTop(win),
            offset_x: 100.0,
        };
    }
    let mut minimized = a.clone();
    minimized.is_minimized = true;
    let initial = [a.clone(), b.clone()];
    let shifted = [
        make_test_window(1, DesktopRectPx::new(30, 200, 630, 500), false),
        b.clone(),
    ];
    let next = [minimized, b.clone()];
    let last = [b];
    for (windows, event) in [
        (&initial[..], None),
        (&shifted[..], Some(HostWindowTrigger::Dragged)),
        (&initial[..], Some(HostWindowTrigger::Shaken)),
        (&next[..], Some(HostWindowTrigger::Minimized)),
        (&last[..], Some(HostWindowTrigger::Closed)),
    ] {
        ctx.windows = windows;
        let sys = build_sys_tick_ctx(&ctx, 0.05, 42, &cover);
        if event == Some(HostWindowTrigger::Closed) {
            world.entities.get_mut(left).ok_or("guest")?.anchor = Anchor::Surface {
                surface: SurfaceRef::WindowTop(a.id),
                offset_x: 100.0,
            };
        }
        reconcile_topology(
            &sys,
            &mut world.entities,
            &mut world.topology,
            &mut world.side_effects,
        );
        anchor_system(
            &sys,
            &mut world.entities,
            &world.topology,
            &mut world.side_effects,
        );
        for id in [left, right] {
            for trigger in [
                HostWindowTrigger::Minimized,
                HostWindowTrigger::Closed,
                HostWindowTrigger::Shaken,
                HostWindowTrigger::Dragged,
            ] {
                let triggered = event == Some(trigger)
                    || (event == Some(HostWindowTrigger::Shaken)
                        && trigger == HostWindowTrigger::Dragged);
                assert_eq!(
                    eval_entity_predicate(
                        &sys,
                        &mut world.entities,
                        &world.spatial_grid,
                        &world.topology,
                        id,
                        &TriggerPredicate::HostWindowEvent { event: trigger }
                    ),
                    id == left && triggered
                );
            }
        }
    }
    Ok(())
}

#[test]
fn dense_strands_share_a_bounded_monitor_ornament_budget() -> Result<(), String> {
    let mut pack: serde_json::Value = serde_json::from_str(PACK).map_err(|e| e.to_string())?;
    let ornament = serde_json::json!({"everyDip":6,"shape":{"kind":"dot"},"colors":["#ffffff"]});
    pack["decor"] = serde_json::Value::Array(
        (0..6)
            .map(|i| {
                serde_json::json!({
                    "id":format!("test.strand-{i}"), "kind":"strand","attachTo":["screenTop"],
                    "strand":{"segmentDip":10,"rope":{"widthDip":1,"colors":["#123456"]},
                              "ornaments":vec![ornament.clone();32]}
                })
            })
            .collect(),
    );
    let reg = registry_for(&pack.to_string(), false)?;
    let mon = test_mon(1, 0, 960, 600);
    let scene = make_summer_scene();
    let climate = summer_climate(false);
    let mut world = WorldArena::new();
    world.step_with_context(&context(&reg, &scene, &[&mon], &climate));
    let mut visuals = Vec::new();
    world.decor.emit(
        &ArenaEmitContext {
            visible_ledges: &[],
            monitors: std::slice::from_ref(&mon),
            monitor: &mon,
            scene: &scene,
            climate: &climate,
            registry: &reg,
        },
        &mut visuals,
    );
    assert!(visuals.iter().all(|v| v.ornaments.len() <= 256));
    assert_eq!(
        visuals.iter().map(|v| v.ornaments.len()).sum::<usize>(),
        1024
    );
    Ok(())
}

#[test]
fn arena_reuses_output_after_a_quiet_tick_and_preserves_every_burst() -> Result<(), String> {
    let reg = ContentRegistry::with_built_ins();
    let mon = test_mon(1, 0, 1920, 1080);
    let monitors = [&mon];
    let mut scene = make_summer_scene();
    for category in EntityCategory::ALL {
        scene
            .category_selections
            .insert(category, CategorySelection::Disabled);
    }
    let climate = summer_climate(false);
    let mut ctx = context(&reg, &scene, &monitors, &climate);
    let mut world = WorldArena::new();
    let particle_id = reg
        .particle_id_for("builtin.spark")
        .ok_or("missing particle")?
        .0;
    let mut storage = None;
    for count in [6, 0, 6] {
        if count > 0 {
            world.commands.push(
                0,
                WorldCommand::EmitParticles {
                    source: None,
                    monitor: mon.id,
                    particle_id,
                    pos: [100.0, 100.0],
                    speed_dip_s: 10.0,
                    count,
                    color_rgba: None,
                },
            );
        }
        let output = world.step_with_context(&ctx);
        let particles = &output.emitted_particles;
        assert_eq!(particles.len(), usize::from(count));
        let current = (particles.as_ptr(), particles.capacity());
        assert_eq!(*storage.get_or_insert(current), current);
        ctx.tick_index += 1;
    }
    Ok(())
}

#[test]
fn all_themes_share_precompiled_palettes_and_lookup_handles_mixed_case() -> Result<(), String> {
    let reg = registry(false)?;
    let compiled = reg.compiled_for("test.food").ok_or("missing food")?;
    let tag = reg.tags().lookup("test:food").ok_or("missing tag")?;
    assert_eq!(reg.tags().lookup("  TeSt:FoOd "), Some(tag));
    assert_eq!(reg.tags().lookup("not:KNOWN"), None);
    let snapshot = reg.clone();
    let copy = snapshot.compiled_for("test.food").ok_or("missing copy")?;
    for theme in [
        RenderThemeId::NeutralFluent,
        RenderThemeId::CompactCozy,
        RenderThemeId::PixelArt,
    ] {
        let spent = compiled.appearance.resolve(1, theme);
        assert!(std::sync::Arc::ptr_eq(
            spent,
            copy.appearance.resolve(1, theme)
        ));
        assert_eq!(
            spent.get("body").copied(),
            Some(crate::ColorRgba::from_u8(0x11, 0x22, 0x33, 255))
        );
        assert!(std::sync::Arc::ptr_eq(
            compiled.appearance.resolve(0, theme),
            compiled.appearance.resolve(2, theme)
        ));
    }
    Ok(())
}

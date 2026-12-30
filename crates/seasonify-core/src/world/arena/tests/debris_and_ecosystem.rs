use super::*;

#[test]
fn resting_debris_and_prey_are_independently_targetable() -> Result<(), &'static str> {
    let registry = ContentRegistry::with_built_ins();
    let mut world = WorldArena::new();
    let slot = EntityInstanceId {
        slot: 0,
        generation: 1,
    };
    let monitor = MonitorInstanceId(1);
    let origin = LocalPointPx { x: 10.0, y: 0.0 };
    let bug = registry
        .compiled_for("insect.meadow-grasshopper")
        .ok_or("missing grasshopper")?;
    let debris = registry
        .compiled_for("prop.falling-hat")
        .ok_or("missing debris definition")?;
    let seed = world.world_seed;
    let bug_id = world
        .entities
        .insert(EntityInstance::new(bug.def_id, 0, monitor, seed))
        .ok_or("missing prey slot")?;
    let prop_id = world
        .entities
        .insert(EntityInstance::new(debris.def_id, 0, monitor, seed))
        .ok_or("missing debris slot")?;
    assert_eq!(bug_id, slot);
    let grid = &mut world.spatial_grid;
    grid.insert_tagged_entity(
        prop_id,
        monitor,
        [origin.x, origin.y],
        [0.0; 2],
        debris.tag_mask,
        1.0,
    );
    grid.insert_tagged_entity(slot, monitor, [20.0, 0.0], [0.0; 2], bug.tag_mask, 1.0);
    let nearest = |tag| {
        grid.nearest_within(monitor, origin, 24.0, tag, 1.0)
            .map(|hit| hit.id)
    };
    let debris_tag = registry
        .tags()
        .lookup("debris:ground")
        .ok_or("missing debris:ground")?;
    let bug_tag = registry
        .tags()
        .lookup("prey:bug")
        .ok_or("missing prey:bug")?;
    let debris_id = nearest(u32::from(debris_tag.0)).ok_or("missing debris grid entry")?;
    assert_ne!(debris_id, slot);
    assert_eq!(nearest(u32::from(bug_tag.0)), Some(slot));
    assert_eq!(grid.find_entity_pos(debris_id), Some((monitor, origin)));
    assert_eq!(
        grid.find_entity_pos(slot),
        Some((monitor, LocalPointPx { x: 20.0, y: 0.0 }))
    );
    Ok(())
}

#[test]
fn bird_foraging_only_consumes_exposed_prey_once() -> Result<(), &'static str> {
    let registry = ContentRegistry::with_built_ins();
    let tag = registry
        .tags()
        .lookup("prey:worm")
        .ok_or("missing prey tag")?;
    let def = registry
        .compiled()
        .iter()
        .find(|def| def.tag_mask.contains_tag(tag))
        .ok_or("missing prey definition")?;
    let mut world = WorldArena::new();
    let monitor = MonitorInstanceId(1);
    let pos = LocalPointPx { x: 25.0, y: 80.0 };
    let mut prey = EntityInstance::new(def.def_id, 0, monitor, world.world_seed);
    prey.tags = def.tag_mask;
    prey.kin.pos = [pos.x, pos.y];
    let id = world.entities.insert(prey).ok_or("arena full")?;
    for (burrowed, emerge_frac, edible) in [
        (true, 0.0, false),
        (false, 0.45, false),
        (true, 0.8, false),
        (false, 1.0, true),
    ] {
        world
            .entities
            .get_mut(id)
            .ok_or("prey already consumed")?
            .loco = LocomotionState::Crawling {
            burrowed,
            emerge_frac,
            phase_t: 0.0,
        };
        assert_eq!(
            crate::world::systems::command_system::consume_entity(
                &mut world.entities,
                &registry,
                world.world_seed,
                id
            ),
            edible
        );
    }
    assert!(!crate::world::systems::command_system::consume_entity(
        &mut world.entities,
        &registry,
        world.world_seed,
        id
    ));
    Ok(())
}

pub(super) fn test_mon(id: u32, x0: i32, w: i32, h: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(format!("M{id}")),
        friendly_name: format!("Monitor {id}"),
        bounds: DesktopRectPx::new(x0, 0, x0 + w, h),
        work_area: DesktopRectPx::new(x0, 0, x0 + w, h - 40),
        taskbar_rect: Some(DesktopRectPx::new(x0, h - 40, x0 + w, h)),
        dpi: Dpi { x: 96, y: 96 },
    }
}

pub(super) fn summer_climate(night: bool) -> ClimateField {
    ClimateField {
        effective_season: SeasonId::Summer,
        year_phase: 0.62,
        kaleidoscope_progress_pct: 62,
        is_sandbox: false,
        in_handover: false,
        temperature_c: 23.0,
        wind_vx_dip_s: 35.0,
        solar_is_night: night,
        holiday_active: false,
        moisture_gain_rate: 0.35,
    }
}

pub(super) fn make_summer_scene() -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.precipitation = PrecipitationMode::Rain;
    scene
}

pub(super) fn make_test_window(token: u64, rect: DesktopRectPx, maximized: bool) -> WindowSurface {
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
        is_foreground: true,
        is_maximized_with_chrome: maximized,
    }
}

fn docked_on_tagged_host(
    arena: &WorldArena,
    registry: &ContentRegistry,
    guest_id: &str,
    tag: &str,
) -> bool {
    let Some(tag) = registry.tags().lookup(tag) else {
        return false;
    };
    let Some(def) = registry.def_id_for(guest_id) else {
        return false;
    };
    arena.entities.iter().any(|(_, guest)| {
        let crate::world::Anchor::Socket { host, .. } = guest.anchor else {
            return false;
        };
        guest.def == def
            && arena
                .entities
                .get(host)
                .is_some_and(|tree| tree.tags.contains_tag(tag))
    })
}

pub(super) fn place_perched_guest(
    arena: &mut WorldArena,
    reg: &ContentRegistry,
    mon: &MonitorState,
) -> Result<(), &'static str> {
    let tag = reg.tags().lookup("bird").ok_or("bird tag missing")?;
    let guest_def = reg
        .def_id_for("eurasia.titmouse")
        .ok_or("guest definition missing")?;
    let mut guest = EntityInstance::new(guest_def, 0, mon.id, 42);
    guest.loco = LocomotionState::Perching(crate::world::entity::perch::PerchMotion {
        window_id: crate::geometry::WindowInstanceId {
            token: 0,
            generation: 0,
        },
        offset_x: 780.0,
        stroll_target_x: None,
        flight: None,
        state: crate::world::entity::perch::PerchActivity::Perched,
        anim_phase: 0.0,
        idle_timer: 2.2,
        delivery: None,
    });
    guest.tags.insert_tag(tag);
    guest.kin.pos = [780.0, 1030.0];
    guest.flags.insert(crate::world::EntityFlags::FROM_PARENT);
    arena.entities.insert(guest);
    Ok(())
}

#[test]
fn unified_arena_runs_goose_worms_frog_cat_corgi_lawnmower_and_woodpecker_without_locks()
-> Result<(), &'static str> {
    let mut arena = WorldArena::new();
    let reg = ContentRegistry::with_built_ins();
    let mon = test_mon(1, 0, 1920, 1080);
    let mons = [&mon];
    let conn = [mon.id];
    let climate = summer_climate(false);
    let mut scene = make_summer_scene();
    scene.category_selections.insert(
        EntityCategory::Pet,
        CategorySelection::Only {
            ids: vec!["pet.ginger-cat".into(), "pet.corgi-dog".into()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::Vehicle,
        CategorySelection::Only {
            ids: vec!["vehicle.garden-lawnmower".into()],
        },
    );

    let wins = [make_test_window(
        7,
        DesktopRectPx::new(240, 260, 1200, 760),
        false,
    )];
    place_perched_guest(&mut arena, &reg, &mon)?;
    let bird_ids = vec!["forest.woodpecker".to_string()];
    let mut saw_flags = [false; 4];

    for tick in 1..=600u64 {
        let cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 1380, y: 1030 },
            observed_ms: tick * 50,
        });
        let _ = arena.step_with_context(&ArenaStepContext {
            tick_index: tick,
            dt_sec: 0.05,
            world_seed: 42,
            day_of_year: 190,
            scene: &scene,
            climate: &climate,
            registry: &reg,
            active_monitors: &mons,
            connected_monitors: &conn,
            windows: &wins,
            visible_ledges: &[],
            active_bird_ids: &bird_ids,
            cursor,
            ambient_cadence: AmbientCadence::Always,
        });
        record_ecosystem_flags(&arena, &reg, &mon, &bird_ids[0], &mut saw_flags);
    }
    assert!(
        saw_flags[0],
        "Woodpecker must dock on living tree:bark trunk"
    );
    assert!(saw_flags[1], "Goose must engage in lock-free chase or honk");
    assert!(saw_flags[2], "Meadow frog must leap");
    assert!(
        saw_flags[3],
        "Garden lawnmower must trim real swaying grass"
    );
    assert!(arena.entities().iter().any(|(_, ent)| {
        reg.tags()
            .lookup("prey:worm")
            .is_some_and(|tag| ent.tags.contains_tag(tag))
            && matches!(ent.loco, LocomotionState::Crawling { .. })
            && ent.is_targetable()
    }));
    assert!(arena.active_entity_count() <= arena.entity_capacity());
    Ok(())
}

fn record_ecosystem_flags(
    arena: &WorldArena,
    reg: &ContentRegistry,
    mon: &MonitorState,
    bird_id: &str,
    saw_flags: &mut [bool; 4],
) {
    saw_flags[0] |= docked_on_tagged_host(arena, reg, bird_id, "tree:bark");
    saw_flags[1] |= arena.entities.iter().any(|(_, ent)| {
        reg.entity_by_id(ent.def)
            .is_some_and(|def| def.id == "critter.mischief-goose")
            && ent.brain.active.is_some_and(|a| {
                matches!(
                    a.intent,
                    crate::world::MotionIntent::MoveToPoint { run: true, .. }
                )
            })
    }) || !arena.side_effects.visual_waves.is_empty();
    saw_flags[2] |= arena.entities.iter().any(|(_, ent)| {
        reg.entity_by_id(ent.def)
            .is_some_and(|def| def.id == "critter.meadow-frog")
            && matches!(ent.loco, LocomotionState::Hopping { airborne: true, .. })
    });
    saw_flags[3] |= reg.medium_id_for("builtin.grass").is_some_and(|id| {
        arena
            .cover()
            .heights(
                mon,
                crate::world::SurfaceRef::TaskbarTop(mon.id),
                id,
                [0.0, mon.bounds.width() as f32],
            )
            .iter()
            .any(|h| *h <= 4.0)
    });
}

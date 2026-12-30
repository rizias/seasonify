use super::*;

pub(super) fn emit_entities_snapshot(
    arena: &mut WorldArena,
    mon: &MonitorState,
    scene: &EditablePreset,
    climate: &ClimateField,
    reg: &ContentRegistry,
) -> Vec<EntityVisual> {
    let mut media = Vec::new();
    let mut ents = Vec::new();
    let mut atmosphere = Vec::new();
    arena.emit_with_context(
        &ArenaEmitContext {
            visible_ledges: &[],
            monitors: std::slice::from_ref(mon),
            monitor: mon,
            scene,
            climate,
            registry: reg,
        },
        &mut ArenaEmitBuffers {
            out_decor: &mut Vec::new(),
            out_cover: &mut media,
            out_entities: &mut ents,
            out_atmosphere: &mut atmosphere,
        },
    );
    ents
}

pub(super) fn record_visual_observations(
    ents: &[EntityVisual],
    seen_cols: &mut std::collections::BTreeSet<u16>,
    saw_custom_rig: &mut bool,
) {
    for ent in ents {
        if ent.entity_id.as_ref() == "pet.red-panda"
            && matches!(
                &ent.visual,
                EntityVisualKind::Rig { rig, .. } if rig.id == "custom.red-panda.rig"
            )
        {
            *saw_custom_rig = true;
        }
        if ent.entity_id.as_ref() == "insect.pixel-beetle"
            && let EntityVisualKind::Sprite {
                col,
                atlas: Some(_),
                ..
            } = &ent.visual
        {
            seen_cols.insert(*col);
        }
    }
}

pub(super) fn paint_entities_non_transparent(mon: &MonitorState, ents: Vec<EntityVisual>) -> bool {
    let frame = MonitorFrame {
        target: mon.id,
        topology_epoch: 1,
        width_px: 1024,
        height_px: 768,
        dpi: mon.dpi,
        theme: RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: Vec::new(),
        particles: Vec::new(),
        decor: Vec::new(),
        entities: ents,
        atmosphere: Vec::new(),
    };
    let mut surf = SoftwareSurface::new(1024, 768);
    assert!(WinterScenePainter::new().draw(&frame, &mut surf).is_ok());
    surf.pixels_bgra().chunks_exact(4).any(|px| px[3] > 0)
}

#[test]
fn solo_addon_pack_exclusivity_excludes_builtin_world_and_supports_occasional_cadence() {
    let mut world = crate::SimulationWorld::new(77);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, warnings) = ContentRegistry::load_with_dir(&packs_dir);
    assert!(warnings.is_empty(), "packs warnings: {warnings:?}");
    world.set_content_registry(std::sync::Arc::new(reg));
    let mon = test_mon(1, 0, 1920, 1080);
    let obs = crate::DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let scene = PresetDefinition::cozy_winter().spec;
    let solo_prefs = crate::AppPreferences {
        exclusive_world_pack_id: Some("hedgehog-tale".into()),
        ambient_cadence: AmbientCadence::Always,
        ..crate::AppPreferences::default()
    };

    for t in 1..=30u64 {
        world.step(
            crate::FixedTick {
                tick_index: t,
                dt_sec: 0.05,
            },
            &crate::SimInput {
                observation: &obs,
                preferences: &solo_prefs,
                active_scene: &scene,
            },
        );
    }
    let reg = world.content_registry();
    let tale_idx = reg.resolve_exclusive_pack("hedgehog-tale");
    assert!(tale_idx.is_some(), "hedgehog-tale addon must be resolvable");
    let live_entities: Vec<_> = world
        .world_arena()
        .entities()
        .iter()
        .filter_map(|(_, e)| {
            let c = reg.compiled_by_id(e.def)?;
            let d = reg.entity_by_id(e.def)?;
            Some((c.pack_index, &d.id))
        })
        .collect();
    assert!(
        !live_entities.is_empty(),
        "solo addon pack must spawn its entities"
    );
    assert!(
        live_entities.iter().all(|(idx, _)| Some(*idx) == tale_idx),
        "solo addon mode must exclude all non-selected packs: {live_entities:?}"
    );

    let occasional_prefs = crate::AppPreferences {
        exclusive_world_pack_id: Some("hedgehog-tale".into()),
        ambient_cadence: AmbientCadence::Occasional,
        ..crate::AppPreferences::default()
    };
    assert_occasional_cadence_cycle(&mut world, &obs, &occasional_prefs, &scene);
}

fn assert_occasional_cadence_cycle(
    world: &mut crate::SimulationWorld,
    obs: &crate::DesktopObservation,
    prefs: &crate::AppPreferences,
    scene: &EditablePreset,
) {
    let mut saw_exiting = false;
    let mut saw_reentered = false;
    let mut ever_zero_after_exit = false;
    let mut frames = Vec::new();
    for t in 31..=6000u64 {
        world.step_into(
            crate::FixedTick {
                tick_index: t,
                dt_sec: 0.05,
            },
            &crate::SimInput {
                observation: obs,
                preferences: prefs,
                active_scene: scene,
            },
            &mut frames,
        );
        let arena_ents = world.world_arena().entities();
        let any_exiting = arena_ents
            .iter()
            .any(|(_, e)| e.flags.contains(crate::world::EntityFlags::EXITING));
        if any_exiting {
            saw_exiting = true;
        }
        if saw_exiting && arena_ents.len() < 4 {
            ever_zero_after_exit = true;
        }
        if ever_zero_after_exit && arena_ents.iter().any(|(_, e)| e.life.age_sec < 2.0) {
            saw_reentered = true;
            break;
        }
    }
    assert!(
        saw_exiting,
        "Occasional cadence visitors must exit offscreen after visit duration"
    );
    assert!(
        saw_reentered,
        "Occasional cadence visitors must return after cooldown"
    );
}

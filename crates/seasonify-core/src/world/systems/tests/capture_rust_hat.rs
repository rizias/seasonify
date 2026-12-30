use super::*;

fn render_rust_hat_pose_frame(mut item: crate::render::EntityVisual, out_path: &std::path::Path) {
    item.facing_right = true;
    item.z_layer = 10;
    let frame = crate::render::MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: 180,
        height_px: 180,
        dpi: crate::geometry::Dpi { x: 96, y: 96 },
        theme: crate::render::RenderThemeId::CompactCozy,
        clear_surface: false,
        cover: Vec::new(),
        particles: Vec::new(),
        decor: Vec::new(),
        entities: vec![item],
        atmosphere: Vec::new(),
    };
    let mut painter = crate::painter::WinterScenePainter::new();
    dump_bgra_frame(&mut painter, &frame, 180, 180, out_path);
}

fn make_rust_hat_visual(
    reg: &ContentRegistry,
    sheet: crate::SpriteSheetId,
    frame_size: (u16, u16),
    row_col: (u16, u16),
    pixel_art: bool,
    attachment_offset_dip: [f32; 2],
    worn_head: Option<crate::render::WornHeadVisual>,
) -> crate::render::EntityVisualKind {
    crate::render::EntityVisualKind::Sprite {
        sheet,
        atlas: reg.atlas(sheet).cloned(),
        frame_w_px: frame_size.0,
        frame_h_px: frame_size.1,
        col: row_col.1,
        row: row_col.0,
        pixel_art,
        squash: [1.0, 1.0],
        attachment_rig: None,
        attachment_offset_dip,
        worn_head,
    }
}

pub(super) fn capture_rust_hat_pose_cell(
    reg: &ContentRegistry,
    eid: &str,
    row_col: (u16, u16),
    out_path: &std::path::Path,
) {
    use crate::VisualAssetRef;
    let (Some(def), Some(compiled), Some(hat_def), Some(hat_comp)) = (
        reg.get_entity(eid),
        reg.compiled_for(eid),
        reg.get_entity("prop.falling-festive-hat"),
        reg.compiled_for("prop.falling-festive-hat"),
    ) else {
        panic!("missing entity or hat definition for {eid}");
    };
    let (
        VisualAssetRef::SpriteSheet {
            frame_w_px,
            frame_h_px,
            pixel_art,
            attachment_offset_dip,
            head_anchors: Some(anchors),
            ..
        },
        VisualAssetRef::SpriteSheet {
            frame_w_px: hw,
            frame_h_px: hh,
            ..
        },
    ) = (&def.visual, &hat_def.visual)
    else {
        return;
    };
    let (Some(sheet), Some(hat_sheet)) = (compiled.sprite_sheet_id, hat_comp.sprite_sheet_id)
    else {
        return;
    };
    let worn_head =
        anchors
            .resolve(row_col.0, row_col.1)
            .map(|anc| crate::render::WornHeadVisual {
                atlas: reg.atlas(hat_sheet).cloned(),
                frame_w_px: *hw,
                frame_h_px: *hh,
                head_uv: [anc.u, anc.v],
                scale: anc.scale,
                rot_rad: anc.rot_deg.to_radians(),
            });
    let fit = (148.0 / f32::from((*frame_w_px).max(*frame_h_px))).clamp(0.45, 1.15);
    let anchor_y = if row_col.0 == 1 { 152.0 } else { 166.0 };
    let visual = make_rust_hat_visual(
        reg,
        sheet,
        (*frame_w_px, *frame_h_px),
        row_col,
        *pixel_art,
        *attachment_offset_dip,
        worn_head,
    );
    let pos = crate::geometry::LocalPointPx {
        x: 90.0,
        y: anchor_y,
    };
    let Some(item) = crate::render::EntityVisual::preview(reg, eid, pos, fit, visual) else {
        return;
    };
    render_rust_hat_pose_frame(item, out_path);
}

fn stage_snowy_owl_for_frost(world: &mut SimulationWorld, reg: &ContentRegistry) {
    let snowy_def = reg.compiled_for("owls.snowy-owl").map(|c| c.def_id);
    for (_, ent) in world.world_arena_mut().entities_mut().iter_mut() {
        if Some(ent.def) == snowy_def
            && let crate::world::LocomotionState::Perching(m) = &mut ent.loco
        {
            m.flight = None;
            m.window_id = crate::geometry::WindowInstanceId {
                token: 1,
                generation: 1,
            };
            m.offset_x = 95.0;
            m.stroll_target_x = Some(200.0);
            m.state = crate::world::entity::perch::PerchActivity::Walking;
            m.idle_timer = 7.5;
            ent.kin.pos = [165.0, 250.0];
            ent.kin.facing_right = true;
        }
    }
}

fn step_pair_and_dump(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    painter: &mut crate::painter::WinterScenePainter,
    base_tick: u64,
    out_path: &std::path::Path,
) {
    obs.seq = base_tick;
    let _ = step_world(world, base_tick, FixedTick::HZ_60, obs, prefs, scene);
    obs.seq = base_tick + 1;
    let frames = step_world(world, base_tick + 1, FixedTick::HZ_60, obs, prefs, scene);
    dump_bgra_frame(painter, &frames[0], 1280, 720, out_path);
}

fn capture_owls_and_frost_sim(reg: &std::sync::Arc<ContentRegistry>, out_dir: &std::path::Path) {
    let mut world = SimulationWorld::new(77);
    world.set_content_registry(reg.clone());
    world.set_wall_clock(15, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 55;
    scene.bird_count = 5;
    scene.enabled_creatures = vec![
        "owls.snowy-owl".into(),
        "owls.long-eared-owl".into(),
        "owls.forest-owl".into(),
        "eurasia.bullfinch".into(),
        "eurasia.white-wagtail".into(),
    ];
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only { ids: Vec::new() },
    );
    let prefs = AppPreferences::default();
    let mut mon = percher_motion(1, 0, 1280, 720);
    mon.work_area = DesktopRectPx::new(0, 0, 1280, 672);
    mon.taskbar_rect = Some(DesktopRectPx::new(0, 672, 1280, 720));
    let w1 = make_window(1, DesktopRectPx::new(70, 250, 560, 560));
    let w2 = make_window(2, DesktopRectPx::new(680, 215, 1200, 560));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1, w2],
        cursor: None,
    };
    for warm in 1..=120u64 {
        obs.seq = warm;
        let _ = step_world(&mut world, warm, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    stage_snowy_owl_for_frost(&mut world, reg);
    let mut painter = crate::painter::WinterScenePainter::new();
    for f_idx in 0..240u64 {
        let base_tick = 121 + f_idx * 2;
        obs.cursor = (148..=239)
            .contains(&f_idx)
            .then_some(crate::geometry::CursorSample {
                pos: crate::geometry::DesktopPointPx { x: 282, y: 192 },
                observed_ms: base_tick * 16,
            });
        step_pair_and_dump(
            &mut world,
            &mut obs,
            &prefs,
            &scene,
            &mut painter,
            base_tick,
            &out_dir.join(format!("owls_{f_idx:03}.bgra")),
        );
    }
}

pub(super) fn drop_hat_above(
    world: &mut SimulationWorld,
    reg: &ContentRegistry,
    tid: &str,
    dy: f32,
    seed: u64,
) {
    let Some(did) = reg.compiled_for(tid).map(|c| c.def_id) else {
        return;
    };
    let found = world.world_arena().entities().iter().find_map(|(_, e)| {
        (e.def == did && e.worn_def.is_none()).then_some((e.kin.pos, e.kin.vel[0]))
    });
    if let Some((pos, vx)) = found {
        let lead = (vx * 0.30).clamp(-22.0, 22.0);
        spawn_falling_hat(
            world,
            reg,
            [(pos[0] + lead).clamp(24.0, 1256.0), (pos[1] - dy).max(8.0)],
            seed,
        );
    }
}

fn calm_snowy_owl_for_hat_drop(world: &mut SimulationWorld, reg: &ContentRegistry) {
    let snowy_def = reg.compiled_for("owls.snowy-owl").map(|c| c.def_id);
    for (_, ent) in world.world_arena_mut().entities_mut().iter_mut() {
        if Some(ent.def) == snowy_def
            && let crate::world::LocomotionState::Perching(m) = &mut ent.loco
        {
            m.flight = None;
            m.stroll_target_x = None;
            m.state = crate::world::entity::perch::PerchActivity::Perched;
            m.idle_timer = 1.65;
            ent.kin.vel = [0.0, 0.0];
        }
    }
}

fn drop_tale_hat_for_frame(world: &mut SimulationWorld, reg: &ContentRegistry, f_idx: u64) {
    match f_idx {
        0 => drop_hat_above(world, reg, "owls.snowy-owl", 76.0, 301),
        24 => drop_hat_above(world, reg, "tale.bear-cub", 112.0, 302),
        52 => drop_hat_above(world, reg, "tale.hedgehog", 98.0, 303),
        82 => drop_hat_above(world, reg, "tale.white-horse", 115.0, 304),
        _ => {}
    }
}

fn cursor_for_def(
    world: &SimulationWorld,
    focus_def: Option<crate::EntityDefId>,
    base_tick: u64,
) -> Option<crate::geometry::CursorSample> {
    focus_def.and_then(|did| {
        world.world_arena().entities().iter().find_map(|(_, e)| {
            (e.def == did).then(|| crate::geometry::CursorSample {
                pos: crate::geometry::DesktopPointPx {
                    x: e.kin.pos[0].round() as i32 + 12,
                    y: e.kin.pos[1].round() as i32 - 42,
                },
                observed_ms: base_tick * 16,
            })
        })
    })
}

fn capture_tale_and_hats_sim(reg: &std::sync::Arc<ContentRegistry>, out_dir: &std::path::Path) {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(reg.clone());
    world.set_wall_clock(16, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.holiday_policy = crate::config::HolidayPolicy::AlwaysOn;
    scene.intensity_pct = 45;
    scene.bird_count = 2;
    scene.enabled_creatures = vec!["tale.mist-owl".into(), "owls.snowy-owl".into()];
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only {
            ids: vec![
                "tale.hedgehog".into(),
                "tale.bear-cub".into(),
                "tale.white-horse".into(),
                "tale.big-filin".into(),
            ],
        },
    );
    let prefs = AppPreferences::default();
    let mut mon = percher_motion(1, 0, 1280, 720);
    mon.work_area = DesktopRectPx::new(0, 0, 1280, 672);
    mon.taskbar_rect = Some(DesktopRectPx::new(0, 672, 1280, 720));
    let w1 = make_window(1, DesktopRectPx::new(140, 250, 620, 520));
    let w2 = make_window(2, DesktopRectPx::new(720, 230, 1160, 520));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1, w2],
        cursor: None,
    };
    for warm in 1..=90u64 {
        obs.seq = warm;
        let _ = step_world(&mut world, warm, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    calm_snowy_owl_for_hat_drop(&mut world, reg);
    let bear_def = reg.compiled_for("tale.bear-cub").map(|c| c.def_id);
    let filin_def = reg.compiled_for("tale.big-filin").map(|c| c.def_id);
    let mut painter = crate::painter::WinterScenePainter::new();
    for f_idx in 0..240u64 {
        drop_tale_hat_for_frame(&mut world, reg, f_idx);
        let base_tick = 91 + f_idx * 2;
        let focus_def = if (42..=112).contains(&f_idx) {
            bear_def
        } else if (118..=205).contains(&f_idx) {
            filin_def
        } else {
            None
        };
        obs.cursor = cursor_for_def(&world, focus_def, base_tick);
        step_pair_and_dump(
            &mut world,
            &mut obs,
            &prefs,
            &scene,
            &mut painter,
            base_tick,
            &out_dir.join(format!("tale_{f_idx:03}.bgra")),
        );
    }
}

#[test]
fn v34_capture_real_engine_proofs_when_requested() {
    let Ok(out_str) = std::env::var("SEASONIFY_CAPTURE_V34_DIR") else {
        return;
    };
    let out_dir = std::path::PathBuf::from(out_str);
    if let Err(err) = std::fs::create_dir_all(&out_dir) {
        panic!("failed creating out_dir: {err}");
    }
    let packs_dir = out_dir.join("packs_stage");
    let (reg, warnings) = ContentRegistry::load_with_dir(&packs_dir);
    assert!(
        warnings.is_empty(),
        "unexpected pack warnings: {warnings:?}"
    );
    let reg = std::sync::Arc::new(reg);
    let poses = [
        ("owls.snowy-owl", (0, 0), (1, 1)),
        ("owls.long-eared-owl", (0, 0), (1, 1)),
        ("owls.forest-owl", (0, 0), (1, 1)),
        ("tale.mist-owl", (0, 0), (1, 1)),
        ("tale.hedgehog", (0, 0), (1, 4)),
        ("tale.bear-cub", (0, 0), (2, 2)),
        ("tale.white-horse", (0, 0), (1, 2)),
        ("tale.big-filin", (0, 0), (1, 3)),
        ("critter.meadow-hare", (0, 0), (0, 2)),
        ("eurasia.white-wagtail", (0, 0), (1, 2)),
        ("eurasia.bullfinch", (0, 0), (1, 2)),
        ("eurasia.titmouse", (0, 0), (1, 2)),
        ("eurasia.waxwing", (0, 0), (1, 2)),
        ("global.sparrow", (0, 0), (1, 2)),
        ("europe.robin", (0, 0), (1, 2)),
        ("jp.shima-enaga", (0, 0), (1, 2)),
        ("na.cardinal", (0, 0), (1, 2)),
        ("na.blue-jay", (0, 0), (1, 2)),
        ("forest.woodpecker", (0, 0), (1, 2)),
        ("forest.pygmy-owl", (0, 0), (1, 2)),
        ("global.barn-swallow", (0, 0), (1, 2)),
    ];
    for (eid, p_a, p_b) in poses {
        let safe = eid.replace('.', "_");
        capture_rust_hat_pose_cell(&reg, eid, p_a, &out_dir.join(format!("hat_{safe}_a.bgra")));
        capture_rust_hat_pose_cell(&reg, eid, p_b, &out_dir.join(format!("hat_{safe}_b.bgra")));
    }
    capture_owls_and_frost_sim(&reg, &out_dir);
    capture_tale_and_hats_sim(&reg, &out_dir);
}

pub(super) fn space_solo_filin_and_hedgehog(world: &mut SimulationWorld, reg: &ContentRegistry) {
    let filin_def = reg.compiled_for("tale.big-filin").map(|c| c.def_id);
    let hog_def = reg.compiled_for("tale.hedgehog").map(|c| c.def_id);
    for (_, ent) in world.world_arena_mut().entities_mut().iter_mut() {
        let target_x = if Some(ent.def) == hog_def {
            Some(280.0)
        } else if Some(ent.def) == filin_def {
            Some(680.0)
        } else {
            None
        };
        if let Some(x) = target_x {
            ent.kin.pos = [x, 672.0];
            ent.kin.vel = [22.0, 0.0];
            ent.kin.facing_right = true;
            ent.brain.active = None;
            if let crate::world::Anchor::Surface { offset_x, .. } = &mut ent.anchor {
                *offset_x = x;
            }
        }
    }
}

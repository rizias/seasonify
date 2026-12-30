use super::*;

fn capture_filin_solo_sim(reg: &std::sync::Arc<ContentRegistry>, out_dir: &std::path::Path) {
    let mut world = SimulationWorld::new(88);
    world.set_content_registry(reg.clone());
    world.set_wall_clock(21, 30);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.holiday_policy = crate::config::HolidayPolicy::AlwaysOn;
    scene.intensity_pct = 35;
    scene.bird_count = 0;
    scene.enabled_creatures = Vec::new();
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = false;
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only {
            ids: vec!["tale.hedgehog".into(), "tale.big-filin".into()],
        },
    );
    let prefs = AppPreferences::default();
    let mut mon = percher_motion(1, 0, 1280, 720);
    mon.work_area = DesktopRectPx::new(0, 0, 1280, 672);
    mon.taskbar_rect = Some(DesktopRectPx::new(0, 672, 1280, 720));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    for warm in 1..=90u64 {
        obs.seq = warm;
        let _ = step_world(&mut world, warm, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    space_solo_filin_and_hedgehog(&mut world, reg);
    let filin_def = reg.compiled_for("tale.big-filin").map(|c| c.def_id);
    let mut painter = crate::painter::WinterScenePainter::new();
    for f_idx in 0..240u64 {
        if f_idx == 175 {
            drop_hat_above(&mut world, reg, "tale.big-filin", 96.0, 401);
            drop_hat_above(&mut world, reg, "tale.hedgehog", 84.0, 402);
        }
        let base_tick = 91 + f_idx * 2;
        obs.cursor = (110..=165).contains(&f_idx).then_some(()).and_then(|()| {
            filin_def.and_then(|did| {
                world.world_arena().entities().iter().find_map(|(_, e)| {
                    (e.def == did).then(|| crate::geometry::CursorSample {
                        pos: crate::geometry::DesktopPointPx {
                            x: e.kin.pos[0].round() as i32 + 10,
                            y: e.kin.pos[1].round() as i32 - 44,
                        },
                        observed_ms: base_tick * 16,
                    })
                })
            })
        });
        obs.seq = base_tick;
        let _ = step_world(
            &mut world,
            base_tick,
            FixedTick::HZ_60,
            &obs,
            &prefs,
            &scene,
        );
        obs.seq = base_tick + 1;
        let frames = step_world(
            &mut world,
            base_tick + 1,
            FixedTick::HZ_60,
            &obs,
            &prefs,
            &scene,
        );
        dump_bgra_frame(
            &mut painter,
            &frames[0],
            1280,
            720,
            &out_dir.join(format!("filin_{f_idx:03}.bgra")),
        );
    }
}

#[test]
fn v35_capture_filin_and_hats_when_requested() {
    let Ok(out_str) = std::env::var("SEASONIFY_CAPTURE_V35_DIR") else {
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
        ("tale.bear-cub", (0, 0), "bear_walk_0"),
        ("tale.bear-cub", (1, 5), "bear_stand_5"),
        ("tale.bear-cub", (2, 4), "bear_tea_4"),
        ("tale.bear-cub", (3, 2), "bear_sit_2"),
        ("tale.hedgehog", (0, 0), "hog_walk_0"),
        ("tale.hedgehog", (0, 5), "hog_walk_5"),
        ("tale.hedgehog", (1, 4), "hog_peer_4"),
        ("tale.hedgehog", (3, 2), "hog_stars_nohat"),
        ("tale.big-filin", (0, 0), "filin_walk_0"),
        ("tale.big-filin", (0, 1), "filin_walk_1"),
        ("tale.big-filin", (1, 5), "filin_hoot_5"),
        ("tale.big-filin", (2, 0), "filin_idle_0"),
    ];
    for (eid, rc, tag) in poses {
        capture_rust_hat_pose_cell(&reg, eid, rc, &out_dir.join(format!("hat_{tag}.bgra")));
    }
    capture_filin_solo_sim(&reg, &out_dir);
}

fn stage_four_perched_owls(world: &mut SimulationWorld, reg: &ContentRegistry) {
    let slots = [
        ("owls.snowy-owl", 1u64, 160.0f32, 240.0f32),
        ("owls.long-eared-owl", 1u64, 410.0f32, 490.0f32),
        ("owls.forest-owl", 2u64, 120.0f32, 800.0f32),
        ("tale.mist-owl", 2u64, 350.0f32, 1030.0f32),
    ];
    for (eid, win_tok, off_x, wx) in slots {
        let Some(did) = reg.compiled_for(eid).map(|c| c.def_id) else {
            continue;
        };
        for (_, ent) in world.world_arena_mut().entities_mut().iter_mut() {
            if ent.def == did
                && let crate::world::LocomotionState::Perching(m) = &mut ent.loco
            {
                m.flight = None;
                m.stroll_target_x = None;
                m.window_id = crate::geometry::WindowInstanceId {
                    token: win_tok,
                    generation: 1,
                };
                m.offset_x = off_x;
                m.state = crate::world::entity::perch::PerchActivity::Perched;
                m.idle_timer = 14.0;
                ent.kin.pos = [wx, 310.0];
                ent.kin.vel = [0.0, 0.0];
                ent.kin.facing_right = true;
                ent.brain.active = None;
            }
        }
    }
}

fn v44_cursor_for_frame(f_idx: u64, tick: u64) -> Option<crate::geometry::CursorSample> {
    let (x, y) = match f_idx {
        75..=149 => (272, 276),
        150..=224 => (522, 276),
        225..=299 => (832, 276),
        300..=374 => (1062, 278),
        _ => return None,
    };
    Some(crate::geometry::CursorSample {
        pos: crate::geometry::DesktopPointPx { x, y },
        observed_ms: tick * 16,
    })
}

fn run_v44_capture_frames(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    out_dir: &std::path::Path,
) {
    let mut painter = crate::painter::WinterScenePainter::new();
    let mut trace_lines = Vec::new();
    for f_idx in 0..420u64 {
        let base_tick = 31 + f_idx * 2;
        obs.cursor = v44_cursor_for_frame(f_idx, base_tick);
        obs.seq = base_tick;
        let _ = step_world(world, base_tick, FixedTick::HZ_60, obs, prefs, scene);
        obs.seq = base_tick + 1;
        let frames = step_world(world, base_tick + 1, FixedTick::HZ_60, obs, prefs, scene);
        dump_bgra_frame(
            &mut painter,
            &frames[0],
            1280,
            720,
            &out_dir.join(format!("v44_{f_idx:04}.bgra")),
        );
        let snap: Vec<String> = frames[0]
            .entities
            .iter()
            .filter_map(|v| match v.visual {
                crate::render::EntityVisualKind::Sprite { row, col, .. } => Some(format!(
                    "{}=r{row}c{col}@{:.0},{:.0},rot={:.2}",
                    v.entity_id, v.pos.x, v.pos.y, v.rotation_rad
                )),
                crate::render::EntityVisualKind::Rig { .. } => None,
            })
            .collect();
        trace_lines.push(format!("{f_idx:04}\t{}", snap.join(";")));
    }
    let _ = std::fs::write(out_dir.join("trace.tsv"), trace_lines.join("\n"));
}

#[test]
fn v44_capture_real_engine_owl_cursor_when_requested() {
    let Ok(out_str) = std::env::var("SEASONIFY_CAPTURE_V44_DIR") else {
        return;
    };
    let out_dir = std::path::PathBuf::from(out_str);
    if let Err(err) = std::fs::create_dir_all(&out_dir) {
        panic!("failed creating out_dir: {err}");
    }
    let packs_dir = out_dir.join("packs_stage");
    let (reg, warnings) = ContentRegistry::load_with_dir(&packs_dir);
    assert!(warnings.is_empty(), "warnings: {warnings:?}");
    let reg = std::sync::Arc::new(reg);
    let mut world = SimulationWorld::new(91);
    world.set_content_registry(reg.clone());
    world.set_wall_clock(14, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 4;
    scene.enabled_creatures = vec![
        "owls.snowy-owl".into(),
        "owls.long-eared-owl".into(),
        "owls.forest-owl".into(),
        "tale.mist-owl".into(),
    ];
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        crate::world::CategorySelection::Only { ids: Vec::new() },
    );
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(80, 310, 600, 610));
    let w2 = make_window(2, DesktopRectPx::new(680, 310, 1200, 610));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: vec![w1, w2],
        cursor: None,
    };
    for warm in 1..=30u64 {
        obs.seq = warm;
        let _ = step_world(&mut world, warm, FixedTick::HZ_60, &obs, &prefs, &scene);
    }
    stage_four_perched_owls(&mut world, &reg);
    run_v44_capture_frames(&mut world, &mut obs, &prefs, &scene, &out_dir);
}

pub(super) struct SpriteSheetView<'a> {
    pub(super) atlas: &'a crate::world::DecodedAtlas,
    pub(super) fw: usize,
    pub(super) fh: usize,
    pub(super) cols: usize,
}

impl<'a> SpriteSheetView<'a> {
    pub(super) fn for_entity(reg: &'a ContentRegistry, eid: &str) -> Self {
        let Some(def) = reg.get_entity(eid) else {
            panic!("missing entity {eid}");
        };
        let Some(compiled) = reg.compiled_for(eid) else {
            panic!("missing compiled {eid}");
        };
        let Some(sheet_id) = compiled.sprite_sheet_id else {
            panic!("missing sprite_sheet_id for {eid}");
        };
        let Some(atlas) = reg.atlas(sheet_id) else {
            panic!("missing decoded atlas for {eid}");
        };
        let crate::VisualAssetRef::SpriteSheet {
            frame_w_px,
            frame_h_px,
            ..
        } = def.visual
        else {
            panic!("{eid} is not a spriteSheet");
        };
        let fw = usize::from(frame_w_px);
        let fh = usize::from(frame_h_px);
        Self {
            atlas,
            fw,
            fh,
            cols: (atlas.width_px as usize) / fw,
        }
    }

    pub(super) fn bgra_at(&self, row: u16, col: u16, dx: usize, dy: usize) -> [u8; 4] {
        let stride = self.atlas.width_px as usize * 4;
        let y = usize::from(row) * self.fh + dy;
        let x = usize::from(col) * self.fw + dx;
        let off = y * stride + x * 4;
        [
            self.atlas.bgra_premul[off],
            self.atlas.bgra_premul[off + 1],
            self.atlas.bgra_premul[off + 2],
            self.atlas.bgra_premul[off + 3],
        ]
    }
}

pub(super) fn collect_ground_and_clip_issues(
    view: &SpriteSheetView<'_>,
    grounded_rows: &[u16],
    eid: &str,
    errs: &mut Vec<String>,
) {
    for &row in grounded_rows {
        for col in 0..view.cols {
            let col_u16 = col as u16;
            let max_y = (0..view.fh)
                .rev()
                .find(|&dy| (0..view.fw).any(|dx| view.bgra_at(row, col_u16, dx, dy)[3] > 24));
            let Some(last_y) = max_y else {
                continue;
            };
            let gap = view.fh - 1 - last_y;
            if gap > 1 {
                errs.push(format!("{eid} r{row}c{col}: air gap {gap}px (>1px)"));
            }
            let bot4 = (view.fh.saturating_sub(4)..view.fh)
                .map(|dy| {
                    (0..view.fw)
                        .filter(|&dx| view.bgra_at(row, col_u16, dx, dy)[3] > 24)
                        .count()
                })
                .sum::<usize>();
            if bot4 < 16 {
                errs.push(format!(
                    "{eid} r{row}c{col}: grounded footpad support {bot4}px (<16px, tiptoe hover)"
                ));
            }
            let clips_edge = (0..view.fw).any(|dx| view.bgra_at(row, col_u16, dx, 0)[3] > 24)
                || (0..view.fh).any(|dy| {
                    view.bgra_at(row, col_u16, 0, dy)[3] > 24
                        || view.bgra_at(row, col_u16, view.fw - 1, dy)[3] > 24
                });
            if clips_edge {
                errs.push(format!(
                    "{eid} r{row}c{col}: opaque pixel touches top/left/right edge"
                ));
            }
        }
    }
}

pub(super) fn collect_chroma_issues(
    view: &SpriteSheetView<'_>,
    check_rows: &[u16],
    eid: &str,
    errs: &mut Vec<String>,
) {
    let (mut green_px, mut mag_px) = (0usize, 0usize);
    for &row in check_rows {
        for col in 0..view.cols {
            for dy in 0..view.fh {
                for dx in 0..view.fw {
                    let [b, g, r, a] = view.bgra_at(row, col as u16, dx, dy);
                    if a <= 32 {
                        continue;
                    }
                    let (ri, gi, bi) = (i32::from(r), i32::from(g), i32::from(b));
                    green_px += usize::from(gi - ri.max(bi) > 35);
                    mag_px += usize::from(ri.min(bi) - gi > 24 && ri.max(bi) < 190);
                }
            }
        }
    }
    if green_px > 0 {
        errs.push(format!("{eid}: {green_px} neon-green chroma leak px (>0)"));
    }
    if mag_px > 5 {
        errs.push(format!(
            "{eid}: {mag_px} purple/magenta despill fringe px (>5)"
        ));
    }
}

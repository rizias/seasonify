use super::*;

fn collect_interact_animation_issues(
    reg: &ContentRegistry,
    view: &SpriteSheetView<'_>,
    eid: &str,
    errs: &mut Vec<String>,
) {
    if !eid.contains("owl") {
        return;
    }
    let Some(def) = reg.get_entity(eid) else {
        return;
    };
    let Some(cid) = def.anim_map.get(&crate::world::AnimSlot::Interact) else {
        errs.push(format!("{eid}: missing AnimSlot::Interact clip"));
        return;
    };
    let uniq = unique_clip_cells(reg, cid);
    if uniq.len() < 4 || uniq.iter().any(|&(r, _)| r != 4) {
        errs.push(format!(
            "{eid}: owl interact ({cid}) must use >=4 frames on dedicated Row 4"
        ));
        return;
    }
    let (a_ref, _, _, cx_ref, _) = silhouette_metrics(view, 0, 0);
    let mut max_chg = 0.0f32;
    for &(r, c) in &uniq {
        let (a, _, _, cx, _) = silhouette_metrics(view, r, c);
        let da = (a as f32 - a_ref as f32).abs() / a_ref.max(1) as f32;
        let dcx = (cx - cx_ref).abs();
        if da > 0.16 || dcx > 10.0 {
            errs.push(format!(
                "{eid} interact r{r}c{c}: size/foot drift da={:.1}% dcx={dcx:.1}px",
                da * 100.0
            ));
        }
        if (r, c) != uniq[0] {
            max_chg = max_chg.max(idle_facing_change_fraction(view, uniq[0], (r, c)));
        }
    }
    if max_chg < 0.05 {
        errs.push(format!(
            "{eid}: interact Row 4 has near-static pose diff {max_chg:.3} (<0.05)"
        ));
    }
}

#[test]
fn addon_sprites_pass_gait_support_and_chroma_qa() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packs");
    let (ht_reg, ht_warn) = ContentRegistry::load_with_dir(&root.join("hedgehog-tale"));
    assert!(ht_warn.is_empty(), "hedgehog-tale warnings: {ht_warn:?}");
    let (owl_reg, owl_warn) = ContentRegistry::load_with_dir(&root.join("owls"));
    assert!(owl_warn.is_empty(), "owls warnings: {owl_warn:?}");

    let specs: [(&ContentRegistry, &str, &[u16], &[u16]); 8] = [
        (&ht_reg, "tale.big-filin", &[0, 1, 2], &[0, 1, 2]),
        (&ht_reg, "tale.hedgehog", &[0, 1, 2, 3, 4], &[0, 2, 3, 4]),
        (&ht_reg, "tale.bear-cub", &[0, 1, 2, 3, 4], &[0, 1, 2, 3, 4]),
        (&ht_reg, "tale.white-horse", &[0, 1], &[0, 1]),
        (&ht_reg, "tale.mist-owl", &[0, 2, 3, 4], &[0, 1, 2, 3, 4]),
        (&owl_reg, "owls.snowy-owl", &[0, 2, 3, 4], &[0, 1, 2, 3, 4]),
        (
            &owl_reg,
            "owls.long-eared-owl",
            &[0, 2, 3, 4],
            &[0, 1, 2, 3, 4],
        ),
        (&owl_reg, "owls.forest-owl", &[0, 2, 3, 4], &[0, 1, 2, 3, 4]),
    ];
    let mut errs = Vec::new();
    for (reg, eid, ground_rows, chroma_rows) in specs {
        let view = SpriteSheetView::for_entity(reg, eid);
        collect_ground_and_clip_issues(&view, ground_rows, eid, &mut errs);
        collect_chroma_issues(&view, chroma_rows, eid, &mut errs);
        collect_walk_gait_issues(reg, &view, eid, &mut errs);
        collect_idle_stare_stability_issues(reg, &view, eid, &mut errs);
        collect_fly_torso_parity_issues(reg, &view, eid, &mut errs);
        collect_interact_animation_issues(reg, &view, eid, &mut errs);
    }
    assert!(
        errs.is_empty(),
        "Sprite QA gate failures:\n  {}",
        errs.join("\n  ")
    );
}

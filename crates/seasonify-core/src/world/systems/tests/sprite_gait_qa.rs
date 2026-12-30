use super::*;

fn compute_leg_and_mirror_iou(
    view: &SpriteSheetView<'_>,
    f0: (u16, u16),
    fo: (u16, u16),
) -> (f32, f32) {
    let y_min0 = (0..view.fh)
        .find(|&dy| (0..view.fw).any(|dx| view.bgra_at(f0.0, f0.1, dx, dy)[3] > 24))
        .unwrap_or(0);
    let leg_h = ((view.fh - y_min0) * 22 / 100).max(12);
    let y_leg = view.fh.saturating_sub(leg_h);
    let (mut inter, mut union_px, mut flip_i, mut flip_u) = (0usize, 0usize, 0usize, 0usize);
    for dy in 0..view.fh {
        for dx in 0..view.fw {
            let a = view.bgra_at(f0.0, f0.1, dx, dy)[3] > 24;
            let b = view.bgra_at(fo.0, fo.1, dx, dy)[3] > 24;
            let bf = view.bgra_at(fo.0, fo.1, view.fw - 1 - dx, dy)[3] > 24;
            if dy >= y_leg && (a || b) {
                union_px += 1;
                inter += usize::from(a && b);
            }
            if a || bf {
                flip_u += 1;
                flip_i += usize::from(a && bf);
            }
        }
    }
    (
        inter as f32 / union_px.max(1) as f32,
        flip_i as f32 / flip_u.max(1) as f32,
    )
}

pub(super) fn collect_walk_gait_issues(
    reg: &ContentRegistry,
    view: &SpriteSheetView<'_>,
    eid: &str,
    errs: &mut Vec<String>,
) {
    let Some(def) = reg.get_entity(eid) else {
        return;
    };
    let Some(move_clip) = def.anim_map.get(&crate::world::AnimSlot::Move) else {
        return;
    };
    let Some((_, clip)) = reg.clip_by_name(move_clip) else {
        return;
    };
    let mut uniq: Vec<(u16, u16)> = Vec::new();
    for sf in &clip.sprite_frames {
        if !uniq.contains(&(sf.row, sf.col)) {
            uniq.push((sf.row, sf.col));
        }
    }
    if uniq.len() < 2 {
        return;
    }
    let min_bot4 = uniq
        .iter()
        .map(|&(r, c)| {
            (view.fh.saturating_sub(4)..view.fh)
                .map(|dy| {
                    (0..view.fw)
                        .filter(|&dx| view.bgra_at(r, c, dx, dy)[3] > 24)
                        .count()
                })
                .sum::<usize>()
        })
        .min()
        .unwrap_or(0);
    if min_bot4 < 14 {
        errs.push(format!(
            "{eid}: walk footpad bottom-4-row support {min_bot4}px (<14px)"
        ));
    }
    let (_, flip_full) = compute_leg_and_mirror_iou(view, uniq[0], uniq[uniq.len() / 2]);
    let min_leg_iou = uniq[1..]
        .iter()
        .map(|&f| compute_leg_and_mirror_iou(view, uniq[0], f).0)
        .fold(1.0f32, f32::min);
    if min_leg_iou > 0.75 {
        errs.push(format!(
            "{eid}: walk leg-band min IoU {min_leg_iou:.3} (>0.75, single-leg stomp)"
        ));
    }
    if flip_full > 0.85 {
        errs.push(format!(
            "{eid}: walk horizontal mirror IoU {flip_full:.3} (>0.85, mirror-flip bug)"
        ));
    }
    collect_walk_symmetry_and_stride_issues(def, view, &uniq, eid, errs);
}

pub(super) fn silhouette_metrics(
    view: &SpriteSheetView<'_>,
    row: u16,
    col: u16,
) -> (usize, usize, usize, f32, usize) {
    let (mut min_x, mut max_x) = (view.fw, 0usize);
    let (mut min_y, mut max_y) = (view.fh, 0usize);
    let (mut area, mut sum_x) = (0usize, 0usize);
    for dy in 0..view.fh {
        for dx in 0..view.fw {
            if view.bgra_at(row, col, dx, dy)[3] > 24 {
                area += 1;
                sum_x += dx;
                min_x = min_x.min(dx);
                max_x = max_x.max(dx);
                min_y = min_y.min(dy);
                max_y = max_y.max(dy);
            }
        }
    }
    if area == 0 {
        return (0, 0, 0, 0.0, 0);
    }
    let leg_h = ((view.fh - min_y) * 22 / 100).max(12);
    let y_leg = view.fh.saturating_sub(leg_h);
    let (mut lmin_x, mut lmax_x, mut l_any) = (view.fw, 0usize, false);
    for dy in y_leg..view.fh {
        for dx in 0..view.fw {
            if view.bgra_at(row, col, dx, dy)[3] > 24 {
                l_any = true;
                lmin_x = lmin_x.min(dx);
                lmax_x = lmax_x.max(dx);
            }
        }
    }
    let leg_w = if l_any { lmax_x - lmin_x + 1 } else { 0 };
    (
        area,
        max_x - min_x + 1,
        max_y - min_y + 1,
        sum_x as f32 / area as f32,
        leg_w,
    )
}

pub(super) fn unique_clip_cells(reg: &ContentRegistry, clip_id: &str) -> Vec<(u16, u16)> {
    let Some((_, clip)) = reg.clip_by_name(clip_id) else {
        return Vec::new();
    };
    let mut uniq = Vec::new();
    for sf in &clip.sprite_frames {
        let cell = (sf.row, sf.col);
        if !uniq.contains(&cell) {
            uniq.push(cell);
        }
    }
    uniq
}

pub(super) fn idle_facing_change_fraction(
    view: &SpriteSheetView<'_>,
    base: (u16, u16),
    other: (u16, u16),
) -> f32 {
    let (mut union_px, mut diff_px) = (0usize, 0usize);
    for dy in 0..view.fh {
        for dx in 0..view.fw {
            let a = view.bgra_at(base.0, base.1, dx, dy);
            let b = view.bgra_at(other.0, other.1, dx, dy);
            if a[3] > 24 || b[3] > 24 {
                union_px += 1;
                let delta = (i32::from(a[0]) - i32::from(b[0])).abs()
                    + (i32::from(a[1]) - i32::from(b[1])).abs()
                    + (i32::from(a[2]) - i32::from(b[2])).abs();
                diff_px += usize::from(delta > 90);
            }
        }
    }
    diff_px as f32 / union_px.max(1) as f32
}

pub(super) fn collect_idle_stare_stability_issues(
    reg: &ContentRegistry,
    view: &SpriteSheetView<'_>,
    eid: &str,
    errs: &mut Vec<String>,
) {
    let Some(def) = reg.get_entity(eid) else {
        return;
    };
    let is_percher = matches!(def.locomotion, crate::world::LocomotionSpec::Percher { .. });
    let mut clips = Vec::new();
    if let Some(idle) = def.anim_map.get(&crate::world::AnimSlot::Idle) {
        clips.push(("idle", idle.as_str()));
    }
    for beh in &def.behaviors {
        if let crate::world::BehaviorAction::PlayClipInPlace { clip } = &beh.action
            && clip.contains("stare")
        {
            clips.push(("stare", clip.as_str()));
        }
    }
    for (kind, cid) in clips {
        let uniq = unique_clip_cells(reg, cid);
        if uniq.len() < 2 {
            continue;
        }
        let (a0, _, _, cx0, _) = silhouette_metrics(view, uniq[0].0, uniq[0].1);
        if a0 == 0 {
            continue;
        }
        for &(r, c) in &uniq[1..] {
            let (a, _, _, cx, _) = silhouette_metrics(view, r, c);
            let da = (a as f32 - a0 as f32).abs() / a0 as f32;
            let dcx = (cx - cx0).abs();
            if da > 0.035 || dcx > 3.0 {
                errs.push(format!(
                    "{eid} {kind} ({cid}) r{r}c{c}: size/pos pop da={:.1}% dcx={dcx:.1}px (max 3.5%, 3.0px)",
                    da * 100.0
                ));
            }
            if is_percher && kind == "idle" {
                let chg = idle_facing_change_fraction(view, uniq[0], (r, c));
                if chg > 0.14 {
                    errs.push(format!(
                        "{eid} idle ({cid}) r{r}c{c}: head/facing swap chg={:.1}% (>14%)",
                        chg * 100.0
                    ));
                }
            }
        }
    }
}

fn perched_head_and_torso(view: &SpriteSheetView<'_>, cell: (u16, u16)) -> (usize, usize) {
    let mut row_ws = Vec::new();
    for dy in 0..view.fh {
        let mut xs = (0..view.fw).filter(|&dx| view.bgra_at(cell.0, cell.1, dx, dy)[3] > 24);
        if let Some(first) = xs.next() {
            let last = xs.next_back().unwrap_or(first);
            row_ws.push(last - first + 1);
        }
    }
    if row_ws.len() < 10 {
        return (0, 0);
    }
    let h = row_ws.len();
    let mut head = row_ws[(h * 12 / 100)..(h * 35 / 100)].to_vec();
    let mut torso = row_ws[(h * 35 / 100)..(h * 75 / 100)].to_vec();
    head.sort_unstable();
    torso.sort_unstable();
    (head[head.len() * 75 / 100], torso[torso.len() * 85 / 100])
}

fn fly_core_bounds(
    view: &SpriteSheetView<'_>,
    f0: (u16, u16),
    f2: (u16, u16),
) -> Option<(usize, usize, usize, usize)> {
    let (mut min_x, mut max_x) = (view.fw, 0usize);
    let (mut head_hs, mut mid_hs) = (Vec::new(), Vec::new());
    for dx in 0..view.fw {
        let mut ys = (0..view.fh).filter(|&dy| {
            view.bgra_at(f0.0, f0.1, dx, dy)[3] > 24 && view.bgra_at(f2.0, f2.1, dx, dy)[3] > 24
        });
        if ys.next().is_some() {
            min_x = min_x.min(dx);
            max_x = max_x.max(dx);
        }
    }
    let len = max_x.checked_sub(min_x)?.checked_add(1)?;
    for dx in min_x..=max_x {
        let mut ys = (0..view.fh).filter(|&dy| {
            view.bgra_at(f0.0, f0.1, dx, dy)[3] > 24 && view.bgra_at(f2.0, f2.1, dx, dy)[3] > 24
        });
        if let Some(y0) = ys.next() {
            let h = ys.next_back().unwrap_or(y0) - y0 + 1;
            if dx >= min_x + len * 25 / 100 && dx <= min_x + len * 75 / 100 {
                mid_hs.push(h);
            }
            if dx >= min_x + len * 72 / 100 && dx <= max_x.saturating_sub(len * 4 / 100) {
                head_hs.push(h);
            }
        }
    }
    if head_hs.is_empty() || mid_hs.is_empty() {
        return None;
    }
    head_hs.sort_unstable();
    mid_hs.sort_unstable();
    Some((
        head_hs[head_hs.len() * 80 / 100],
        mid_hs[mid_hs.len() * 80 / 100],
        min_x,
        max_x,
    ))
}

pub(super) fn collect_fly_torso_parity_issues(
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
    let idle = def
        .anim_map
        .get(&crate::world::AnimSlot::Idle)
        .map(|c| unique_clip_cells(reg, c))
        .unwrap_or_default();
    let fly = def
        .anim_map
        .get(&crate::world::AnimSlot::Airborne)
        .map(|c| unique_clip_cells(reg, c))
        .unwrap_or_default();
    if idle.is_empty() || fly.len() < 4 {
        return;
    }
    let (p_head, p_torso) = perched_head_and_torso(view, idle[0]);
    let Some((f_head, f_mid, _, _)) = fly_core_bounds(view, fly[0], fly[2]) else {
        errs.push(format!("{eid}: empty flying core between r1c0 & r1c2"));
        return;
    };
    let h_ratio = f_head as f32 / p_head.max(1) as f32;
    let t_ratio = f_mid as f32 / p_torso.max(1) as f32;
    if h_ratio < 0.85 || t_ratio < 0.68 {
        errs.push(format!(
            "{eid}: flying torso undersized head={h_ratio:.2}x mid={t_ratio:.2}x (min 0.85x, 0.68x)"
        ));
    }
    for &(r, c) in &fly {
        let clips = (0..view.fw).any(|dx| {
            view.bgra_at(r, c, dx, 0)[3] > 24 || view.bgra_at(r, c, dx, view.fh - 1)[3] > 24
        }) || (0..view.fh).any(|dy| {
            view.bgra_at(r, c, 0, dy)[3] > 24 || view.bgra_at(r, c, view.fw - 1, dy)[3] > 24
        });
        if clips {
            errs.push(format!("{eid} fly r{r}c{c}: wing/body clips cell border"));
        }
    }
}

fn collect_walk_symmetry_and_stride_issues(
    def: &crate::world::EntityDef,
    view: &SpriteSheetView<'_>,
    uniq: &[(u16, u16)],
    eid: &str,
    errs: &mut Vec<String>,
) {
    if uniq.len() >= 6 && uniq.len().is_multiple_of(2) {
        let half = uniq.len() / 2;
        let peak = |slice: &[(u16, u16)]| {
            slice
                .iter()
                .map(|&(r, c)| silhouette_metrics(view, r, c).4)
                .max()
                .unwrap_or(0)
        };
        let (w1, w2) = (peak(&uniq[..half]), peak(&uniq[half..]));
        let hi = w1.max(w2).max(1) as f32;
        let asym = (w1 as f32 - w2 as f32).abs() / hi;
        if asym > 0.14 {
            errs.push(format!(
                "{eid}: walk 2-step leg asymmetry {w1}px vs {w2}px ({:.1}% > 14%)",
                asym * 100.0
            ));
        }
    }
    if eid != "tale.bear-cub" {
        return;
    }
    let stand_w = def
        .anim_map
        .get(&crate::world::AnimSlot::Idle)
        .map_or(0, |_| silhouette_metrics(view, 4, 0).1);
    for &(r, c) in uniq {
        let (_, bw, bh, _, leg_w) = silhouette_metrics(view, r, c);
        let ratio = leg_w as f32 / bh.max(1) as f32;
        if leg_w as f32 > stand_w as f32 * 1.02 || ratio > 0.49 || bw as f32 > stand_w as f32 * 1.16
        {
            errs.push(format!(
                "{eid} r{r}c{c}: oversized stride leg_w={leg_w} bw={bw} stand_w={stand_w} leg/h={ratio:.2}"
            ));
        }
    }
}

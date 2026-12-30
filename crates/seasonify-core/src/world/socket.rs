use crate::geometry::{DesktopRectPx, WorldPointPx};

pub fn is_point_occluded(
    pos: WorldPointPx,
    host_z_index: usize,
    windows_front_to_back: &[(usize, DesktopRectPx)],
) -> bool {
    occluded_by_rects(
        pos,
        windows_front_to_back
            .iter()
            .filter_map(|&(z, rect)| (z < host_z_index).then_some(rect)),
    )
}

pub(super) fn occluded_by_rects(
    pos: WorldPointPx,
    mut rects: impl Iterator<Item = DesktopRectPx>,
) -> bool {
    let px = pos.x.round() as i32;
    let py = pos.y.round() as i32;
    rects.any(|rect| px >= rect.left && px < rect.right && py >= rect.top && py < rect.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_occlusion_respects_front_to_back_window_z_order() {
        let pt = WorldPointPx { x: 200.0, y: 300.0 };
        let front_win = [(0usize, DesktopRectPx::new(100, 200, 400, 500))];
        let back_win = [(3usize, DesktopRectPx::new(100, 200, 400, 500))];

        assert!(is_point_occluded(pt, 1, &front_win));
        assert!(!is_point_occluded(pt, 0, &front_win));
        assert!(!is_point_occluded(pt, 2, &back_win));
        assert!(!is_point_occluded(
            WorldPointPx { x: 50.0, y: 50.0 },
            1,
            &front_win
        ));
    }
}

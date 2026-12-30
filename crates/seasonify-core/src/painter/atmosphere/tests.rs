use super::*;
#[test]
fn smooth_cover_reuses_ridge_and_polygon_between_disjoint_runs() -> Result<(), String> {
    let registry = crate::world::ContentRegistry::with_built_ins();
    let id = registry.medium_id_for("builtin.snow").ok_or("no snow")?;
    let mut cover = CoverVisual::new(
        registry.medium_by_id(id).ok_or("missing medium")?,
        RenderThemeId::CompactCozy,
        crate::geometry::SurfaceKey::MonitorBottomEdge {
            monitor: crate::MonitorInstanceId(1),
        },
        LocalPointPx { x: 0.0, y: 32.0 },
        1.0,
        vec![10.0; 128],
    );
    cover.heights[60..68].fill(0.0);
    let mut target = crate::SoftwareSurface::new(128, 32);
    let mut painter = WinterScenePainter::new();
    let mut storage = None;
    for _ in 0..3 {
        target.clear_transparent();
        painter.draw_cover(&cover, 1.0, false, &mut target);
        assert!(target.pixel_bgra(30, 28).is_some_and(|p| p[3] > 0));
        assert!(target.pixel_bgra(96, 28).is_some_and(|p| p[3] > 0));
        assert_eq!(target.pixel_bgra(64, 28), Some([0; 4]));
        let current = (painter.ridge.as_ptr(), painter.polygon.as_ptr());
        assert_eq!(*storage.get_or_insert(current), current);
    }
    Ok(())
}

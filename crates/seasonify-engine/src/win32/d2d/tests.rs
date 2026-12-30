use super::*;
use crate::win32::overlay::DirectCompOverlayHost;
use seasonify_core::{
    DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState, OverlayHost,
    OverlayWindowPolicy,
};

#[test]
fn replacing_same_size_png_under_same_id_uploads_a_new_bitmap()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let decode = |rgba: [u8; 4]| -> std::result::Result<DecodedAtlas, String> {
        let mut store = seasonify_core::SpriteAtlasStore::new();
        let png = seasonify_core::encode_png_rgba(1, 1, &rgba);
        let id = store.decode_png_bytes("sheet.png", &png)?;
        store.get(id).cloned().ok_or_else(|| "missing sheet".into())
    };
    let red = decode([255, 0, 0, 255])?;
    let blue = decode([0, 0, 255, 255])?;
    assert_eq!(red.id, blue.id);
    assert_ne!(red.bgra_premul, blue.bgra_premul);
    let mut host = DirectCompOverlayHost::new()?;
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1".into()),
        friendly_name: "Test".into(),
        bounds: DesktopRectPx::new(-128, 0, 0, 128),
        work_area: DesktopRectPx::new(-120, 0, 0, 128),
        taskbar_rect: Some(DesktopRectPx::new(-128, 0, -120, 128)),
        dpi: Dpi { x: 96, y: 96 },
    };
    host.reconcile(1, &[mon], OverlayWindowPolicy::live_overlay(false))?;
    let surface = host
        .surface_mut(MonitorInstanceId(1))
        .ok_or("missing overlay")?;
    assert_eq!(surface.origin_offset(), (0.0, 0.0));
    let upload = |atlas: &DecodedAtlas| {
        surface
            .atlas_cache
            .borrow_mut()
            .get_or_upload(&surface.ctx, atlas, None)
    };
    let original = upload(&red).ok_or("red upload")?;
    assert_eq!(upload(&red).as_ref(), Some(&original));
    let replacement = upload(&blue).ok_or("blue upload")?;
    assert_ne!(original, replacement);
    assert_eq!(upload(&blue).as_ref(), Some(&replacement));
    assert_eq!(host.cached_atlas_bytes(), 4);
    host.clear_atlas_cache();
    assert_eq!(host.cached_atlas_count(), 0);
    host.destroy_all();
    Ok(())
}

#[test]
fn fill_and_stroke_caches_store_small_polygons_and_11_vertex_polylines_with_exact_points() {
    let mut host = DirectCompOverlayHost::new().expect("DirectCompOverlayHost init");
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1".into()),
        friendly_name: "Test".into(),
        bounds: DesktopRectPx::new(0, 0, 128, 128),
        work_area: DesktopRectPx::new(0, 0, 128, 120),
        taskbar_rect: Some(DesktopRectPx::new(0, 120, 128, 128)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let policy = OverlayWindowPolicy {
        topmost: false,
        no_activate: true,
        input_passthrough: true,
        tool_window: true,
        exclude_from_capture: false,
    };
    host.reconcile(1, &[mon], policy).expect("reconcile");

    let tri = [(10.0, 10.0), (30.0, 10.0), (20.0, 26.0)];
    let line11: Vec<(f32, f32)> = (0..11).map(|i| (i as f32 * 4.0, 20.0)).collect();

    if let Some(surf) = host.surface_mut(MonitorInstanceId(1)) {
        surf.begin_draw();
        surf.clear_transparent();
        surf.fill_polygon(&tri, ColorRgba::from_u8(240, 245, 255, 255));
        surf.stroke_polyline(&line11, 2.0, ColorRgba::from_u8(200, 220, 255, 255));
        assert_eq!(surf.cached_geometry_counts(), (1, 1));
        surf.fill_polygon(&tri, ColorRgba::from_u8(240, 245, 255, 255));
        surf.stroke_polyline(&line11, 2.0, ColorRgba::from_u8(200, 220, 255, 255));
        assert_eq!(surf.cached_geometry_counts(), (1, 1));
    }
    host.present_monitor(MonitorInstanceId(1)).expect("present");
    host.destroy_all();
}

#[test]
fn d2d_draw_frost_field_uploads_mask_and_renders_cleanly() {
    let mut host = DirectCompOverlayHost::new().expect("DirectCompOverlayHost init");
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1".into()),
        friendly_name: "Test".into(),
        bounds: DesktopRectPx::new(0, 0, 320, 180),
        work_area: DesktopRectPx::new(0, 0, 320, 160),
        taskbar_rect: Some(DesktopRectPx::new(0, 160, 320, 180)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let policy = OverlayWindowPolicy {
        topmost: false,
        no_activate: true,
        input_passthrough: true,
        tool_window: true,
        exclude_from_capture: false,
    };
    host.reconcile(1, &[mon], policy).expect("reconcile");
    let mut cells = [0u8; FROST_GRID_CELLS];
    cells[0] = 240;
    cells[FROST_GRID_COLS * 9 + 16] = 140;
    let visual = FrostFieldVisual {
        cols: FROST_GRID_COLS as u16,
        rows: FROST_GRID_ROWS as u16,
        opacity_scale: 0.75,
        color_rgba: [215, 236, 255, 255],
        cells: seasonify_core::FrostCells(cells),
        clear_rect_px: Some([120.0, 80.0, 620.0, 420.0]),
        clear_feather_px: 22.0,
        clear_corner_radius_px: 8.0,
        doodles: [seasonify_core::render::FrostDoodleStamp::default(); 4],
    };
    if let Some(surf) = host.surface_mut(MonitorInstanceId(1)) {
        surf.begin_draw();
        surf.clear_transparent();
        assert!(surf.draw_frost_field((0.0, 0.0), &visual));
        assert!(surf.draw_frost_field((0.0, 0.0), &visual));
    }
    host.present_monitor(MonitorInstanceId(1)).expect("present");
    host.destroy_all();
}

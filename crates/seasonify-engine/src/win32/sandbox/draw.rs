use super::*;

pub(super) fn make_sandbox_win(token: u64, rect: DesktopRectPx, fg: bool) -> WindowSurface {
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
        is_foreground: fg,
        is_maximized_with_chrome: false,
    }
}

pub(super) fn draw_sandbox_desktop(surface: &mut D2DSurface, rects: &[DesktopRectPx; 2]) {
    surface.fill_solid_bg(ColorRgba::from_u8(20, 30, 48, 255));

    for (idx, r) in rects.iter().enumerate().rev() {
        let x = r.left as f32;
        let y = r.top as f32;
        let w = r.width() as f32;
        let h = r.height() as f32;

        surface.fill_rounded_rect(x, y, w, h, 8.0, ColorRgba::from_u8(34, 42, 56, 255));
        let title_col = if idx == 0 {
            ColorRgba::from_u8(46, 58, 78, 255)
        } else {
            ColorRgba::from_u8(38, 46, 62, 255)
        };
        surface.fill_rounded_rect(x, y, w, 32.0, 8.0, title_col);
        for (i, col) in [
            ColorRgba::from_u8(120, 134, 152, 220),
            ColorRgba::from_u8(120, 134, 152, 220),
            ColorRgba::from_u8(224, 96, 96, 230),
        ]
        .iter()
        .enumerate()
        {
            surface.fill_circle(x + w - 52.0 + i as f32 * 18.0, y + 16.0, 4.5, *col);
        }
    }

    surface.fill_rounded_rect(
        0.0,
        TASKBAR_Y as f32,
        SANDBOX_W as f32,
        (SANDBOX_H - TASKBAR_Y) as f32,
        0.0,
        ColorRgba::from_u8(16, 22, 34, 245),
    );
    for i in 0..5 {
        surface.fill_rounded_rect(
            390.0 + i as f32 * 38.0,
            TASKBAR_Y as f32 + 10.0,
            22.0,
            20.0,
            4.0,
            ColorRgba::from_u8(62, 84, 114, 220),
        );
    }
}

struct NonClearingTarget<'a>(&'a mut D2DSurface);

impl DrawTarget for NonClearingTarget<'_> {
    fn width_px(&self) -> u32 {
        self.0.width_px()
    }
    fn height_px(&self) -> u32 {
        self.0.height_px()
    }
    fn clear_transparent(&mut self) {}
    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: ColorRgba) {
        self.0.fill_circle(cx, cy, radius, color);
    }
    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: ColorRgba) {
        self.0.fill_ellipse(cx, cy, rx, ry, color);
    }
    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: ColorRgba) {
        self.0.fill_rounded_rect(x, y, w, h, radius, color);
    }
    fn fill_polygon(&mut self, points: &[(f32, f32)], color: ColorRgba) {
        self.0.fill_polygon(points, color);
    }
    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, color: ColorRgba) {
        self.0.stroke_polyline(points, width, color);
    }
    fn draw_snowflake_sprite(&mut self, cx: f32, cy: f32, radius: f32, alpha: f32) -> bool {
        self.0.draw_snowflake_sprite(cx, cy, radius, alpha)
    }
    fn draw_sprite(&mut self, atlas: &DecodedAtlas, params: SpriteDrawParams) -> bool {
        self.0.draw_sprite(atlas, params)
    }
}

pub(super) fn draw_frame_over_backdrop(
    painter: &mut WinterScenePainter,
    frame: &seasonify_core::MonitorFrame,
    surface: &mut D2DSurface,
) {
    let mut adapter = NonClearingTarget(surface);
    let _ = painter.draw(frame, &mut adapter);
}

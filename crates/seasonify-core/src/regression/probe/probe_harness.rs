use crate::config::{AppPreferences, EditablePreset};
use crate::geometry::{
    DesktopObservation, DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState,
    SurfaceKey, WindowGeometry, WindowInstanceId, WindowSurface,
};
use crate::occlusion::ground_baseline_for_monitor;
use crate::offscreen::SoftwareSurface;
use crate::painter::WinterScenePainter;
use crate::render::MonitorFrame;
use crate::simulation::{FixedTick, SimInput, SimulationWorld};
use crate::traits::{ColorRgba, DrawTarget, ScenePainter};
use crate::world::{DecodedAtlas, SpriteDrawParams};

pub(in crate::regression) const REGRESSION_SEEDS: [u64; 3] = [1, 42, 9001];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::regression) enum TaskbarEdge {
    Bottom,
    Top,
    Left,
    Right,
}

pub(in crate::regression) fn mon_1080p_96dpi() -> MonitorState {
    mon_with_taskbar_edge(TaskbarEdge::Bottom)
}

pub(in crate::regression) fn mon_with_taskbar_edge(edge: TaskbarEdge) -> MonitorState {
    let bounds = DesktopRectPx::new(0, 0, 1920, 1080);
    let (work_area, taskbar_rect) = match edge {
        TaskbarEdge::Bottom => (
            DesktopRectPx::new(0, 0, 1920, 1040),
            DesktopRectPx::new(0, 1040, 1920, 1080),
        ),
        TaskbarEdge::Top => (
            DesktopRectPx::new(0, 40, 1920, 1080),
            DesktopRectPx::new(0, 0, 1920, 40),
        ),
        TaskbarEdge::Left => (
            DesktopRectPx::new(64, 0, 1920, 1080),
            DesktopRectPx::new(0, 0, 64, 1080),
        ),
        TaskbarEdge::Right => (
            DesktopRectPx::new(0, 0, 1856, 1080),
            DesktopRectPx::new(1856, 0, 1920, 1080),
        ),
    };
    MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("MON-1".to_string()),
        friendly_name: "Primary 1080p".to_string(),
        bounds,
        work_area,
        taskbar_rect: Some(taskbar_rect),
        dpi: Dpi { x: 96, y: 96 },
    }
}

pub(in crate::regression) fn dual_4k_125_and_left_1080p_100() -> Vec<MonitorState> {
    let primary_4k = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("PRIMARY-4K".to_string()),
        friendly_name: "Primary 4K 125%".to_string(),
        bounds: DesktopRectPx::new(0, 0, 3840, 2160),
        work_area: DesktopRectPx::new(0, 0, 3840, 2100),
        taskbar_rect: Some(DesktopRectPx::new(0, 2100, 3840, 2160)),
        dpi: Dpi { x: 120, y: 120 },
    };
    let left_1080p = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("LEFT-1080P".to_string()),
        friendly_name: "Left 1080p 100%".to_string(),
        bounds: DesktopRectPx::new(-1920, 0, 0, 1080),
        work_area: DesktopRectPx::new(-1920, 0, 0, 1040),
        taskbar_rect: Some(DesktopRectPx::new(-1920, 1040, 0, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    };
    vec![primary_4k, left_1080p]
}

pub(in crate::regression) fn win_rect(
    token: u64,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    fg: bool,
) -> WindowSurface {
    WindowSurface {
        id: WindowInstanceId {
            token,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: DesktopRectPx::new(left, top, right, bottom),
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

pub(in crate::regression) fn win_minimized(
    token: u64,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) -> WindowSurface {
    let mut win = win_rect(token, left, top, right, bottom, false);
    win.is_minimized = true;
    win
}

pub(in crate::regression) fn win_maximized(
    mon: &MonitorState,
    token: u64,
    fg: bool,
) -> WindowSurface {
    let r = mon.work_area;
    let mut win = win_rect(token, r.left, r.top, r.right, r.bottom, fg);
    win.is_maximized_with_chrome = true;
    win
}

pub(in crate::regression) fn win_fullscreen(mon: &MonitorState, token: u64) -> WindowSurface {
    let r = mon.bounds;
    win_rect(token, r.left, r.top, r.right, r.bottom, true)
}

pub(in crate::regression) fn win_with_gen(
    mut win: WindowSurface,
    generation: u32,
) -> WindowSurface {
    win.id.generation = generation;
    win
}

pub(in crate::regression) fn seed_window_snow(
    world: &mut SimulationWorld,
    monitor: &MonitorState,
    window: &WindowSurface,
    height_px: f32,
) {
    let r = window.geometry.visible_frame;
    world.seed_drift_for_test(
        monitor.id,
        SurfaceKey::Window { id: window.id },
        r.left as f32,
        r.top as f32,
        r.width() as f32,
        height_px,
    );
}

pub(in crate::regression) fn seed_ground_snow(
    world: &mut SimulationWorld,
    monitor: &MonitorState,
    height_px: f32,
) {
    let (surface, baseline_y, _, _) = ground_baseline_for_monitor(monitor);
    world.seed_drift_for_test(
        monitor.id,
        surface,
        monitor.bounds.left as f32,
        baseline_y as f32,
        monitor.bounds.width() as f32,
        height_px,
    );
}

pub(in crate::regression) fn step_dt(
    world: &mut SimulationWorld,
    dt_sec: f32,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> Vec<MonitorFrame> {
    let tick_index = world.ticks_simulated() + 1;
    world.step(
        FixedTick { tick_index, dt_sec },
        &SimInput {
            observation: obs,
            preferences: prefs,
            active_scene: scene,
        },
    )
}

pub(in crate::regression) fn step_n(
    world: &mut SimulationWorld,
    n: u64,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> Vec<MonitorFrame> {
    let base = world.ticks_simulated();
    let input = SimInput {
        observation: obs,
        preferences: prefs,
        active_scene: scene,
    };
    let mut frames = Vec::new();
    for offset in 1..=n {
        frames = world.step(
            FixedTick {
                tick_index: base + offset,
                dt_sec: FixedTick::HZ_60,
            },
            &input,
        );
    }
    frames
}

pub(in crate::regression) fn render_to_surface(frame: &MonitorFrame) -> SoftwareSurface {
    let mut surf = SoftwareSurface::new(frame.width_px, frame.height_px);
    render_into_surface(frame, &mut surf);
    surf
}

pub(in crate::regression) fn render_into_surface(frame: &MonitorFrame, surf: &mut SoftwareSurface) {
    let mut painter = WinterScenePainter::new();
    match painter.draw(frame, surf) {
        Ok(()) => {}
        Err(never) => match never {},
    }
}

pub(in crate::regression) fn render_to_work_area_surface(
    frame: &MonitorFrame,
    monitor: &MonitorState,
) -> SoftwareSurface {
    let w = monitor.work_area.width().max(1) as u32;
    let h = monitor.work_area.height().max(1) as u32;
    let mut surf = SoftwareSurface::new(w, h);
    let mut target = OffsetDrawTarget {
        inner: &mut surf,
        ox: (monitor.work_area.left - monitor.bounds.left) as f32,
        oy: (monitor.work_area.top - monitor.bounds.top) as f32,
    };
    let mut painter = WinterScenePainter::new();
    let origin = (target.ox, target.oy);
    match painter.draw_at_origin(frame, &mut target, origin) {
        Ok(()) => surf,
        Err(never) => match never {},
    }
}

#[test]
fn top_and_left_taskbars_keep_tint_fog_and_frost_at_the_work_area_edges() {
    use crate::{AtmosphereVisual, CornerFrostVisual, RenderThemeId, world::TintBlendMode};
    for edge in [TaskbarEdge::Top, TaskbarEdge::Left] {
        let mon = mon_with_taskbar_edge(edge);
        let x = mon.work_area.width() as u32 - 1;
        let y = mon.work_area.height() as u32 - 1;
        for theme in [RenderThemeId::CompactCozy, RenderThemeId::PixelArt] {
            let frame = MonitorFrame {
                target: mon.id,
                topology_epoch: 1,
                width_px: mon.bounds.width() as u32,
                height_px: mon.bounds.height() as u32,
                dpi: mon.dpi,
                theme,
                clear_surface: false,
                cover: Vec::new(),
                particles: Vec::new(),
                decor: Vec::new(),
                entities: Vec::new(),
                atmosphere: vec![
                    AtmosphereVisual::Tint {
                        color_rgba: [255, 0, 0, 64],
                        blend: TintBlendMode::Normal,
                    },
                    AtmosphereVisual::Fog {
                        height_px: 24.0,
                        drift_px: 0.0,
                        noise_scale: 0.1,
                        density: 1.0,
                        colors: [[0, 255, 0, 255]; 2],
                    },
                    AtmosphereVisual::CornerFrost(CornerFrostVisual {
                        color_rgba: [0, 0, 255, 255],
                        corners: [1.0, 0.0, 0.0, 0.0],
                    }),
                ],
            };
            let surface = render_to_work_area_surface(&frame, &mon);
            assert_eq!(
                surface.pixel_bgra(x, y / 2),
                Some([0, 0, 64, 64]),
                "{edge:?} {theme:?}"
            );
            assert_eq!(
                surface.pixel_bgra(x / 2, y - 28),
                Some([0, 0, 64, 64]),
                "{edge:?} {theme:?}"
            );
            assert!(
                surface.pixel_bgra(x, y).is_some_and(|p| p[1] > 128),
                "{edge:?} {theme:?} fog"
            );
            assert!(
                surface.pixel_bgra(2, 2).is_some_and(|p| p[0] > 48),
                "{edge:?} {theme:?} frost"
            );
        }
    }
}

struct OffsetDrawTarget<'a> {
    inner: &'a mut SoftwareSurface,
    ox: f32,
    oy: f32,
}

impl DrawTarget for OffsetDrawTarget<'_> {
    fn width_px(&self) -> u32 {
        self.inner.width_px()
    }

    fn height_px(&self) -> u32 {
        self.inner.height_px()
    }

    fn clear_transparent(&mut self) {
        self.inner.clear_transparent();
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: ColorRgba) {
        self.inner
            .fill_circle(cx - self.ox, cy - self.oy, radius, color);
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: ColorRgba) {
        self.inner
            .fill_ellipse(cx - self.ox, cy - self.oy, rx, ry, color);
    }

    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: ColorRgba) {
        self.inner
            .fill_rounded_rect(x - self.ox, y - self.oy, w, h, radius, color);
    }

    fn fill_polygon(&mut self, points: &[(f32, f32)], color: ColorRgba) {
        let shifted: Vec<(f32, f32)> = points
            .iter()
            .map(|&(x, y)| (x - self.ox, y - self.oy))
            .collect();
        self.inner.fill_polygon(&shifted, color);
    }

    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, color: ColorRgba) {
        let shifted: Vec<(f32, f32)> = points
            .iter()
            .map(|&(x, y)| (x - self.ox, y - self.oy))
            .collect();
        self.inner.stroke_polyline(&shifted, width, color);
    }

    fn draw_sprite(&mut self, atlas: &DecodedAtlas, mut params: SpriteDrawParams) -> bool {
        params.dst_px[0] -= self.ox;
        params.dst_px[1] -= self.oy;
        self.inner.draw_sprite(atlas, params)
    }
}

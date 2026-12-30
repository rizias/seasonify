use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MonitorInstanceId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DisplayKey(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInstanceId {
    pub token: u64,
    pub generation: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SurfaceKey {
    Window { id: WindowInstanceId },
    Taskbar { monitor: MonitorInstanceId },
    MonitorBottomEdge { monitor: MonitorInstanceId },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopPointPx {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopRectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl DesktopRectPx {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub fn width(&self) -> i64 {
        (i64::from(self.right) - i64::from(self.left)).max(0)
    }

    pub fn height(&self) -> i64 {
        (i64::from(self.bottom) - i64::from(self.top)).max(0)
    }

    pub fn covers(&self, other: &DesktopRectPx, tolerance_px: i32) -> bool {
        let tol = i64::from(tolerance_px.max(0));
        !self.is_empty()
            && i64::from(self.left) <= i64::from(other.left) + tol
            && i64::from(self.top) <= i64::from(other.top) + tol
            && i64::from(self.right) >= i64::from(other.right) - tol
            && i64::from(self.bottom) >= i64::from(other.bottom) - tol
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldPointPx {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalPointPx {
    pub x: f32,
    pub y: f32,
}

impl WorldPointPx {
    pub fn to_monitor_local(self, monitor_origin: DesktopRectPx) -> LocalPointPx {
        LocalPointPx {
            x: self.x - monitor_origin.left as f32,
            y: self.y - monitor_origin.top as f32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dpi {
    pub x: u32,
    pub y: u32,
}

impl Default for Dpi {
    fn default() -> Self {
        Self { x: 96, y: 96 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorState {
    pub id: MonitorInstanceId,
    pub display_key: DisplayKey,
    pub friendly_name: String,
    pub bounds: DesktopRectPx,
    pub work_area: DesktopRectPx,
    pub taskbar_rect: Option<DesktopRectPx>,
    pub dpi: Dpi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometry {
    pub visible_frame: DesktopRectPx,
    pub client_rect: Option<DesktopRectPx>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSurface {
    pub id: WindowInstanceId,
    pub geometry: WindowGeometry,
    pub is_own_overlay: bool,
    pub is_shell_desktop: bool,
    pub is_cloaked: bool,
    pub is_minimized: bool,
    pub is_foreground: bool,
    #[serde(default)]
    pub is_maximized_with_chrome: bool,
}

impl WindowSurface {
    pub fn is_participating(&self) -> bool {
        !self.is_own_overlay
            && !self.is_shell_desktop
            && !self.is_cloaked
            && !self.is_minimized
            && !self.geometry.visible_frame.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibleSupport {
    pub surface: SurfaceKey,
    pub monitor: MonitorInstanceId,
    pub x_start: i32,
    pub x_end: i32,
    pub baseline_y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceMotion {
    pub id: WindowInstanceId,
    pub previous: DesktopRectPx,
    pub current: DesktopRectPx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorSample {
    pub pos: DesktopPointPx,
    pub observed_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopObservation {
    pub seq: u64,
    pub topology_epoch: u64,
    pub monitors: Vec<MonitorState>,
    pub windows_front_to_back: Vec<WindowSurface>,
    pub cursor: Option<CursorSample>,
}

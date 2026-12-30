use super::*;

impl InactiveFrostState {
    pub(super) fn init_profile(&mut self, mon_id: u32) {
        self.initialized = true;
        let phase = frost_hash(mon_id.wrapping_add(17)) * std::f32::consts::TAU;
        for gy in 0..FROST_GRID_ROWS {
            let v = (gy as f32 + 0.5) / FROST_GRID_ROWS as f32;
            let dv = v.min(1.0 - v);
            for gx in 0..FROST_GRID_COLS {
                let u = (gx as f32 + 0.5) / FROST_GRID_COLS as f32;
                let du = u.min(1.0 - u);
                let edge_d = (du * 2.0).min(dv * 2.0);
                let rim = (1.0 - edge_d).powf(1.7);
                let corner_d = du.hypot(dv);
                let corner = (1.0 - (corner_d * 1.9).min(1.0)).powf(1.8);
                let ang = (v - 0.5).atan2(u - 0.5);
                let lobe =
                    (ang * 5.0 + phase).sin() * 0.07 + (ang * 9.0 - phase * 1.7).cos() * 0.05;
                let n = frost_hash(mon_id ^ ((gx as u32) * 73 + (gy as u32) * 199)) - 0.5;
                let profile =
                    (0.44 + 0.44 * rim + 0.24 * corner + lobe + n * 0.14).clamp(0.36, 1.0);
                self.edge_profile[gy * FROST_GRID_COLS + gx] = profile;
            }
        }
    }

    pub(super) fn track_cursor_motion(
        &mut self,
        mon: &MonitorState,
        curr_cursor: Option<CursorSample>,
        dt: f32,
    ) -> bool {
        let on_mon = curr_cursor.is_some_and(|c| rect_contains(mon.bounds, c.pos.x, c.pos.y, 0));
        let moved = match (curr_cursor, self.last_cursor_pos) {
            (Some(curr), Some(prev)) if on_mon => {
                (curr.pos.x - prev.x).abs() > 2 || (curr.pos.y - prev.y).abs() > 2
            }
            (Some(_), None) if on_mon => true,
            _ => false,
        };
        if let Some(curr) = curr_cursor {
            self.last_cursor_pos = Some(curr.pos);
        }
        if moved {
            self.cursor_idle_sec = 0.0;
        } else {
            self.cursor_idle_sec = (self.cursor_idle_sec + dt).min(3600.0);
        }
        on_mon
    }

    pub(super) fn step(
        &mut self,
        mon: &MonitorState,
        fg_win: Option<&WindowSurface>,
        prev_cursor: Option<CursorSample>,
        curr_cursor: Option<CursorSample>,
        cfg: crate::config::InactiveFrostConfig,
        dt: f32,
    ) {
        if !self.initialized {
            self.init_profile(mon.id.0);
        }
        self.opacity_pct = cfg.opacity_pct;
        if cfg.mode == InactiveFrostMode::Off {
            self.monitor_idle_sec = 0.0;
            self.outside_idle_sec = 0.0;
            self.clear_rect_px = None;
            for c in &mut self.cells {
                *c = (*c - dt * 1.5).max(0.0);
            }
            return;
        }
        let s = monitor_dpi_scale(mon);
        let _cursor_on_mon = self.track_cursor_motion(mon, curr_cursor, dt);
        let fg_local =
            fg_win.and_then(|w| intersect_local_rect(w.geometry.visible_frame, mon.bounds));
        let fg_on_mon = fg_win.filter(|w| {
            fg_local.is_some() || rect_belongs_to_monitor(w.geometry.visible_frame, mon.bounds)
        });
        let mon_active = fg_on_mon.is_some() || fg_win.is_none();
        if cfg.mode == InactiveFrostMode::InactiveMonitorsAndWindows && fg_local.is_some() {
            self.clear_rect_px = fg_local;
            self.clear_feather_px = 22.0 * s;
            self.clear_corner_radius_px = 8.0 * s;
        } else {
            self.clear_rect_px = None;
            self.clear_feather_px = 0.0;
            self.clear_corner_radius_px = 0.0;
        }
        self.update_idle_timers(mon_active, fg_on_mon, mon, dt);
        self.update_cells(mon, mon_active, fg_on_mon, cfg, s, dt);
        if self.cursor_idle_sec < 2.0 {
            self.wipe_capsule(mon, prev_cursor, curr_cursor, s, dt);
        }
        self.step_frost_doodles(mon, cfg, s, dt);
    }

    pub(super) fn clear_rect_blocks_doodle(&self, x: f32, y: f32, pad: f32) -> bool {
        let Some([left, top, right, bottom]) = self.clear_rect_px else {
            return false;
        };
        let extra = pad + self.clear_feather_px + 12.0;
        x >= left - extra && x <= right + extra && y >= top - extra && y <= bottom + extra
    }

    pub(super) fn frost_cell_at_local(&self, mon: &MonitorState, lx: f32, ly: f32) -> f32 {
        let gx = ((lx / mon.bounds.width().max(1) as f32) * FROST_GRID_COLS as f32) as usize;
        let gy = ((ly / mon.bounds.height().max(1) as f32) * FROST_GRID_ROWS as f32) as usize;
        self.cells[gy.min(FROST_GRID_ROWS - 1) * FROST_GRID_COLS + gx.min(FROST_GRID_COLS - 1)]
    }

    pub(super) fn advance_active_doodles(&mut self, clear_all: bool, dt: f32) {
        let clear_rect = self.clear_rect_px;
        let feather = self.clear_feather_px;
        for (slot, age) in self.doodles.iter_mut().zip(self.doodle_ages.iter_mut()) {
            if slot.kind == 0 {
                continue;
            }
            let blocked = clear_rect.is_some_and(|[l, t, r, b]| {
                let extra = slot.radius_px + feather + 12.0;
                slot.center_px[0] >= l - extra
                    && slot.center_px[0] <= r + extra
                    && slot.center_px[1] >= t - extra
                    && slot.center_px[1] <= b + extra
            });
            if clear_all || blocked {
                slot.alpha = (slot.alpha - dt * 2.5).max(0.0);
                if slot.alpha <= 0.01 {
                    *slot = FrostDoodleStamp::default();
                    *age = 0.0;
                }
                continue;
            }
            slot.progress = (slot.progress + dt / 1.8).min(1.0);
            *age += dt;
            if *age > 12.0 {
                slot.alpha = (slot.alpha - dt / 4.0).max(0.0);
                if slot.alpha <= 0.01 {
                    *slot = FrostDoodleStamp::default();
                    *age = 0.0;
                }
            }
        }
    }

    pub(super) fn try_spawn_doodle(&mut self, mon: &MonitorState, s: f32) {
        let Some(empty_idx) = self.doodles.iter().position(|d| d.kind == 0) else {
            return;
        };
        let w = mon.bounds.width().max(1) as f32;
        let h = mon.bounds.height().max(1) as f32;
        for attempt in 0..12u32 {
            let seed = mon
                .id
                .0
                .wrapping_mul(2_654_435_761)
                .wrapping_add(self.doodle_seq.wrapping_mul(97))
                .wrapping_add(attempt.wrapping_mul(31));
            let radius = (38.0 + frost_hash(seed.wrapping_add(3)) * 20.0) * s;
            let margin = radius + 24.0 * s;
            if w <= margin * 2.0 || h <= margin * 2.0 {
                return;
            }
            let lx = margin + frost_hash(seed) * (w - margin * 2.0);
            let ly = margin + frost_hash(seed.wrapping_add(1)) * (h - margin * 2.0);
            if self.clear_rect_blocks_doodle(lx, ly, radius)
                || self.frost_cell_at_local(mon, lx, ly) < 0.40
                || self.doodles.iter().any(|d| {
                    d.kind != 0 && (d.center_px[0] - lx).hypot(d.center_px[1] - ly) < radius * 2.2
                })
            {
                continue;
            }
            self.doodle_seq = self.doodle_seq.wrapping_add(1);
            self.doodles[empty_idx] = FrostDoodleStamp {
                kind: if self.doodle_seq.is_multiple_of(2) {
                    2
                } else {
                    1
                },
                center_px: [lx, ly],
                radius_px: radius,
                rotation_rad: (frost_hash(seed.wrapping_add(7)) - 0.5) * 0.45,
                progress: 0.0,
                alpha: 1.0,
            };
            self.doodle_ages[empty_idx] = 0.0;
            self.doodle_timer_sec = 5.5;
            return;
        }
        self.doodle_timer_sec = 1.0;
    }

    pub(super) fn step_frost_doodles(
        &mut self,
        mon: &MonitorState,
        cfg: crate::config::InactiveFrostConfig,
        s: f32,
        dt: f32,
    ) {
        let active = cfg.doodles_enabled && cfg.mode != InactiveFrostMode::Off;
        self.advance_active_doodles(!active, dt);
        if !active {
            self.doodle_timer_sec = 1.8;
            return;
        }
        self.doodle_timer_sec -= dt;
        if self.doodle_timer_sec <= 0.0 {
            self.try_spawn_doodle(mon, s);
        }
    }

    pub(super) fn update_idle_timers(
        &mut self,
        mon_active: bool,
        fg_on_mon: Option<&WindowSurface>,
        mon: &MonitorState,
        dt: f32,
    ) {
        if !mon_active {
            self.monitor_idle_sec += dt;
            self.outside_idle_sec += dt;
            return;
        }
        self.monitor_idle_sec = 0.0;
        let has_outside =
            fg_on_mon.is_some_and(|w| !w.geometry.visible_frame.covers(&mon.work_area, 24));
        if has_outside {
            self.outside_idle_sec += dt;
        } else {
            self.outside_idle_sec = 0.0;
        }
    }

    pub(super) fn update_cells(
        &mut self,
        mon: &MonitorState,
        mon_active: bool,
        fg_on_mon: Option<&WindowSurface>,
        cfg: crate::config::InactiveFrostConfig,
        dpi_scale: f32,
        dt: f32,
    ) {
        let mode = cfg.mode;
        let delay = f32::from(cfg.delay_sec);
        let w_px = mon.bounds.width().max(1) as f32;
        let h_px = mon.bounds.height().max(1) as f32;
        let fg_rect = fg_on_mon
            .map(|w| w.geometry.visible_frame)
            .filter(|r| !r.covers(&mon.work_area, 24));
        let win_margin = (8.0 * dpi_scale).round() as i32;
        let thaw_delta = dt / 0.55;

        for gy in 0..FROST_GRID_ROWS {
            let cy = mon.bounds.top + ((gy as f32 + 0.5) * h_px / FROST_GRID_ROWS as f32) as i32;
            for gx in 0..FROST_GRID_COLS {
                let idx = gy * FROST_GRID_COLS + gx;
                let cx =
                    mon.bounds.left + ((gx as f32 + 0.5) * w_px / FROST_GRID_COLS as f32) as i32;
                let (cell_active, idle) = match (mon_active, mode, fg_rect) {
                    (false, _, _) => (false, self.monitor_idle_sec),
                    (true, InactiveFrostMode::InactiveMonitors | InactiveFrostMode::Off, _)
                    | (true, InactiveFrostMode::InactiveMonitorsAndWindows, None) => (true, 0.0),
                    (true, InactiveFrostMode::InactiveMonitorsAndWindows, Some(r)) => {
                        (rect_contains(r, cx, cy, win_margin), self.outside_idle_sec)
                    }
                };
                let profile = self.edge_profile[idx];
                if cell_active {
                    self.cells[idx] = (self.cells[idx] - thaw_delta).max(0.0);
                } else if idle >= delay {
                    let rate = 0.08 + 0.14 * profile;
                    self.cells[idx] = (self.cells[idx] + dt * rate).min(profile);
                }
            }
        }
    }

    pub(super) fn wipe_capsule(
        &mut self,
        mon: &MonitorState,
        prev_cursor: Option<CursorSample>,
        curr_cursor: Option<CursorSample>,
        dpi_scale: f32,
        dt: f32,
    ) {
        let Some(curr) = curr_cursor else {
            return;
        };
        let reach = (130.0 * dpi_scale).round() as i32;
        if !rect_contains(mon.bounds, curr.pos.x, curr.pos.y, reach) {
            return;
        }
        let p1 = [curr.pos.x as f32, curr.pos.y as f32];
        let p0 = prev_cursor
            .map(|c| [c.pos.x as f32, c.pos.y as f32])
            .filter(|&p| (p1[0] - p[0]).hypot(p1[1] - p[1]) <= 550.0 * dpi_scale)
            .unwrap_or(p1);
        let radius = 115.0 * dpi_scale;
        let w_px = mon.bounds.width().max(1) as f32;
        let h_px = mon.bounds.height().max(1) as f32;
        let wipe_strength = 0.65 + dt * 4.5;

        for gy in 0..FROST_GRID_ROWS {
            let cy = mon.bounds.top as f32 + (gy as f32 + 0.5) * h_px / FROST_GRID_ROWS as f32;
            for gx in 0..FROST_GRID_COLS {
                let cx = mon.bounds.left as f32 + (gx as f32 + 0.5) * w_px / FROST_GRID_COLS as f32;
                let dist = point_to_segment_dist([cx, cy], p0, p1);
                if dist < radius {
                    let t = 1.0 - dist / radius;
                    let falloff = t * t * (3.0 - 2.0 * t);
                    let idx = gy * FROST_GRID_COLS + gx;
                    self.cells[idx] = (self.cells[idx] - falloff * wipe_strength).max(0.0);
                }
            }
        }
    }

    pub(super) fn to_visual(&self) -> Option<FrostFieldVisual> {
        let mut out = [0u8; FROST_GRID_CELLS];
        let mut peak = 0u8;
        for (src, dst) in self.cells.iter().zip(out.iter_mut()) {
            let q = (src.clamp(0.0, 1.0) * 255.0).round() as u8;
            *dst = q;
            peak = peak.max(q);
        }
        if peak <= 1 {
            return None;
        }
        Some(FrostFieldVisual {
            cols: FROST_GRID_COLS as u16,
            rows: FROST_GRID_ROWS as u16,
            opacity_scale: (f32::from(self.opacity_pct) / 100.0).clamp(0.15, 0.95),
            color_rgba: [215, 236, 255, 255],
            cells: FrostCells(out),
            clear_rect_px: self.clear_rect_px,
            clear_feather_px: self.clear_feather_px,
            clear_corner_radius_px: self.clear_corner_radius_px,
            doodles: self.doodles,
        })
    }
}

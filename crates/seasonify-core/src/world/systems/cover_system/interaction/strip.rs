use super::*;

impl Strip {
    pub(super) fn shed_all_downward_into_slabs(&mut self, out_particles: &mut Emitter<'_>) {
        let total_mass: f32 = self.heights.iter().copied().filter(|&h| h > 0.0).sum();
        if total_mass <= 0.1 {
            for h in &mut self.heights {
                *h = 0.0;
            }
            return;
        }

        let live_phys = out_particles
            .pool
            .instances
            .iter()
            .filter(|p| p.shed && p.motion.mass_px > 0.0)
            .count();
        let avail_slots = MAX_SLABS_PER_MONITOR.saturating_sub(live_phys).clamp(8, 48) as f32;
        let bucket_target = (total_mass / avail_slots).max(2.0);

        let mut bucket = 0.0_f32;
        let mut last_wx = self.origin_x;
        let total_cols = self.heights.len().max(1);

        for (i, h) in self.heights.iter_mut().enumerate() {
            if *h > 0.0 && *h >= out_particles.min_depth {
                let wx = self.origin_x + (i as f32 + 0.5) * self.segment_px;
                bucket += *h;
                last_wx = wx;
                if bucket >= bucket_target {
                    let spread = ((i as f32 / total_cols as f32) - 0.5) * 44.0;
                    out_particles.emit(&ShedImpulse {
                        pos: WorldPointPx {
                            x: last_wx,
                            y: self.baseline_y + 0.1,
                        },
                        vx: spread,
                        vy: 24.0,
                        mass_px: bucket * 0.34,
                        ignore_window: None,
                        pass_through_taskbar: false,
                    });
                    bucket = 0.0;
                }
            }
            *h = 0.0;
        }

        if bucket >= 0.2 {
            out_particles.emit(&ShedImpulse {
                pos: WorldPointPx {
                    x: last_wx,
                    y: self.baseline_y + 0.1,
                },
                vx: 10.0,
                vy: 24.0,
                mass_px: bucket * 0.34,
                ignore_window: None,
                pass_through_taskbar: false,
            });
        }
    }

    pub(super) fn scrape_occluded_into_slabs(
        &mut self,
        visible_spans: Visibility<'_>,
        mon_left: i32,
        mon_right: i32,
        push_vx: f32,
        out_particles: &mut Emitter<'_>,
    ) {
        if self.fully_visible(visible_spans) {
            return;
        }
        let mut bucket = 0.0_f32;
        let mut last_wx = self.origin_x;
        let mut last_h = 0.0_f32;

        let total_cols = self.heights.len();
        for (i, h) in self.heights.iter_mut().enumerate() {
            if *h <= 0.0 {
                continue;
            }
            let wx = self.origin_x + (i as f32 + 0.5) * self.segment_px;
            let cx = wx as i32;
            let visible = visible_spans.contains(cx);
            if !visible {
                let inside_monitor = cx >= mon_left && cx < mon_right;
                if inside_monitor && *h > 0.35 && *h >= out_particles.min_depth {
                    bucket += *h;
                    last_wx = wx;
                    last_h = *h;
                    if bucket >= 1.8 {
                        let vx = if push_vx.abs() > 4.0 {
                            push_vx.clamp(-95.0, 95.0)
                        } else if i * 2 < total_cols {
                            -26.0
                        } else {
                            26.0
                        };
                        out_particles.emit(&ShedImpulse {
                            pos: WorldPointPx {
                                x: last_wx,
                                y: self.baseline_y - last_h * 0.4,
                            },
                            vx,
                            vy: 18.0,
                            mass_px: bucket * 0.34,
                            ignore_window: None,
                            pass_through_taskbar: false,
                        });
                        bucket = 0.0;
                    }
                }
                *h = 0.0;
            }
        }

        if bucket >= 0.9 {
            let vx = if push_vx.abs() > 4.0 {
                push_vx.clamp(-95.0, 95.0)
            } else {
                20.0
            };
            out_particles.emit(&ShedImpulse {
                pos: WorldPointPx {
                    x: last_wx,
                    y: self.baseline_y - last_h * 0.4,
                },
                vx,
                vy: 18.0,
                mass_px: bucket * 0.34,
                ignore_window: None,
                pass_through_taskbar: false,
            });
        }
    }

    pub(super) fn spill_edges_into_slabs(
        &mut self,
        cap_px: f32,
        mon_left: f32,
        mon_right: f32,
        out_particles: &mut Emitter<'_>,
    ) {
        let len = self.heights.len();
        if len < 6 {
            return;
        }
        let edge_limit = (cap_px * 0.58).max(2.2).max(out_particles.min_depth);

        let right = self.origin_x + len as f32 * self.segment_px;
        for (columns, x, direction) in [
            (0..3, self.origin_x - 2.0, -1.0),
            (len - 3..len, right + 2.0, 1.0),
        ] {
            if x <= mon_left + 2.0 || x >= mon_right - 4.0 {
                continue;
            }
            let edge = &mut self.heights[columns];
            let excess: f32 = edge.iter().map(|h| (h - edge_limit).max(0.0)).sum();
            if excess < 1.2 {
                continue;
            }
            let mut shed = 0.0;
            for h in edge {
                if *h > edge_limit {
                    let target = edge_limit * 0.84;
                    shed += *h - target;
                    *h = target;
                }
            }
            out_particles.emit(&ShedImpulse {
                pos: WorldPointPx {
                    x,
                    y: self.baseline_y - edge_limit * 0.3,
                },
                vx: direction * 26.0,
                vy: 20.0,
                mass_px: shed * 0.34,
                ignore_window: None,
                pass_through_taskbar: false,
            });
        }
    }

    pub(super) fn shed_horizontal_drag_slabs(
        &mut self,
        prev: DesktopRectPx,
        dx: i32,
        particles: &mut Emitter<'_>,
    ) {
        let shift_cols = ((dx.abs() as f32) / self.segment_px).ceil() as usize;
        let col_count = self.heights.len();
        let range = if dx > 0 {
            0..shift_cols.min(col_count)
        } else {
            col_count.saturating_sub(shift_cols)..col_count
        };

        let mut bucket = 0.0_f32;
        let mut last_x = prev.left as f32;
        for col in range {
            let h = self.heights[col];
            if h > 0.35 && h >= particles.min_depth {
                bucket += h;
                last_x = prev.left as f32 + (col as f32 + 0.5) * self.segment_px;
                self.heights[col] = 0.0;
                if bucket >= 1.8 {
                    particles.emit(&ShedImpulse {
                        pos: WorldPointPx {
                            x: last_x,
                            y: prev.top as f32 - h * 0.4,
                        },
                        vx: if dx > 0 { -22.0 } else { 22.0 },
                        vy: 16.0,
                        mass_px: bucket * 0.34,
                        ignore_window: None,
                        pass_through_taskbar: false,
                    });
                    bucket = 0.0;
                }
            }
        }
        if bucket >= 0.8 {
            particles.emit(&ShedImpulse {
                pos: WorldPointPx {
                    x: last_x,
                    y: prev.top as f32 - 2.0,
                },
                vx: if dx > 0 { -20.0 } else { 20.0 },
                vy: 16.0,
                mass_px: bucket * 0.34,
                ignore_window: None,
                pass_through_taskbar: false,
            });
        }

        if dx.abs() >= 8 && col_count > 4 {
            let slide = ((dx.abs() / 8) as usize).min(col_count - 1);
            if dx > 0 {
                self.heights.rotate_left(slide);
                self.heights[col_count - slide..].fill(0.0);
            } else {
                self.heights.rotate_right(slide);
                self.heights[..slide].fill(0.0);
            }
        }
    }

    pub(super) fn shed_downward_drop_slabs(
        &mut self,
        win_id: WindowInstanceId,
        prev: DesktopRectPx,
        dy: i32,
        particles: &mut Emitter<'_>,
    ) {
        let drop_frac = ((dy as f32 - 4.0) / 36.0).clamp(0.15, 0.55);
        let mut bucket = 0.0_f32;
        for (col, h) in self.heights.iter_mut().enumerate() {
            if *h > 1.0 && *h >= particles.min_depth {
                let shed = *h * drop_frac;
                *h -= shed;
                bucket += shed;
                if bucket >= 2.2 {
                    let wx = prev.left as f32 + (col as f32 + 0.5) * self.segment_px;
                    particles.emit(&ShedImpulse {
                        pos: WorldPointPx {
                            x: wx,
                            y: prev.top as f32 - 2.0,
                        },
                        vx: if col % 2 == 0 { -10.0 } else { 10.0 },
                        vy: 12.0,
                        mass_px: bucket * 0.34,
                        ignore_window: Some(win_id),
                        pass_through_taskbar: false,
                    });
                    bucket = 0.0;
                }
            }
        }
    }

    pub(super) fn shed_window_motion_slabs(
        &mut self,
        win_id: WindowInstanceId,
        prev: DesktopRectPx,
        rect: DesktopRectPx,
        particles: &mut Emitter<'_>,
    ) {
        let dx = rect.left - prev.left;
        let dy = rect.top - prev.top;
        if dx != 0 {
            self.shed_horizontal_drag_slabs(prev, dx, particles);
        }
        if dy > 6 {
            self.shed_downward_drop_slabs(win_id, prev, dy, particles);
        }
    }
    pub(super) fn brush_along_stroke(
        &mut self,
        stroke: &CursorBrushStroke,
        pool: &mut Emitter<'_>,
        emitted: &mut usize,
        strength: f32,
    ) {
        let band_top = self.baseline_y - stroke.cap_px * 1.65 - stroke.brush_r;
        let band_bot = self.baseline_y + stroke.brush_r;
        if stroke.seg_max_y < band_top || stroke.seg_min_y > band_bot {
            return;
        }
        let columns = self.segments_in([stroke.seg_min_x, stroke.seg_max_x]);
        let mut scooped = 0.0_f32;
        let mut last_wx = stroke.px1;
        for col in columns {
            let slot = &mut self.heights[col];
            if *slot <= 0.3 {
                continue;
            }
            let col_x = self.origin_x + (col as f32 + 0.5) * self.segment_px;
            let col_y = self.baseline_y - *slot * 0.5;
            let t = (((col_x - stroke.px0) * stroke.dx + (col_y - stroke.py0) * stroke.dy)
                / stroke.seg_len_sq)
                .clamp(0.0, 1.0);
            let near_x = stroke.px0 + stroke.dx * t;
            let near_y = stroke.py0 + stroke.dy * t;
            if (col_x - near_x).hypot(col_y - near_y) > stroke.brush_r + *slot * 0.5 {
                continue;
            }
            let take = *slot * (strength * 0.72).clamp(0.0, 1.0);
            *slot = (*slot - take).max(0.0);
            scooped += take;
            last_wx = col_x;
            if scooped >= 2.4 && *emitted < 8 {
                *emitted += 1;
                pool.emit(&ShedImpulse {
                    pos: WorldPointPx {
                        x: last_wx,
                        y: self.baseline_y - 4.0 * stroke.dpi_scale,
                    },
                    vx: stroke.push_vx + ((col % 3) as f32 - 1.0) * 26.0 * stroke.dpi_scale,
                    vy: stroke.push_vy - ((col % 2) as f32) * 25.0 * stroke.dpi_scale,
                    mass_px: 0.0,
                    ignore_window: None,
                    pass_through_taskbar: true,
                });
                scooped = 0.0;
            }
        }
        if scooped >= 0.7 && *emitted < 8 {
            *emitted += 1;
            pool.emit(&ShedImpulse {
                pos: WorldPointPx {
                    x: last_wx,
                    y: self.baseline_y - 3.5 * stroke.dpi_scale,
                },
                vx: stroke.push_vx,
                vy: stroke.push_vy,
                mass_px: 0.0,
                ignore_window: None,
                pass_through_taskbar: true,
            });
        }
    }
}

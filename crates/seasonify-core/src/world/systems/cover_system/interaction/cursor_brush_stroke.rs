use super::*;

pub(super) struct CursorBrushStroke {
    pub(super) px0: f32,
    pub(super) py0: f32,
    pub(super) px1: f32,
    pub(super) dx: f32,
    pub(super) dy: f32,
    pub(super) seg_min_x: f32,
    pub(super) seg_max_x: f32,
    pub(super) seg_min_y: f32,
    pub(super) seg_max_y: f32,
    pub(super) seg_len_sq: f32,
    pub(super) brush_r: f32,
    pub(super) push_vx: f32,
    pub(super) push_vy: f32,
    pub(super) cap_px: f32,
    pub(super) dpi_scale: f32,
}

impl CursorBrushStroke {
    pub(super) fn from_cursor_move(
        prev: CursorSample,
        curr: CursorSample,
        monitor: &MonitorState,
        cap_px: f32,
        dpi_scale: f32,
    ) -> Option<Self> {
        let px0 = prev.pos.x as f32;
        let py0 = prev.pos.y as f32;
        let px1 = curr.pos.x as f32;
        let py1 = curr.pos.y as f32;
        let dx = px1 - px0;
        let dy = py1 - py0;
        if dx.abs() + dy.abs() < 3.0 {
            return None;
        }
        let brush_r = 16.0 * dpi_scale;
        let seg_min_x = px0.min(px1) - brush_r;
        let seg_max_x = px0.max(px1) + brush_r;
        let seg_min_y = py0.min(py1) - brush_r;
        let seg_max_y = py0.max(py1) + brush_r;
        if seg_max_x < monitor.bounds.left as f32
            || seg_min_x > monitor.bounds.right as f32
            || seg_max_y < monitor.bounds.top as f32
            || seg_min_y > monitor.bounds.bottom as f32
        {
            return None;
        }
        Some(Self {
            px0,
            py0,
            px1,
            dx,
            dy,
            seg_min_x,
            seg_max_x,
            seg_min_y,
            seg_max_y,
            seg_len_sq: (dx * dx + dy * dy).max(1e-4),
            brush_r,
            push_vx: (dx * 7.5).clamp(-190.0 * dpi_scale, 190.0 * dpi_scale),
            push_vy: ((dy * 4.0) - 95.0 * dpi_scale).clamp(-180.0 * dpi_scale, -35.0 * dpi_scale),
            cap_px,
            dpi_scale,
        })
    }
}

fn is_window_clipped_from_monitor(rect: DesktopRectPx, mon_bounds: DesktopRectPx) -> bool {
    let horiz_overlap = rect.right.min(mon_bounds.right) - rect.left.max(mon_bounds.left);
    horiz_overlap < 12 || rect.top <= mon_bounds.top + 8 || rect.top >= mon_bounds.bottom - 4
}

fn estimate_upper_window_scraper_vx(
    prev_windows: &std::collections::HashMap<WindowInstanceId, DesktopRectPx>,
    upper_windows: &[crate::geometry::WindowSurface],
    rect: DesktopRectPx,
) -> f32 {
    for upper in upper_windows {
        if !upper.is_participating() {
            continue;
        }
        let ur = upper.geometry.visible_frame;
        if rect.top >= ur.top
            && rect.top < ur.bottom
            && ur.right > rect.left
            && ur.left < rect.right
            && let Some(&prev_u) = prev_windows.get(&upper.id)
        {
            let udx = (ur.left - prev_u.left) as f32;
            if udx.abs() > 0.5 {
                return (udx * 18.0).clamp(-95.0, 95.0);
            }
        }
    }
    0.0
}

impl<'a> Emitter<'a> {
    pub(super) fn drag(
        ctx: &CoverTick<'a>,
        id: crate::world::MediumId,
        def: &SurfaceMediumDef,
        pool: &'a mut ParticlePool,
        commands: &'a mut WorldCommandBuffer,
    ) -> Option<Self> {
        if !ctx.scene.layers.slab_sliding || !def.slides_on_window_drag {
            return None;
        }
        let drag = def.on_window_drag.as_ref()?;
        let compiled = &ctx.registry.compiled_media[usize::from(id.0)];
        let particle = compiled.shed_as_particle;
        let entity = compiled.shed_as_entity.map(|def| ShedEntity {
            def,
            monitor: ctx.monitor,
            commands,
        });
        if particle.is_none() && entity.is_none() {
            return None;
        }
        Some(Self {
            pool,
            particle,
            entity,
            min_depth: drag.min_depth_dip * super::super::monitor_dpi_scale(ctx.monitor),
        })
    }
}

impl CoverField {
    pub(crate) fn sync_windows(
        &mut self,
        ctx: &CoverTick<'_>,
        gates: &super::super::TopologyState,
        windows: &[crate::geometry::WindowSurface],
        previous: &std::collections::HashMap<WindowInstanceId, DesktopRectPx>,
        pool: &mut ParticlePool,
        commands: &mut WorldCommandBuffer,
    ) {
        let mon = ctx.monitor;
        for (index, window) in windows
            .iter()
            .enumerate()
            .filter(|(_, w)| w.is_participating())
        {
            let rect = window.geometry.visible_frame;
            if is_window_clipped_from_monitor(rect, mon.bounds) {
                continue;
            }
            let surface = SurfaceKey::Window { id: window.id };
            let visible = ctx.visibility(surface);
            let uncovered = ctx
                .ledges
                .iter()
                .any(|l| l.surface == surface && l.monitor == mon.id);
            let push = estimate_upper_window_scraper_vx(previous, &windows[..index], rect);
            for (id, def) in ctx.registry.surface_media() {
                if def.growth_mode != crate::world::GrowthMode::FallingDeposit
                    || !ctx.enabled(def, gates, true)
                {
                    continue;
                }
                let key = (mon.id, surface, id);
                if (!uncovered || !ctx.in_season(def)) && !self.strips.contains_key(&key) {
                    continue;
                }
                let strip = self.strips.entry(key).or_insert_with(|| {
                    Strip::empty(rect.left as f32, rect.top as f32, rect.width() as f32, 4.0)
                });
                strip.sync_window(
                    ctx,
                    def,
                    &WindowUpdate {
                        id,
                        rect,
                        previous: previous.get(&window.id).copied(),
                        window: window.id,
                        push,
                        visible,
                    },
                    pool,
                    commands,
                );
            }
        }

        self.strips.retain(|&(mid, surface, id), strip| {
            let SurfaceKey::Window { id: wid } = surface else {
                return true;
            };
            if mid != mon.id {
                return true;
            }
            let Some(def) = ctx.registry.medium_by_id(id) else {
                return false;
            };
            if !ctx.enabled(def, gates, true) {
                return false;
            }
            if let Some(win) = windows.iter().find(|w| w.id == wid && w.is_participating()) {
                return !is_window_clipped_from_monitor(win.geometry.visible_frame, mon.bounds)
                    && (ctx.in_season(def) || strip.peak() > 0.0)
                    && ctx
                        .ledges
                        .iter()
                        .any(|l| l.monitor == mid && l.surface == surface);
            }
            if let Some(mut emitter) = Emitter::drag(ctx, id, def, pool, commands) {
                strip.shed_all_downward_into_slabs(&mut emitter);
            }
            false
        });
    }

    pub(crate) fn brush(
        &mut self,
        ctx: &CoverTick<'_>,
        prev: Option<CursorSample>,
        curr: Option<CursorSample>,
        pool: &mut ParticlePool,
    ) {
        let (Some(prev), Some(curr)) = (prev, curr) else {
            return;
        };
        if !ctx.scene.layers.cursor_snow_brush {
            return;
        }
        let mut emitted = 0;
        for (&(mid, _, id), strip) in &mut self.strips {
            if mid != ctx.monitor.id {
                continue;
            }
            let Some(def) = ctx
                .registry
                .medium_by_id(id)
                .filter(|m| m.brushable_by_cursor)
            else {
                continue;
            };
            let Some(stroke) = CursorBrushStroke::from_cursor_move(
                prev,
                curr,
                ctx.monitor,
                strip.cap,
                super::super::monitor_dpi_scale(ctx.monitor),
            ) else {
                continue;
            };
            let brush = def.on_cursor_brush.as_ref();
            let particle = brush
                .and_then(|b| b.emit_particle.as_deref())
                .and_then(|name| ctx.registry.particle_id_for(name));
            let mut emitter = Emitter {
                pool,
                particle,
                entity: None,
                min_depth: 0.0,
            };
            strip.brush_along_stroke(
                &stroke,
                &mut emitter,
                &mut emitted,
                brush.map_or(1.0, |b| b.strength),
            );
        }
    }
}

pub(super) struct WindowUpdate<'a> {
    pub(super) id: crate::world::MediumId,
    pub(super) window: WindowInstanceId,
    pub(super) rect: DesktopRectPx,
    pub(super) previous: Option<DesktopRectPx>,
    pub(super) visible: Visibility<'a>,
    pub(super) push: f32,
}

impl Strip {
    pub(super) fn sync_window(
        &mut self,
        ctx: &CoverTick<'_>,
        def: &SurfaceMediumDef,
        update: &WindowUpdate<'_>,
        pool: &mut ParticlePool,
        commands: &mut WorldCommandBuffer,
    ) {
        let &WindowUpdate {
            id,
            window,
            rect,
            previous,
            visible,
            push,
        } = update;
        let mut emitter = Emitter::drag(ctx, id, def, pool, commands);
        if let (Some(prev), Some(out)) = (previous, emitter.as_mut()) {
            self.shed_window_motion_slabs(window, prev, rect, out);
        }
        self.origin_x = rect.left as f32;
        self.baseline_y = rect.top as f32;
        self.columns = ((rect.width() as f32 / self.segment_px).ceil() as usize).max(2);
        if self.heights.is_empty() {
            self.update(ctx, def, false);
            return;
        }
        self.heights.resize(self.columns, 0.0);
        self.update(ctx, def, false);
        let bounds = ctx.monitor.bounds;
        if previous.is_some()
            && let Some(out) = emitter.as_mut()
        {
            self.scrape_occluded_into_slabs(visible, bounds.left, bounds.right, push, out);
        } else {
            self.clear_hidden(visible);
        }
        self.smooth(visible);
        if let Some(out) = emitter.as_mut() {
            self.spill_edges_into_slabs(self.cap, bounds.left as f32, bounds.right as f32, out);
        }
    }
}

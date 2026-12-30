use super::*;

impl SpawnSurfaces {
    pub(super) fn available(
        ctx: &SystemTickCtx<'_>,
        mon: &MonitorState,
        arena: &GenArena<EntityInstance>,
        compiled: &CompiledEntityDef,
        def: &EntityDef,
        preferred: Option<f32>,
        victim: Option<EntityInstanceId>,
    ) -> Self {
        let cover = match &def.spawn.enter {
            SpawnTransition::FromCover {
                medium,
                min_depth_dip,
            } => ctx
                .registry
                .medium_id_for(medium)
                .map(|id| (id, *min_depth_dip)),
            _ => None,
        };
        let sample = |surface, left: f32, width: f32, y| {
            let (medium, depth) = cover?;
            let desired = preferred? * width;
            ctx.cover
                .covered_offsets(mon, surface, medium, depth)
                .filter(|&x| x < width && (0.0..mon.bounds.width() as f32).contains(&(x + left)))
                .filter(|&x| {
                    has_spawn_room(
                        arena,
                        victim,
                        compiled.def_id,
                        mon,
                        [x + left, y],
                        def,
                        None,
                    )
                })
                .min_by(|a, b| (a - desired).abs().total_cmp(&(b - desired).abs()))
        };
        let mut covered = preferred.map(|_| CoveredSites::default());
        let needs_window = def.spawn.surfaces.keys().any(|k| {
            matches!(
                k,
                SpawnSurfaceKind::WindowTop | SpawnSurfaceKind::WindowBottom
            )
        });
        let window = if needs_window {
            ctx.windows.iter().find_map(|w| {
                if !eligible_window(ctx, mon, def, w)
                    || (keeps_window_pin(def)
                        && pinned_on_other_monitor(arena, compiled, mon.id, w.id))
                {
                    return None;
                }
                let rect = w.geometry.visible_frame;
                if let Some(sites) = &mut covered {
                    sites.window_x = Some(sample(
                        SurfaceRef::WindowTop(w.id),
                        (rect.left - mon.bounds.left) as f32,
                        rect.width() as f32,
                        (rect.top - mon.bounds.top) as f32,
                    )?);
                }
                Some((w.id, rect))
            })
        } else {
            None
        };
        let ground = !def
            .spawn
            .window_layout
            .is_some_and(|l| l.ground_on_empty_desktop)
            || desktop_has_no_windows(ctx, mon);
        if let Some(sites) = &mut covered {
            sites.ground_x = sample(
                SurfaceRef::TaskbarTop(mon.id),
                0.0,
                mon.bounds.width() as f32,
                monitor_ground_local_y(mon),
            );
        }
        Self {
            window,
            ground,
            covered,
        }
    }

    pub(super) fn supports(&self, kind: SpawnSurfaceKind) -> bool {
        match kind {
            SpawnSurfaceKind::TaskbarTop | SpawnSurfaceKind::ScreenBottom => {
                self.ground && self.covered.as_ref().is_none_or(|c| c.ground_x.is_some())
            }
            SpawnSurfaceKind::WindowTop => self.window.is_some(),
            SpawnSurfaceKind::WindowBottom => self.window.is_some() && self.covered.is_none(),
            SpawnSurfaceKind::ScreenTop | SpawnSurfaceKind::Air => self.covered.is_none(),
        }
    }
}

fn pinned_on_other_monitor(
    arena: &GenArena<EntityInstance>,
    compiled: &CompiledEntityDef,
    monitor: MonitorInstanceId,
    window: WindowInstanceId,
) -> bool {
    arena.iter().any(|(_, ent)| {
        ent.def == compiled.def_id && ent.monitor != monitor
            && matches!(ent.anchor, Anchor::Surface { surface, .. } if surface.window() == Some(window))
    })
}

fn keeps_window_pin(def: &EntityDef) -> bool {
    matches!(
        def.locomotion,
        LocomotionSpec::StaticAnchored {
            stable_window_pin: true,
            ..
        }
    )
}

pub(super) fn window_layout_host_is_current(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    def: &EntityDef,
    ent: &EntityInstance,
) -> bool {
    let Some(layout) = def.spawn.window_layout else {
        return true;
    };
    let Anchor::Surface { surface, .. } = ent.anchor else {
        return false;
    };
    let Some(id) = surface.window() else {
        return (ent.is_persistent()
            && matches!(
                surface,
                SurfaceRef::TaskbarTop(_) | SurfaceRef::ScreenBottom(_)
            ))
            || (layout.ground_on_empty_desktop && desktop_has_no_windows(ctx, mon));
    };
    if keeps_window_pin(def) || matches!(def.spawn.enter, SpawnTransition::FromCover { .. }) {
        return ctx
            .windows
            .iter()
            .find(|w| w.id == id)
            .is_some_and(|w| eligible_window(ctx, mon, def, w));
    }
    ctx.windows
        .iter()
        .find(|w| eligible_window(ctx, mon, def, w))
        .is_some_and(|w| w.id == id)
}

fn desktop_has_no_windows(ctx: &SystemTickCtx<'_>, mon: &MonitorState) -> bool {
    !ctx.windows.iter().any(|w| {
        let r = w.geometry.visible_frame;
        w.is_participating()
            && r.left < mon.bounds.right
            && r.right > mon.bounds.left
            && r.top < mon.bounds.bottom
            && r.bottom > mon.bounds.top
    })
}

fn eligible_window(
    ctx: &SystemTickCtx<'_>,
    mon: &MonitorState,
    def: &EntityDef,
    w: &WindowSurface,
) -> bool {
    if !w.is_participating() || w.is_maximized_with_chrome {
        return false;
    }
    let s = monitor_dpi_scale(mon);
    let r = w.geometry.visible_frame;
    if let Some(layout) = def.spawn.window_layout {
        if (r.width() as f32) < layout.min_width_dip * s
            || ((i64::from(r.top) - i64::from(mon.work_area.top)) as f32)
                < layout.min_headroom_dip * s
            || r.top >= mon.bounds.bottom
        {
            return false;
        }
        return if layout.min_visible_span_dip > 0.0 {
            visible_window_span(ctx, mon.id, w.id, layout.min_visible_span_dip * s).is_some()
        } else {
            r.left >= mon.bounds.left && r.right <= mon.bounds.right
        };
    }
    r.width() >= (96.0 * s) as i64
        && r.right > mon.bounds.left + 32
        && r.left < mon.bounds.right - 32
        && r.top > mon.bounds.top + 24
        && r.top < mon.bounds.bottom - 32
}

pub(crate) fn visible_window_span(
    ctx: &SystemTickCtx<'_>,
    monitor: MonitorInstanceId,
    window: WindowInstanceId,
    min_width: f32,
) -> Option<(i32, i32)> {
    ctx.visible_ledges
        .iter()
        .find(|l| {
            l.monitor == monitor
                && l.surface == crate::geometry::SurfaceKey::Window { id: window }
                && (i64::from(l.x_end) - i64::from(l.x_start)) as f32 >= min_width
        })
        .map(|l| (l.x_start, l.x_end))
}

pub(super) fn initial_fraction(
    mon: &MonitorState,
    ent: &mut EntityInstance,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    ordinal: usize,
) -> f32 {
    let s = monitor_dpi_scale(mon);
    let mw = mon.bounds.width().max(64) as f32;
    if def.spawn.positions.is_empty() || ordinal >= def.spawn.positions.len() {
        sample_surface_fraction(compiled.seed_key, ordinal, &mut ent.rng)
    } else {
        let index = ordinal % def.spawn.positions.len();
        let start = &def.spawn.positions[index];
        ent.kin.facing_right = start.facing_right;
        if def.spawn.window_layout.is_some() {
            ent.window_position = u16::try_from(index).ok();
        }
        if let Some(name) = &start.initial_stage
            && let Some(lc) = &def.lifecycle
            && let Some(i) = lc.stages.iter().position(|st| st.id == *name)
            && let Some(st) = compiled.stages.get(i)
        {
            ent.life.stage = st.stage_index;
            ent.tags = super::super::system_ctx::apply_stage_tag_delta(
                compiled.tag_mask,
                st.tags_add,
                st.tags_remove,
            );
            if let Some(clip) = st.clip {
                ent.anim.clip = clip;
            }
        }
        if matches!(def.locomotion, LocomotionSpec::Wheeled { .. }) {
            start.x_fraction + start.offset_x_dip * s / mw
        } else {
            start.x_fraction
        }
    }
}

pub(super) fn place_spawned_entity(
    mon: &MonitorState,
    ent: &mut EntityInstance,
    compiled: &CompiledEntityDef,
    def: &EntityDef,
    ordinal: usize,
    sites: SpawnSurfaces,
    cadence: AmbientCadence,
) -> Option<()> {
    let s = monitor_dpi_scale(mon);
    let mw = mon.bounds.width().max(64) as f32;
    let ground_y = monitor_ground_local_y(mon);
    let chosen_kind = pick_weighted_surface(&sites, def, &mut ent.rng)?;
    let frac = if let Some(covered) = sites.covered {
        ent.window_position = None;
        if chosen_kind == SpawnSurfaceKind::WindowTop {
            covered.window_x? / sites.window?.1.width() as f32
        } else {
            covered.ground_x? / mw
        }
    } else {
        initial_fraction(mon, ent, compiled, def, ordinal)
    };
    let (anchor, x, y, grounded) = match chosen_kind {
        SpawnSurfaceKind::Air => {
            let band_y = pick_air_altitude(compiled, mon, ground_y, s, &mut ent.rng);
            (Anchor::Free, mw * frac, band_y, false)
        }
        SpawnSurfaceKind::ScreenTop
            if matches!(compiled.locomotion, LocomotionSpec::Ballistic { .. }) =>
        {
            (Anchor::Free, mw * frac, 4.0 * s, false)
        }
        SpawnSurfaceKind::ScreenTop => (
            Anchor::Surface {
                surface: SurfaceRef::ScreenTop(mon.id),
                offset_x: mw * frac,
            },
            mw * frac,
            0.0,
            true,
        ),
        SpawnSurfaceKind::ScreenBottom => (
            Anchor::Surface {
                surface: SurfaceRef::ScreenBottom(mon.id),
                offset_x: mw * frac,
            },
            mw * frac,
            ground_y,
            true,
        ),
        SpawnSurfaceKind::WindowTop => resolve_window_anchor(mon, sites.window?, frac, true),
        SpawnSurfaceKind::WindowBottom => resolve_window_anchor(mon, sites.window?, frac, false),
        SpawnSurfaceKind::TaskbarTop => (
            Anchor::Surface {
                surface: SurfaceRef::TaskbarTop(mon.id),
                offset_x: mw * frac,
            },
            mw * frac,
            ground_y,
            true,
        ),
    };

    ent.anchor = anchor;
    ent.kin.pos = [x, y];
    ent.kin.grounded = grounded;
    if matches!(
        effective_enter_transition(def, cadence),
        SpawnTransition::OffscreenEdge
    ) {
        position_offscreen(ent, def, mw, s, cadence);
    }
    Some(())
}

fn position_offscreen(
    ent: &mut EntityInstance,
    def: &EntityDef,
    mw: f32,
    s: f32,
    cadence: AmbientCadence,
) {
    let is_rare = effective_rare_rule(def, cadence).is_some();
    if def.spawn.rare.is_some() && locomotion_crosses_monitors(&def.locomotion) {
        ent.kin.facing_right = starts_at_left(def);
    }
    let from_left = ent.kin.facing_right;
    if let crate::world::LocomotionState::FreeFlying { heading_rad, .. } = &mut ent.loco {
        *heading_rad = if from_left { 0.0 } else { std::f32::consts::PI };
    }
    let margin = if is_rare {
        (def.size_dip[0] * ent.genome.size_mul).max(18.0)
    } else {
        18.0
    } * s;
    let x = if from_left { -margin } else { mw + margin };
    ent.kin.pos[0] = x;
    if let Anchor::Surface { surface, offset_x } = &mut ent.anchor
        && surface.window().is_none()
    {
        *offset_x = x;
    }
}
